//! Scraper API keys, metadata scanning, fix-match, and RetroAchievements handlers for NanoShell.

use super::*;

impl NanoShell {
    /// Fetch RetroAchievements progress once per game when enabled and configured.
    pub(crate) fn fetch_ra_progress_if_needed(&mut self, game: &Game) {
        let cfg = self.cfg().retroachievements;
        if !cfg.is_configured() || self.ra_progress.contains_key(&game.id) {
            return;
        }
        let Some(console_id) = crate::retroachievements::console_id_for_platform(&game.platform) else {
            self.ra_progress.insert(game.id.clone(), None);
            return;
        };
        // Mark as in-flight so repeated opens don't trigger duplicate requests.
        self.ra_progress.insert(game.id.clone(), Some("Loading…".into()));
        let game_id = game.id.clone();
        let title = game.title.clone();
        let lists = self.ra_lists.clone();
        let out = self.ra_pending.clone();
        let client = crate::retroachievements::RetroAchievementsClient::new(cfg.username, cfg.api_key);
        thread::spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(_) => return,
            };
            let label = rt.block_on(async move {
                let cached_list = lists.lock().ok().and_then(|m| m.get(&console_id).cloned());
                let entries = match cached_list {
                    Some(v) => v,
                    None => match client.fetch_game_list(console_id).await {
                        Ok(v) => {
                            if let Ok(mut m) = lists.lock() {
                                m.insert(console_id, v.clone());
                            }
                            v
                        }
                        Err(_) => return None,
                    },
                };
                let entry = crate::retroachievements::find_game_by_title(&entries, &title)?;
                let progress = client.fetch_user_progress(entry.id).await.ok()?;
                Some(progress.summary_label())
            });
            if let Ok(mut slot) = out.lock() {
                *slot = Some((game_id, label));
            }
        });
    }

    fn persist_credential(
        &mut self,
        value: String,
        removed_msg: &str,
        saved_msg: &str,
        update_cfg: impl FnOnce(&mut NanoConfig, String),
        update_state: impl FnOnce(&mut SettingsState, String),
    ) -> bool {
        let path = self.data_dir.join("nano.toml");
        let _ = crate::application::SettingsUseCase::update_and_save(
            &self.config,
            &path,
            |cfg| update_cfg(cfg, value.clone()),
        );
        let empty = value.is_empty();
        update_state(&mut self.settings_state, value);
        self.settings_state.status = if empty {
            removed_msg.into()
        } else {
            saved_msg.into()
        };
        !empty
    }

    /// Save the RetroAchievements username typed in Settings → RetroAchievements.
    pub(crate) fn save_ra_username(&mut self, cx: &mut Context<Self>) {
        let username = std::mem::take(&mut self.ra_username_draft).trim().to_string();
        self.persist_credential(
            username,
            "RetroAchievements username cleared",
            "RetroAchievements username saved",
            |cfg, v| cfg.retroachievements.username = v,
            |s, v| s.ra_username = v,
        );
        cx.notify();
    }

    /// Save the RetroAchievements Web API key typed in Settings → RetroAchievements.
    pub(crate) fn save_ra_key(&mut self, cx: &mut Context<Self>) {
        let key = std::mem::take(&mut self.ra_key_draft).trim().to_string();
        self.persist_credential(
            key,
            "RetroAchievements API key removed",
            "RetroAchievements API key saved",
            |cfg, v| cfg.retroachievements.api_key = v,
            |s, v| s.ra_api_key = v,
        );
        cx.notify();
    }

    /// Look up games that still have no cover or info using Hasheous + libretro-thumbnails.
    /// Quiet when there is nothing to do.
    pub(crate) fn scan_missing(&mut self, cx: &mut Context<Self>) {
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
                    this.fetch_metadata_mode(ids, true, cx);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Older versions stored some PS1 games as PS2, which opened them in the wrong emulator.
    /// Look at those discs once after start, off the UI thread, and correct what they say.
    pub(crate) fn correct_platforms(&mut self, cx: &mut Context<Self>) {
        let games: Vec<_> = self
            .all_games
            .iter()
            .filter(|g| g.platform == "PS2" || (g.platform == "PSP" && g.rom_path.to_ascii_lowercase().ends_with(".pbp")))
            .cloned()
            .collect();
        if games.is_empty() {
            return;
        }
        let db = self.db.clone();
        cx.spawn(async move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let corrected = cx
                .background_executor()
                .spawn(async move {
                    let mut corrected = 0;
                    for mut game in games {
                        // The database is only held for the short write, not while discs are read.
                        let Some(platform) = crate::rom::library::platform_on_disc(&game) else { continue };
                        let Ok(conn) = db.lock() else { break };
                        if crate::rom::library::store_platform(&mut game, platform, &conn).unwrap_or(false) {
                            corrected += 1;
                        }
                    }
                    corrected
                })
                .await;
            if corrected > 0 {
                let _ = this.update(cx, |this, cx| {
                    this.after_library_change();
                    let games = if corrected == 1 { "1 game".to_string() } else { format!("{corrected} games") };
                    this.announce(&format!("Moved {games} to PS1. They now open in DuckStation."));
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
                let search_title = if !game.rom_path.trim().is_empty() {
                    crate::rom::library::title_from_path(std::path::Path::new(&game.rom_path))
                } else {
                    game.title.clone()
                };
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
                // Even when the disc has no readable serial, still refresh from the initial ROM name.
                let (id, serial_note) = match &result {
                    Ok(serial) => (serial.clone(), format!("Serial {serial}")),
                    Err(e) => (original_id, format!("Serial not re-read ({e})")),
                };
                let _ = this.update(&mut app, |this, cx| {
                    this.rom_manager_state.status =
                        format!("{serial_note}. Looking up \"{search_title}\" online...");
                    this.after_library_change();
                    cx.notify();
                });
                let mut igdb = igdb;
                let message = match crate::application::RomUseCase::enrich_with_rawg_from_rom(
                    &id, db, &mut igdb,
                )
                .await
                {
                    Ok(Some(m)) => match m.cover_note {
                        None => format!("{serial_note}. Matched \"{}\", info and cover updated", m.title),
                        Some(n) => format!("{serial_note}. Matched \"{}\", info updated but {n}", m.title),
                    },
                    Ok(None) => format!("{serial_note}. No match found for \"{search_title}\""),
                    Err(e) => format!("{serial_note}. {e}"),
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
        self.fetch_metadata_mode(ids, false, cx);
    }

    pub(crate) fn fetch_metadata_mode(
        &mut self,
        ids: Vec<String>,
        from_rom_path: bool,
        cx: &mut Context<Self>,
    ) {
        if self.progress_busy() {
            let msg = "Another task is still running. Try again when it finishes.";
            self.notice = msg.into();
            self.quick_menu_state.status = msg.into();
            self.rom_manager_state.status = msg.into();
            return;
        }
        let igdb = cx.global::<RawgClient>().clone();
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
                // Pre-load all titles in a single query to avoid N+1 DB lookups inside the JoinSet.
                let titles = std::sync::Arc::new(
                    db.lock()
                        .ok()
                        .and_then(|c| database::load_titles_by_ids(&c, &ids).ok())
                        .unwrap_or_default(),
                );
                // Several games at once: each one is a few small web requests, so waiting
                // for them one by one wastes almost all of the time.
                let gate = std::sync::Arc::new(tokio::sync::Semaphore::new(6));
                let finished = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
                let mut jobs = tokio::task::JoinSet::new();
                for id in ids.iter().cloned() {
                    let (db, progress, gate, finished, titles, mut igdb) = (
                        db.clone(),
                        progress.clone(),
                        gate.clone(),
                        finished.clone(),
                        titles.clone(),
                        igdb.clone(),
                    );
                    jobs.spawn(async move {
                        let _slot = gate.acquire_owned().await.ok();
                        let title = titles.get(&id).cloned().unwrap_or_else(|| id.clone());
                        let out = if from_rom_path {
                            crate::application::RomUseCase::enrich_with_rawg_from_rom(&id, db, &mut igdb).await
                        } else {
                            crate::application::RomUseCase::enrich_with_rawg(&id, db, &mut igdb).await
                        };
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
