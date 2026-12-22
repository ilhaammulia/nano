//! ROM manager, file browser, game picker, and nanopack import/export handlers for NanoShell.

use super::*;

impl NanoShell {
    /// Click a file browser row: focus it, then open a folder or tick a game file.
    pub(crate) fn file_browser_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.file_browser_state.focused = index;
        self.file_browser_pick(cx);
    }

    pub(crate) fn file_browser_pick(&mut self, cx: &mut Context<Self>) {
        if let Some(entry) = self.file_browser_state.focused_entry().cloned() {
            if entry.is_dir {
                self.file_browser_state.current_dir = entry.path;
                self.file_browser_state.refresh();
            } else if entry.is_game && !self.file_browser_state.selected.contains(&entry.path) {
                self.file_browser_state.selected.push(entry.path);
            }
        }
        cx.notify();
    }

    /// Add the ticked files from the browser to the library and leave the browser.
    pub(crate) fn file_browser_add(&mut self, cx: &mut Context<Self>) {
        let chosen = std::mem::take(&mut self.file_browser_state.selected);
        if chosen.is_empty() {
            cx.notify();
            return;
        }
        self.add_paths(chosen);
        if self.nav.current() == Some(&View::FileBrowser) {
            let _ = self.nav.pop();
        }
        cx.notify();
    }

    /// Click a ROM manager game row: highlight it and switch focus to Actions.
    pub(crate) fn rom_click_game(&mut self, index: usize, cx: &mut Context<Self>) {
        self.rom_manager_state.pane = crate::ui::views::rom_manager::RomPane::Games;
        self.rom_manager_state.game_focused = index;
        self.handle_key("enter", cx);
    }

    /// Click a ROM manager action button: focus it and run it.
    pub(crate) fn rom_click_action(&mut self, index: usize, cx: &mut Context<Self>) {
        self.rom_manager_state.pane = crate::ui::views::rom_manager::RomPane::Actions;
        self.rom_manager_state.action_focused = index;
        self.handle_key("enter", cx);
    }

    pub(crate) fn run_rom_action(&mut self, cx: &mut Context<Self>) {
        use crate::ui::views::rom_manager::RomPane;
        if self.rom_manager_state.pane == RomPane::Games {
            if let Some(game) = self.rom_manager_state.focused_game() {
                let title = game.title.clone();
                self.rom_manager_state.pane = RomPane::Actions;
                self.rom_manager_state.action_focused = 3; // highlight Export
                self.rom_manager_state.status = format!("Selected {title} — choose an action");
            }
            return;
        }
        match self.rom_manager_state.action_focused {
            0 => self.pick_games(false),
            1 => self.pick_games(true),
            2 => self.import_nanopacks(),
            3 => self.export_selected(),
            4 => self.fix_match_all(cx),
            _ => { let _ = self.nav.pop(); }
        }
    }

    /// Open the native file picker (many files at once) or folder picker. The dialog runs
    /// on its own thread; the result is picked up by the frame loop.
    pub(crate) fn pick_games(&mut self, folder: bool) {
        let slot = self.picked_paths.clone();
        self.notice = "Choose your games in the window that just opened...".into();
        self.rom_manager_state.status = self.notice.clone();
        thread::spawn(move || {
            let dialog = rfd::FileDialog::new().set_title(if folder {
                "Choose a folder with games"
            } else {
                "Choose game files (select as many as you like)"
            });
            let picked = if folder {
                dialog.pick_folder().map(|p| vec![p])
            } else {
                dialog
                    .add_filter("Game images", &crate::rom::library::ROM_EXTENSIONS)
                    .pick_files()
            };
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(picked.unwrap_or_default());
            }
        });
    }

    /// Register files or folders in the background. Works for one file or thousands.
    /// The worker uses its own database connection so every screen stays responsive
    /// and can be browsed while the batch runs.
    pub(crate) fn add_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            self.notice.clear();
            self.rom_manager_state.status.clear();
            return;
        }
        if self.progress_busy() {
            let msg = "Another task is still running. Try adding again when it finishes.";
            self.notice = msg.into();
            self.rom_manager_state.status = msg.into();
            return;
        }
        self.notice = "Adding games...".into();
        self.rom_manager_state.status = self.notice.clone();
        let slot = self.add_report.clone();
        let progress = self.progress.clone();
        let data_dir = self.data_dir.clone();
        set_progress(&progress, "Looking for games...", 0, 0, "Scanning folders");
        let worker_progress = progress.clone();
        let spawned = thread::Builder::new()
            .name("nano-add-games".into())
            .spawn(move || {
                let work_progress = worker_progress.clone();
                let report = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let db_path = data_dir.join("nano.db");
                    let conn = match database::open(&db_path.to_string_lossy()) {
                        Ok(conn) => conn,
                        Err(e) => {
                            return crate::rom::library::AddReport {
                                failed: vec![format!("database: {e}")],
                                ..Default::default()
                            };
                        }
                    };
                    crate::application::RomUseCase::add_games_with(
                        &paths,
                        &conn,
                        &data_dir,
                        move |done, total, name| {
                            set_progress(&work_progress, "Adding games", done, total, name);
                        },
                    )
                }))
                .unwrap_or_else(|_| crate::rom::library::AddReport {
                    failed: vec!["Adding games stopped unexpectedly".into()],
                    ..Default::default()
                });
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(report);
                }
            });
        if let Err(e) = spawned {
            if let Ok(mut p) = self.progress.lock() {
                p.active = false;
            }
            self.notice = format!("Could not start adding games: {e}");
            self.rom_manager_state.status = self.notice.clone();
        }
    }

    /// Import every `.nanopack` found in `data/import`.
    /// Import: pick one or many .nanopack files, then unpack them in the background.
    pub(crate) fn import_nanopacks(&mut self) {
        if self.progress_busy() {
            let msg = "Another task is still running. Try importing again when it finishes.";
            self.notice = msg.into();
            self.rom_manager_state.status = msg.into();
            return;
        }
        let dir = self.data_dir.join("import");
        let _ = fs::create_dir_all(&dir);
        let data_dir = self.data_dir.clone();
        let slot = self.job_result.clone();
        let progress = self.progress.clone();
        self.announce("Choose .nanopack files in the window that just opened...");
        thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .set_title("Import .nanopack files")
                .set_directory(&dir)
                .add_filter("Nano packs", &["nanopack"])
                .pick_files()
                .unwrap_or_default();
            let message = if picked.is_empty() {
                "Import cancelled".to_string()
            } else if !claim_progress(&progress) {
                "Another task is still running. Try importing again when it finishes.".to_string()
            } else {
                let db_path = data_dir.join("nano.db");
                let message = match database::open(&db_path.to_string_lossy()) {
                    Err(e) => format!("Import failed: {e}"),
                    Ok(conn) => {
                        let total = picked.len();
                        let mut lookup = database::ImportLookup::load(&conn).unwrap_or_default();
                        let mut imported = 0;
                        let mut skipped = 0;
                        let mut failures: Vec<String> = Vec::new();
                        for (n, file) in picked.iter().enumerate() {
                            let name = file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                            set_progress(&progress, "Importing", n, total, &name);
                            if let Ok((manifest, rom_filename)) = crate::rom::bundler::NanopackBundle::peek_manifest(file) {
                                let dup_name = rom_filename.as_deref().map(|f| lookup.has_filename(f)).unwrap_or(false);
                                if dup_name || lookup.ids.contains(&manifest.game_id) {
                                    skipped += 1;
                                    continue;
                                }
                            }
                            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                crate::application::RomUseCase::import_nanopack(file, &conn, &data_dir)
                            }))
                            .unwrap_or_else(|_| Err("unexpected error while importing".into()));
                            match result {
                                Ok(game) => {
                                    let md5_hex = crate::rom::md5::md5_file(std::path::Path::new(&game.rom_path)).ok();
                                    lookup.record(&game.id, &game.rom_path, md5_hex.as_deref());
                                    imported += 1;
                                }
                                Err(e) => failures.push(format!("{name}: {e}")),
                            }
                        }
                        let mut msg = format!("Imported {imported} game(s)");
                        if skipped > 0 {
                            msg.push_str(&format!(", {skipped} duplicate(s) skipped"));
                        }
                        if !failures.is_empty() {
                            msg.push_str(&format!(", failed {}: {}", failures.len(), failures[0]));
                        }
                        msg
                    }
                };
                if let Ok(mut p) = progress.lock() {
                    p.active = false;
                }
                message
            };
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(message);
            }
        });
    }

    /// Export: choose where to save, then pack the selected game in the background.
    pub(crate) fn export_selected(&mut self) {
        if self.progress_busy() {
            let msg = "Another task is still running. Try exporting again when it finishes.";
            self.notice = msg.into();
            self.rom_manager_state.status = msg.into();
            return;
        }
        let Some(game) = self.rom_manager_state.focused_game().cloned() else {
            self.announce("Select a game in the list first, then press Export");
            return;
        };
        let dir = self.data_dir.join("exports");
        let _ = fs::create_dir_all(&dir);
        let safe: String = game
            .title
            .chars()
            .map(|ch| if ch.is_alphanumeric() || ch == ' ' || ch == '-' { ch } else { '_' })
            .collect();
        let default_name = format!("{}.nanopack", safe.trim());
        let data_dir = self.data_dir.clone();
        let slot = self.job_result.clone();
        let progress = self.progress.clone();
        self.announce(&format!("Choose where to save {}...", game.title));
        thread::spawn(move || {
            let target = rfd::FileDialog::new()
                .set_title("Export game as .nanopack")
                .set_directory(&dir)
                .set_file_name(&default_name)
                .add_filter("Nano packs", &["nanopack"])
                .save_file();
            let message = match target {
                None => "Export cancelled".to_string(),
                Some(out) => {
                    if !claim_progress(&progress) {
                        "Another task is still running. Try exporting again when it finishes.".to_string()
                    } else {
                        set_progress(&progress, "Exporting (big games take a while)", 0, 0, &game.title);
                        let db_path = data_dir.join("nano.db");
                        let result = match database::open(&db_path.to_string_lossy()) {
                            Ok(conn) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                crate::application::RomUseCase::export_nanopack(&game, &conn, &out)
                            }))
                            .unwrap_or_else(|_| Err("unexpected error while exporting".into())),
                            Err(e) => Err(e.to_string()),
                        };
                        if let Ok(mut p) = progress.lock() {
                            p.active = false;
                        }
                        match result {
                            Ok(()) => format!("Exported to {}", out.display()),
                            Err(e) => format!("Export failed: {e}"),
                        }
                    }
                }
            };
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(message);
            }
        });
    }
}
