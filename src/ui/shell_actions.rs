//! Settings, Quick Menu, Emulator, Save, Cloud, Discord, ROM, and metadata action handlers for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn run_quick_action(&mut self, action: QuickAction, cx: &mut Context<Self>) {
        match action {
            QuickAction::Close => self.nav.clear_to_home(),
            QuickAction::ToggleSounds => {
                let on = !self.cfg().ui_sounds;
                self.set_sounds(on, cx);
            }
            QuickAction::ThemeNanoDark => self.apply_theme("Nano Dark", cx),
            QuickAction::ThemeDracula => self.apply_theme("Dracula", cx),
            QuickAction::ThemeCatppuccin => self.apply_theme("Catppuccin Mocha", cx),
            QuickAction::ThemeNord => self.apply_theme("Nord", cx),
            QuickAction::ThemeTokyoNight => self.apply_theme("Tokyo Night", cx),
            QuickAction::ThemeGruvbox => self.apply_theme("Gruvbox Dark", cx),
            QuickAction::CloudStatus => {
                let cfg = self.cfg();
                let signed_in = !cfg.cloud.server_url.trim().is_empty()
                    && !cfg.cloud.token.trim().is_empty();
                if !signed_in {
                    self.open_cloud_login();
                } else {
                    self.update_cloud_status();
                    if self.syncing.load(std::sync::atomic::Ordering::SeqCst) {
                        self.quick_menu_state.status = "A sync is already running".into();
                    } else {
                        self.start_cloud_sync(0, None);
                        self.quick_menu_state.status = "Syncing with your Nano server…".into();
                    }
                }
            }
            QuickAction::ScanLibrary => self.scan_library(cx),
            QuickAction::RomManager => { self.nav.push(View::RomManager); }
            QuickAction::Library => { self.nav.push(View::Library); }
            QuickAction::AddGames => { self.nav.push(View::FileBrowser); }
            QuickAction::Emulators => { self.nav.push(View::Emulators); }
            QuickAction::Saves => self.open_saves(),
            QuickAction::Settings => { self.nav.push(View::Settings); }
        }
    }

    pub(crate) fn run_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
        match action {
            SettingsAction::Back => { let _ = self.nav.pop(); }
            SettingsAction::SaveConfig => {
                let path = self.data_dir.join("nano.toml");
                let result = match self.config.lock() {
                    Ok(cfg) => crate::application::SettingsUseCase::save(&cfg, &path)
                        .map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                };
                self.settings_state.status = match result {
                    Ok(()) => format!("Saved to {}", path.display()),
                    Err(e) => format!("Save failed: {e}"),
                };
            }
            SettingsAction::CycleTheme => {
                let next_theme = self.settings_state.cycle_theme();
                self.apply_theme(&next_theme, cx);
            }
            SettingsAction::ToggleSounds => {
                let on = self.settings_state.toggle_sounds();
                self.set_sounds(on, cx);
            }
            SettingsAction::ToggleReduceMotion => {
                let on = self.settings_state.toggle_reduce_motion();
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.reduce_motion = on,
                );
                crate::ui::components::busy::set_reduce_motion(on);
                self.settings_state.status = format!("Reduce motion: {}", if on { "On" } else { "Off" });
                cx.notify();
            }
            SettingsAction::ToggleLargeText => {
                let on = self.settings_state.toggle_large_text();
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.large_text = on,
                );
                self.text_scale = if on { 1.25 } else { 1.0 };
                self.settings_state.status = format!("Large text: {}", if on { "On" } else { "Off" });
                cx.notify();
            }
            SettingsAction::ToggleVibration => {
                self.settings_state.vibration = !self.settings_state.vibration;
                let on = self.settings_state.vibration;
                self.settings_state.status = format!("Vibration: {}", if on { "On" } else { "Off" });
                cx.notify();
            }
            SettingsAction::ToggleAutoScan => {
                self.settings_state.auto_scan = !self.settings_state.auto_scan;
                let on = self.settings_state.auto_scan;
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.auto_scan = on,
                );
                self.settings_state.status = if on {
                    "Auto-scan: On. New games get covers and info from RAWG".into()
                } else {
                    "Auto-scan: Off. Use Update games to fetch covers and info".into()
                };
                if on {
                    self.scan_missing(cx);
                }
                cx.notify();
            }
            SettingsAction::ToggleDownloadCovers => {
                self.settings_state.download_covers = !self.settings_state.download_covers;
                let on = self.settings_state.download_covers;
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.download_covers = on,
                );
                crate::rom::rawg::set_download_covers(on);
                self.settings_state.status = format!("Download covers: {}", if on { "On" } else { "Off" });
                cx.notify();
            }
            SettingsAction::EditGamesDbKey => {
                self.tgdb_key_draft = self.cfg().thegamesdb.api_key;
                self.keyboard_state = Some(KeyboardState::default());
                self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::GamesDbKey, field: 0 });
                cx.global::<AudioPlayer>().play_modal(true);
                cx.notify();
            }
            SettingsAction::ToggleRetroAchievements => {
                let on = !self.cfg().retroachievements.enabled;
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.retroachievements.enabled = on,
                );
                self.settings_state.ra_enabled = on;
                self.settings_state.status = if on {
                    "RetroAchievements enabled".into()
                } else {
                    "RetroAchievements turned off".into()
                };
                cx.notify();
            }
            SettingsAction::EditRaUsername => {
                self.ra_username_draft = self.cfg().retroachievements.username;
                self.keyboard_state = Some(KeyboardState::default());
                self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::RaUsername, field: 0 });
                cx.global::<AudioPlayer>().play_modal(true);
                cx.notify();
            }
            SettingsAction::EditRaApiKey => {
                self.ra_key_draft = self.cfg().retroachievements.api_key;
                self.keyboard_state = Some(KeyboardState::default());
                self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::RaApiKey, field: 0 });
                cx.global::<AudioPlayer>().play_modal(true);
                cx.notify();
            }
            SettingsAction::EditRawgKey => {
                self.rawg_key_draft = self.cfg().rawg.api_key;
                self.keyboard_state = Some(KeyboardState::default());
                self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::RawgKey, field: 0 });
                cx.global::<AudioPlayer>().play_modal(true);
                cx.notify();
            }
            SettingsAction::ToggleDiscord => {
                let on = !self.cfg().discord.is_on();
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.discord.enabled = Some(on),
                );
                self.apply_discord_config();
                let cfg = self.cfg();
                self.settings_state.status = if !on {
                    "Discord status turned off".into()
                } else if cfg.discord.effective_id().is_empty() {
                    "Discord status needs an Application ID: open Custom application".into()
                } else {
                    "Discord status is on. It shows when you play a game".into()
                };
                cx.notify();
            }
            SettingsAction::OpenCloudLogin(field) => self.open_cloud_login_at(field),
            SettingsAction::SignOutCloud => {
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.cloud.token.clear(),
                );
                self.settings_state.status = "Signed out. Saves on this device are untouched".into();
                self.refresh_saves();
                self.update_cloud_status();
                self.refresh_quick_menu(None);
                cx.notify();
            }
            SettingsAction::SyncCloudNow => {
                self.update_cloud_status();
                if self.syncing.load(std::sync::atomic::Ordering::SeqCst) {
                    self.settings_state.status = "A sync is already running".into();
                } else {
                    self.settings_state.status = "Syncing with your Nano server…".into();
                    self.start_cloud_sync(0, None);
                }
                cx.notify();
            }
            SettingsAction::CheckForUpdates => {
                if crate::updater::is_busy() {
                    self.settings_state.status = "An update is already in progress".into();
                } else if let Err(e) = crate::updater::start(&self.data_dir) {
                    self.settings_state.status = format!("Update failed: {e}");
                }
                cx.notify();
            }
            SettingsAction::OpenEmulators => { self.nav.push(View::Emulators); }
            SettingsAction::OpenDiscord => self.open_discord_setup(),
        }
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

    // ----- adding games --------------------------------------------------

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


    pub(crate) fn run_emulator_action(&mut self) {
        if let Some(menu) = self.emulators_state.menu.clone() {
            let entries = menu.entries();
            let Some(entry) = entries.get(menu.focused) else { return };
            self.emulators_state.menu = None;
            self.emulators_state.status = match &entry.action {
                EmuAction::Install(id) => match installer::install(id) {
                    Ok(()) => "Installing... this can take a minute".into(),
                    Err(e) => e,
                },
                EmuAction::Remove(id) => match installer::remove(id) {
                    Ok(()) => "Removed".into(),
                    Err(e) => e,
                },
                _ => String::new(),
            };
            return;
        }
        let cards = crate::ui::views::emulators::cards();
        let Some(card) = cards.get(self.emulators_state.focused) else { return };
        match &card.action {
            EmuAction::Install(id) => {
                self.emulators_state.status = match installer::install(id) {
                    Ok(()) => "Installing... this can take a minute".into(),
                    Err(e) => e,
                };
            }
            EmuAction::OpenMenu(id) => {
                self.emulators_state.menu = Some(crate::ui::views::emulators::EmuMenu {
                    id: id.clone(),
                    name: card.name.clone(),
                    focused: 0,
                });
            }
            EmuAction::Busy => self.emulators_state.status = "Still working, please wait".into(),
            EmuAction::Unsupported => {
                self.emulators_state.status = "This emulator has no build for your computer".into();
            }
            EmuAction::Remove(id) => {
                self.emulators_state.status = match installer::remove(id) {
                    Ok(()) => "Removed".into(),
                    Err(e) => e,
                };
            }
            EmuAction::Back => {
                let _ = self.nav.pop();
                self.emulators_state.status.clear();
            }
        }
    }

    pub(crate) fn refresh_saves(&mut self) {
        let backups = self.data_dir.join("backups");
        let cloud = self.cloud_cfg();
        let name = self.cfg().cloud.username;
        let account = if cloud.is_set() { Some(name.as_str()) } else { None };
        if let Ok(db) = self.db.lock() {
            self.saves_state.refresh(&db, &backups, account);
        }
    }

    /// Open the sign-in screen, prefilled with the current server and username.
    pub(crate) fn open_cloud_login(&mut self) {
        self.open_cloud_login_at(None);
    }

    /// Open the sign-in screen, optionally focusing one field (0 host, 1 username, 2 password).
    pub(crate) fn open_cloud_login_at(&mut self, field: Option<usize>) {
        let cfg = self.cfg();
        let st = &mut self.cloud_login_state;
        st.server = cfg.cloud.server_url;
        st.username = cfg.cloud.username;
        st.password.clear();
        st.focused = field
            .map(|f| f.min(2))
            .unwrap_or(if st.server.is_empty() { 0 } else if st.username.is_empty() { 1 } else { 2 });
        st.status.clear();
        st.busy = false;
        self.nav.push(View::CloudLogin);
    }

    pub(crate) fn submit_cloud_login(&mut self, cx: &mut Context<Self>) {
        let st = &mut self.cloud_login_state;
        if st.busy {
            return;
        }
        if st.server.trim().is_empty() || st.username.trim().is_empty() || st.password.is_empty() {
            st.status = "Fill in the server address, username and password".into();
            cx.notify();
            return;
        }
        st.busy = true;
        st.status = "Connecting...".into();
        let (server, user, pass) = (st.server.clone(), st.username.clone(), st.password.clone());
        let slot = self.login_result.clone();
        thread::spawn(move || {
            let result = crate::application::CloudSyncUseCase::login(&server, &user, &pass)
                .map(|(token, created)| (token, created, server.trim().to_string(), user.trim().to_string()));
            if let Ok(mut s) = slot.lock() {
                *s = Some(result);
            }
        });
        cx.notify();
    }

    /// Typing in the sign-in form.
    pub(crate) fn login_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let m = &ev.keystroke.modifiers;
        // X opens the on-screen keyboard for the focused text field; Y toggles password visibility.
        if key == "y" && self.cloud_login_state.focused == 2 {
            self.cloud_login_state.reveal_password = !self.cloud_login_state.reveal_password;
            cx.notify();
            return;
        }
        if key == "x" && self.cloud_login_state.focused < 3 {
            let target = match self.cloud_login_state.focused {
                0 => KeyboardTarget::CloudServer,
                1 => KeyboardTarget::CloudUsername,
                _ => KeyboardTarget::CloudPassword,
            };
            self.keyboard_state = Some(KeyboardState::default());
            self.keyboard_edit = Some(KeyboardEdit { target, field: self.cloud_login_state.focused });
            cx.notify();
            return;
        }
        match key {
            "escape" => {
                let _ = self.nav.pop();
            }
            "tab" if m.shift => self.cloud_login_state.move_focus(-1),
            "tab" | "down" => self.cloud_login_state.move_focus(1),
            "up" => self.cloud_login_state.move_focus(-1),
            "enter" => match self.cloud_login_state.focused {
                0..=1 => self.cloud_login_state.move_focus(1),
                2 | 3 => {
                    self.cloud_login_state.focused = 3;
                    self.submit_cloud_login(cx);
                }
                _ => { let _ = self.nav.pop(); }
            },
            "backspace" => self.cloud_login_state.backspace(),
            "v" if m.control || m.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.cloud_login_state.type_text(&text);
                }
            }
            _ => {
                if !(m.control || m.platform || m.alt) {
                    if let Some(text) = ev.keystroke.key_char.clone() {
                        self.cloud_login_state.type_text(&text);
                    }
                }
            }
        }
        cx.notify();
    }

    /// Pick up the sign-in answer.
    pub(crate) fn finish_cloud_login(&mut self, result: Result<(String, bool, String, String), String>, cx: &mut Context<Self>) {
        self.cloud_login_state.busy = false;
        match result {
            Ok((token, created, server, user)) => {
                if let Ok(mut cfg) = self.config.lock() {
                    cfg.cloud.server_url = server;
                    cfg.cloud.username = user.clone();
                    cfg.cloud.token = token;
                }
                let path = self.data_dir.join("nano.toml");
                let saved = self.config.lock().map(|c| c.save(&path).map_err(|e| e.to_string())).unwrap_or(Ok(()));
                self.cloud_login_state.password.clear();
                self.update_cloud_status();
                self.refresh_quick_menu(None);
                self.open_saves();
                let text = match saved {
                    Ok(()) if created => format!("Account '{user}' created. Syncing your saves..."),
                    Ok(()) => format!("Signed in as {user}. Syncing your saves..."),
                    Err(e) => format!("Signed in, but could not remember it: {e}"),
                };
                self.announce(&text);
                self.saves_state.status = text;
                self.start_cloud_sync(0, None);
            }
            Err(e) => {
                self.cloud_login_state.status = e;
            }
        }
        cx.notify();
    }

    /// The game ended: stop watching its saves and clear the Discord status.
    pub(crate) fn end_play(&mut self) {
        if let Some(flag) = self.watch_flag.take() {
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        self.presence.clear();
    }

    /// Push the saved Discord settings to the presence worker and the Settings screen.
    pub(crate) fn apply_discord_config(&mut self) {
        let cfg = self.cfg().discord;
        self.presence.set_client_id(&cfg.effective_id());
        self.settings_state.discord_enabled = cfg.is_on();
        self.settings_state.discord_custom_id = cfg.client_id.trim().to_string();
    }

    /// Open the Discord setup screen, prefilled with the saved settings.
    pub(crate) fn open_discord_setup(&mut self) {
        let cfg = self.cfg().discord;
        self.discord_state = crate::ui::views::discord_setup::DiscordState {
            enabled: cfg.is_on(),
            id: cfg.client_id.trim().to_string(),
            builtin: !crate::discord::DEFAULT_APP_ID.is_empty(),
            focused: 0,
            status: String::new(),
        };
        self.nav.push(View::Discord);
    }

    pub(crate) fn save_discord(&mut self, cx: &mut Context<Self>) {
        let id = self.discord_state.id.trim().to_string();
        let enabled = self.discord_state.enabled;
        if !id.is_empty() && !crate::discord::valid_app_id(&id) {
            self.discord_state.status = "The Application ID is a long number (about 18 digits)".into();
            return;
        }
        let path = self.data_dir.join("nano.toml");
        let _ = crate::application::SettingsUseCase::update_and_save(
            &self.config,
            &path,
            |cfg| {
                cfg.discord.client_id = id.clone();
                cfg.discord.enabled = Some(enabled);
            },
        );
        self.apply_discord_config();
        let usable = !self.cfg().discord.effective_id().is_empty();
        self.settings_state.status = if !enabled {
            "Discord status turned off".into()
        } else if !usable {
            "Discord status is on but needs an Application ID to connect".into()
        } else {
            "Discord status is on. It shows when you play a game".into()
        };
        let _ = self.nav.pop();
        cx.notify();
    }

    /// Save the TheGamesDB key typed in Settings → Library and use it right away.
    pub(crate) fn save_tgdb_key(&mut self, cx: &mut Context<Self>) {
        let key = std::mem::take(&mut self.tgdb_key_draft).trim().to_string();
        let path = self.data_dir.join("nano.toml");
        let _ = crate::application::SettingsUseCase::update_and_save(
            &self.config,
            &path,
            |cfg| cfg.thegamesdb.api_key = key.clone(),
        );
        let rawg = self.cfg().rawg.api_key;
        cx.set_global(RawgClient::new(rawg).with_thegamesdb(key.clone()));
        self.settings_state.tgdb_key = key.clone();
        if key.is_empty() {
            self.settings_state.status = "TheGamesDB key removed".into();
        } else {
            self.settings_state.status = "TheGamesDB key saved".into();
            if self.cfg().auto_scan {
                self.scan_missing(cx);
            }
        }
        cx.notify();
    }

    /// Save the RetroAchievements username typed in Settings → RetroAchievements.
    pub(crate) fn save_ra_username(&mut self, cx: &mut Context<Self>) {
        let username = std::mem::take(&mut self.ra_username_draft).trim().to_string();
        let path = self.data_dir.join("nano.toml");
        let _ = crate::application::SettingsUseCase::update_and_save(
            &self.config,
            &path,
            |cfg| cfg.retroachievements.username = username.clone(),
        );
        self.settings_state.ra_username = username.clone();
        self.settings_state.status = if username.is_empty() {
            "RetroAchievements username cleared".into()
        } else {
            "RetroAchievements username saved".into()
        };
        cx.notify();
    }

    /// Save the RetroAchievements Web API key typed in Settings → RetroAchievements.
    pub(crate) fn save_ra_key(&mut self, cx: &mut Context<Self>) {
        let key = std::mem::take(&mut self.ra_key_draft).trim().to_string();
        let path = self.data_dir.join("nano.toml");
        let _ = crate::application::SettingsUseCase::update_and_save(
            &self.config,
            &path,
            |cfg| cfg.retroachievements.api_key = key.clone(),
        );
        self.settings_state.ra_api_key = key.clone();
        self.settings_state.status = if key.is_empty() {
            "RetroAchievements API key removed".into()
        } else {
            "RetroAchievements API key saved".into()
        };
        cx.notify();
    }

    /// Save the RAWG key typed in Settings → Library and use it right away.
    pub(crate) fn save_rawg_key(&mut self, cx: &mut Context<Self>) {
        let key = std::mem::take(&mut self.rawg_key_draft).trim().to_string();
        let path = self.data_dir.join("nano.toml");
        let _ = crate::application::SettingsUseCase::update_and_save(
            &self.config,
            &path,
            |cfg| cfg.rawg.api_key = key.clone(),
        );
        let tgdb = self.cfg().thegamesdb.api_key;
        cx.set_global(RawgClient::new(key.clone()).with_thegamesdb(tgdb));
        self.settings_state.rawg_key = key.clone();
        if key.is_empty() {
            self.settings_state.status = "RAWG key removed. Covers and info are off".into();
        } else {
            self.settings_state.status = "RAWG key saved".into();
            if self.cfg().auto_scan {
                self.scan_missing(cx);
            }
        }
        cx.notify();
    }

    /// Look up games that still have no cover or info (new games, or ones added before a RAWG
    /// key existed). Quiet when there is nothing to do or no key.
    pub(crate) fn scan_missing(&mut self, cx: &mut Context<Self>) {
        if !cx.global::<RawgClient>().has_key() {
            return;
        }
        let ids: Vec<String> = self
            .db
            .lock()
            .ok()
            .map(|c| {
                c.prepare("SELECT id FROM games WHERE (cover_path IS NULL OR cover_path = '') AND igdb_id IS NULL")
                    .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        if !ids.is_empty() {
            self.fetch_metadata(ids, cx);
        }
    }

    pub(crate) fn discord_state_focus(&mut self, i: usize) {
        self.discord_state.focused = i;
    }

    pub(crate) fn discord_save_click(&mut self, cx: &mut Context<Self>) {
        self.save_discord(cx);
    }

    pub(crate) fn discord_back(&mut self) {
        let _ = self.nav.pop();
    }

    /// Focus order on the Discord screen: 0 switch, 1 custom ID field, 2 save, 3 back.
    pub(crate) const DISCORD_ROWS: usize = 4;

    pub(crate) fn discord_toggle(&mut self) {
        self.discord_state.enabled = !self.discord_state.enabled;
    }

    pub(crate) fn discord_open_keyboard(&mut self, cx: &mut Context<Self>) {
        self.discord_state.focused = 1;
        self.keyboard_state = Some(KeyboardState::default());
        self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::DiscordId, field: 0 });
        cx.notify();
    }

    pub(crate) fn discord_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let m = &ev.keystroke.modifiers;
        // X opens the on-screen keyboard for the custom ID field.
        if key == "x" && self.discord_state.focused == 1 {
            self.discord_open_keyboard(cx);
            return;
        }
        match key {
            "escape" => { let _ = self.nav.pop(); }
            "tab" | "down" => {
                self.discord_state.focused = (self.discord_state.focused + 1) % Self::DISCORD_ROWS
            }
            "up" => {
                self.discord_state.focused =
                    (self.discord_state.focused + Self::DISCORD_ROWS - 1) % Self::DISCORD_ROWS
            }
            "enter" => match self.discord_state.focused {
                0 => self.discord_toggle(),
                1 => self.discord_open_keyboard(cx),
                3 => { let _ = self.nav.pop(); }
                _ => self.save_discord(cx),
            },
            " " | "space" if self.discord_state.focused == 0 => self.discord_toggle(),
            "backspace" if self.discord_state.focused == 1 => {
                self.discord_state.id.pop();
            }
            "v" if (m.control || m.platform) && self.discord_state.focused == 1 => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.discord_state.type_text(&text);
                }
            }
            _ => {
                if self.discord_state.focused == 1 && !(m.control || m.platform || m.alt) {
                    if let Some(t) = ev.keystroke.key_char.clone() {
                        self.discord_state.type_text(&t);
                    }
                }
            }
        }
        cx.notify();
    }

    /// Open the Saves screen with a fresh scan.
    pub(crate) fn open_saves(&mut self) {
        self.saves_state.status.clear();
        self.saves_state.menu = None;
        self.refresh_saves();
        self.nav.push(View::Saves);
    }

    /// Open the save options popup for a card, either at the mouse pointer or centred
    /// (keyboard Enter / gamepad A or Options).
    pub(crate) fn open_save_menu(
        &mut self,
        card: usize,
        pos: Option<gpui_kit::Point<gpui_kit::Pixels>>,
        cx: &mut Context<Self>,
    ) {
        if card >= self.saves_state.card_count() {
            return;
        }
        if pos.is_some()
            && self
                .saves_state
                .menu
                .as_ref()
                .is_some_and(|m| m.card == card && m.pos.is_some())
        {
            self.close_save_menu(cx);
            return;
        }
        cx.global::<AudioPlayer>().play_modal(true);
        self.saves_state.focused = card;
        self.saves_state.menu = Some(SaveMenu { card, focused: 0, pos });
        cx.notify();
    }

    pub(crate) fn close_save_menu(&mut self, cx: &mut Context<Self>) {
        if self.saves_state.menu.take().is_some() {
            cx.global::<AudioPlayer>().play_modal(false);
            cx.notify();
        }
    }

    /// Click (or Enter on) an entry of the save options popup.
    pub(crate) fn save_menu_click(&mut self, entry: usize, cx: &mut Context<Self>) {
        let Some(menu) = self.saves_state.menu.clone() else { return };
        let entries = self.saves_state.menu_entries(menu.card);
        let Some(chosen) = entries.get(entry) else { return };
        let action = chosen.action.clone();
        self.saves_state.menu = None;
        self.run_save_action(action, cx);
    }

    pub(crate) fn run_save_action(&mut self, action: SaveAction, cx: &mut Context<Self>) {
        let backups = self.data_dir.join("backups");
        self.saves_state.status = match action {
            SaveAction::Open(dir) => {
                let _ = fs::create_dir_all(&dir);
                match crate::application::SavesUseCase::open_folder(&dir) {
                    Ok(()) => format!("Opened {}", dir.display()),
                    Err(e) => format!("Could not open the folder: {e}"),
                }
            }
            SaveAction::Backup(path) => match crate::application::SavesUseCase::backup(&path, &backups) {
                Ok(dest) => {
                    self.refresh_saves();
                    format!("Backed up to {}", dest.display())
                }
                Err(e) => format!("Backup failed: {e}"),
            },
            SaveAction::BackupAll(paths) => {
                let total = paths.len();
                let mut done = 0usize;
                let mut dest_dir = None;
                let mut first_error = None;
                for path in &paths {
                    match crate::application::SavesUseCase::backup(path, &backups) {
                        Ok(dest) => {
                            done += 1;
                            dest_dir = dest.parent().map(|p| p.display().to_string());
                        }
                        Err(e) => {
                            if first_error.is_none() {
                                first_error = Some(e.to_string());
                            }
                        }
                    }
                }
                self.refresh_saves();
                match first_error {
                    None if done == 0 => "There are no saves to back up".to_string(),
                    None => format!(
                        "Backed up {done} save file{} to {}",
                        if done == 1 { "" } else { "s" },
                        dest_dir.unwrap_or_else(|| backups.display().to_string())
                    ),
                    Some(e) => format!(
                        "Backed up {done} of {total} save files. Some failed: {e}"
                    ),
                }
            }
            SaveAction::Account => {
                self.open_cloud_login();
                String::new()
            }
            SaveAction::SignOut => {
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.cloud.token.clear(),
                );
                self.refresh_saves();
                self.update_cloud_status();
                self.refresh_quick_menu(None);
                "Signed out. Saves on this device are untouched".to_string()
            }
            SaveAction::Sync => {
                if !self.cloud_cfg().is_set() {
                    self.open_cloud_login();
                    String::new()
                } else if self.syncing.load(std::sync::atomic::Ordering::SeqCst) {
                    "A sync is already running".into()
                } else {
                    self.start_cloud_sync(0, None);
                    "Syncing with your Nano server...".into()
                }
            }
            SaveAction::None => String::new(),
            SaveAction::Back => {
                let _ = self.nav.pop();
                String::new()
            }
        };
        cx.notify();
    }

    /// Click an emulator card: focus it and run its action (or open its menu).
    pub(crate) fn emulator_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.emulators_state.focused = index;
        self.run_emulator_action();
        cx.notify();
    }

    /// Click an entry in the installed-emulator action popup.
    pub(crate) fn emulator_menu_click(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = self.emulators_state.menu.as_mut() {
            menu.focused = index;
        }
        self.run_emulator_action();
        cx.notify();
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
                        let mut imported = 0;
                        let mut failures: Vec<String> = Vec::new();
                        for (n, file) in picked.iter().enumerate() {
                            let name = file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                            set_progress(&progress, "Importing", n, total, &name);
                            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                crate::application::RomUseCase::import_nanopack(file, &conn, &data_dir)
                            }))
                            .unwrap_or_else(|_| Err("unexpected error while importing".into()));
                            match result {
                                Ok(_) => imported += 1,
                                Err(e) => failures.push(format!("{name}: {e}")),
                            }
                        }
                        if failures.is_empty() {
                            format!("Imported {imported} game(s)")
                        } else {
                            format!("Imported {imported}, failed {}: {}", failures.len(), failures[0])
                        }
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

    /// Show a message on every screen's status line and as a toast.
    pub(crate) fn announce(&mut self, text: &str) {
        self.notice = text.to_string();
        self.rom_manager_state.status = text.to_string();
        self.quick_menu_state.status = text.to_string();
        let lower = text.to_lowercase();
        let kind = if lower.contains("could not") || lower.contains("failed") || lower.contains("error") {
            components::NotificationKind::Error
        } else if lower.contains("warn") || lower.contains("not installed") {
            components::NotificationKind::Warning
        } else {
            components::NotificationKind::Info
        };
        let ttl = components::notifications::ttl(kind);
        self.notifications.push(components::Notification {
            id: self.notifications.len() as u64 + crate::ui::components::busy::anim_ms() as u64,
            title: "Nano".to_string(),
            body: Some(text.to_string()),
            kind,
            expires_at: std::time::Instant::now() + ttl,
        });
        if self.notifications.len() > 3 {
            let extra = self.notifications.len() - 3;
            self.notifications.drain(0..extra);
        }
    }

    /// Fix Match button: re-read every game's disc serial, then refresh all info and covers.
    pub(crate) fn fix_match_all(&mut self, cx: &mut Context<Self>) {
        if self.progress_busy() {
            let msg = "Another task is still running. Try updating games again when it finishes.";
            self.notice = msg.into();
            self.rom_manager_state.status = msg.into();
            return;
        }
        let games = self
            .db
            .lock()
            .ok()
            .and_then(|c| {
                let repo = crate::infrastructure::database::SqliteGameRepository(&c);
                crate::application::LibraryUseCase::new(&repo)
                    .load_games(None)
                    .ok()
            })
            .unwrap_or_default();
        if games.is_empty() {
            self.announce("No games to update yet");
            return;
        }
        let total = games.len();
        self.announce(&format!("Updating {total} game(s)..."));
        set_progress(&self.progress, "Re-reading discs", 0, total, "Starting");
        let data_dir = self.data_dir.clone();
        let progress = self.progress.clone();
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                // Reading discs is slow: do it off the UI thread, on the job's own connection.
                let ids = app
                    .background_executor()
                    .spawn(async move {
                        let db_path = data_dir.join("nano.db");
                        let conn = database::open(&db_path.to_string_lossy()).ok();
                        let mut ids = Vec::with_capacity(total);
                        for (n, mut game) in games.into_iter().enumerate() {
                            set_progress(&progress, "Re-reading discs", n, total, &game.title);
                            let original = game.id.clone();
                            let id = match conn.as_ref() {
                                Some(conn) => crate::application::RomUseCase::fix_match(&mut game, conn).unwrap_or(original),
                                None => original,
                            };
                            ids.push(id);
                        }
                        if let Ok(mut p) = progress.lock() {
                            p.active = false;
                        }
                        ids
                    })
                    .await;
                let _ = this.update(&mut app, |this, cx| {
                    this.after_library_change();
                    this.fetch_metadata(ids, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Update one game (right click on its card): re-read the serial, then refresh info and cover.
    pub(crate) fn fix_match_game(&mut self, game: crate::core::models::Game, cx: &mut Context<Self>) {
        self.announce(&format!("Updating {}...", game.title));
        let db = self.db.clone();
        let igdb = cx.global::<RawgClient>().clone();
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let title = game.title.clone();
                let original_id = game.id.clone();
                // Reading the disc can take a moment: do it off the UI thread.
                let worker_db = db.clone();
                let result = app
                    .background_executor()
                    .spawn(async move {
                        let mut game = game;
                        match worker_db.lock() {
                            Ok(conn) => crate::application::RomUseCase::fix_match(&mut game, &conn),
                            Err(e) => Err(e.to_string()),
                        }
                    })
                    .await;
                // Even when the disc has no readable serial, still refresh from RAWG by title.
                let (id, serial_note) = match &result {
                    Ok(serial) => (serial.clone(), format!("Serial {serial}")),
                    Err(e) => (original_id, format!("Serial not re-read ({e})")),
                };
                let _ = this.update(&mut app, |this, cx| {
                    this.rom_manager_state.status = format!("{serial_note}. Looking up \"{title}\" online...");
                    this.after_library_change();
                    cx.notify();
                });
                let message = if !igdb.has_key() {
                    format!("{serial_note}. No lookup key: add TheGamesDB or RAWG in Settings → Library")
                } else {
                    let mut igdb = igdb;
                    match crate::application::RomUseCase::enrich_with_rawg(&id, db, &mut igdb).await {
                        Ok(Some(m)) => match m.cover_note {
                            None => format!("{serial_note}. Matched \"{}\", info and cover updated", m.title),
                            Some(n) => format!("{serial_note}. Matched \"{}\", info updated but {n}", m.title),
                        },
                        Ok(None) => format!("{serial_note}. No RAWG match for \"{title}\""),
                        Err(e) => format!("{serial_note}. {e}"),
                    }
                };
                let _ = this.update(&mut app, |this, cx| {
                    this.announce(&message);
                    this.after_library_change();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Fetch RAWG metadata for every registered game in the background.
    pub(crate) fn scan_library(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .db
            .lock()
            .ok()
            .and_then(|c| {
                let repo = crate::infrastructure::database::SqliteGameRepository(&c);
                crate::application::LibraryUseCase::new(&repo)
                    .load_games(None)
                    .ok()
            })
            .map(|games| games.into_iter().map(|g| g.id).collect())
            .unwrap_or_default();
        if ids.is_empty() {
            self.quick_menu_state.status = "No games to scan".into();
            return;
        }
        self.fetch_metadata(ids, cx);
    }

    /// Look the given games up on RAWG (title, cover, summary) in the background and
    /// report progress on every screen that has a status line.
    pub(crate) fn fetch_metadata(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if self.progress_busy() {
            let msg = "Another task is still running. Try again when it finishes.";
            self.notice = msg.into();
            self.quick_menu_state.status = msg.into();
            self.rom_manager_state.status = msg.into();
            return;
        }
        let igdb = cx.global::<RawgClient>().clone();
        if !igdb.has_key() {
            let msg = "Covers and info need a RAWG key: add it in Settings → Library (free at rawg.io/apidocs)";
            self.announce(msg);
            return;
        }
        let msg = format!("Fetching covers and info for {} game(s)...", ids.len());
        self.notice = msg.clone();
        self.quick_menu_state.status = msg.clone();
        self.rom_manager_state.status = msg;
        set_progress(&self.progress, "Fetching covers and info", 0, ids.len(), "Starting");
        let db = self.db.clone();
        let progress = self.progress.clone();
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let total = ids.len();
                let mut updated = 0;
                let mut first_error: Option<String> = None;
                let mut first_cover_note: Option<String> = None;
                // Several games at once: each one is a few small web requests, so waiting
                // for them one by one wastes almost all of the time.
                let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(6));
                let finished = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let mut jobs = tokio::task::JoinSet::new();
                for id in ids.iter().cloned() {
                    let (db, progress, gate, finished, mut igdb) =
                        (db.clone(), progress.clone(), gate.clone(), finished.clone(), igdb.clone());
                    jobs.spawn(async move {
                        let _slot = gate.acquire_owned().await.ok();
                        let title = db
                            .lock()
                            .ok()
                            .and_then(|c| {
                                c.query_row("SELECT title FROM games WHERE id = ?1", [&id], |r| r.get::<_, String>(0)).ok()
                            })
                            .unwrap_or_else(|| id.clone());
                        let out = crate::application::RomUseCase::enrich_with_rawg(&id, db, &mut igdb).await;
                        let n = finished.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                        set_progress(&progress, "Fetching covers and info", n, total, &title);
                        out.map(|o| o.map(|m| (m.title, m.cover_note))).map_err(|e| e.to_string())
                    });
                }
                set_progress(&progress, "Fetching covers and info", 0, total, "Starting");
                while let Some(done) = jobs.join_next().await {
                    match done {
                        Ok(Ok(Some((title, note)))) => {
                            updated += 1;
                            if let Some(n) = note {
                                first_cover_note.get_or_insert(format!("{title}: {n}"));
                            }
                        }
                        Ok(Ok(None)) => {}
                        Ok(Err(e)) => {
                            first_error.get_or_insert(e);
                        }
                        Err(_) => {}
                    }
                }
                let mut message = format!("Info found for {updated} of {total} game(s)");
                if let Some(n) = first_cover_note {
                    message.push_str(&format!("  ·  {n}"));
                }
                if let Some(e) = first_error {
                    message.push_str(&format!("  ·  {e}"));
                }
                if let Ok(mut p) = progress.lock() {
                    p.active = false;
                }
                let _ = this.update(&mut app, |this, cx| {
                    this.announce(&message);
                    this.after_library_change();
                    cx.notify();
                });
            }
        })
        .detach();
    }

}
