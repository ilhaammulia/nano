//! Emulator launch, play session lifecycle, and in-game Guide menu handlers for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn launch_focused(&mut self) {
        if self.pending_launch.is_some() {
            return;
        }
        let Some(game) = self.games.get(self.focused).cloned() else {
            self.notice = "Nothing to launch yet. Import a game in the ROM Manager.".into();
            return;
        };
        // Pull the newest saves from the Nano server first, then start the game.
        if self.cloud_cfg().is_set() {
            self.start_cloud_sync(0, Some(game));
        } else {
            self.launch_game(game);
        }
    }

    /// Open the Game Hub for the given game: push GameHub onto the nav stack
    /// and remember the game so the view can render it.
    pub(crate) fn launch_game_hub(&mut self, game: Game, cx: &mut Context<Self>) {
        self.fetch_ra_progress_if_needed(&game);
        self.current_game = Some(game);
        self.hub_focus = 0;
        self.nav.push(View::GameHub);
        cx.notify();
    }

    pub(crate) fn launch_game(&mut self, game: Game) {
        let Some(engine) = crate::application::EmulatorUseCase::default_profiles()
            .into_iter()
            .find(|e| e.id == game.emulator_id)
        else {
            self.notice = format!("No emulator profile for '{}'", game.emulator_id);
            return;
        };
        if !crate::application::EmulatorUseCase::is_available(&engine) {
            // Games can be added before any emulator exists: send the user to the installer.
            let cards = crate::ui::views::emulators::cards();
            self.emulators_state.focused = cards
                .iter()
                .position(|c| c.id == engine.id)
                .unwrap_or(0);
            self.emulators_state.status = format!(
                "{} is not installed yet. Press A on its card to set it up, then play {}.",
                engine.name, game.title
            );
            self.notice = format!("Install {} to play this game", engine.name);
            self.nav.push(View::Emulators);
            return;
        }
        match crate::application::EmulatorUseCase::launch(&engine, &game.rom_path) {
            Ok(handle) => {
                // Keep the launch veil up and wait briefly to confirm the emulator
                // stays alive before committing to play mode (DB, Discord, watcher).
                self.notice = format!("Launching {}…", game.title);
                self.launch_handle = Some(handle);
                self.launch_started = Some(crate::ui::components::busy::anim_ms());
                self.launch_verifying = Some(std::time::Instant::now());
                self.launching = Some(game);
            }
            Err(err) => {
                self.announce(&format!(
                    "Could not start {} ({}): {}",
                    engine.name, engine.exe_path, err
                ));
            }
        }
    }

    /// Commit to play mode once the spawned emulator has survived the startup check.
    pub(crate) fn confirm_play_started(&mut self) {
        self.launch_verifying = None;
        let Some(game) = self.launching.clone() else {
            return;
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if let Ok(conn) = self.db.lock() {
            let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
            let _ = crate::application::LibraryUseCase::new(&repo).record_launch(&game.id, now);
        }
        self.notice.clear();
        self.play_started_at = Some(std::time::Instant::now());
        if let Some(cur) = self.current_game.as_mut() {
            if cur.id == game.id {
                cur.last_played_at = Some(now);
            }
        }
        self.presence.play(&game.title, &game.platform, now);
        let cloud = self.cloud_cfg();
        if cloud.is_set() {
            // Upload saves the moment you save in the emulator, so a crash loses nothing.
            let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
            crate::application::CloudSyncUseCase::watch(
                cloud,
                self.data_dir.clone(),
                running.clone(),
                self.syncing.clone(),
                self.sync_result.clone(),
            );
            self.watch_flag = Some(running);
        }
    }

    /// Click an in-game menu row: focus it and run it (Resume, Sync now, Quit).
    pub(crate) fn game_menu_click(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.in_game_menu.is_none() || index >= components::game_menu::ROWS.len() {
            return;
        }
        self.in_game_menu = Some(index);
        self.handle_key("enter", cx);
        cx.notify();
    }

    /// Guide pressed during play: bring Nano forward and show the menu on Resume.
    pub(crate) fn open_game_menu(&mut self, cx: &mut Context<Self>) {
        self.in_game_menu = Some(0);
        self.game_menu_status.clear();
        self.show_guide = false;
        if let Some(handle) = self.app_window {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        cx.activate(true);
    }

    /// Close the menu and minimize Nano so the running emulator is visible again.
    pub(crate) fn resume_game(&mut self, cx: &mut Context<Self>) {
        self.in_game_menu = None;
        if let Some(handle) = self.app_window {
            let _ = handle.update(cx, |_, window, _| window.minimize_window());
        }
    }

    pub(crate) fn sync_from_game_menu(&mut self, cx: &mut Context<Self>) {
        if !self.cloud_cfg().is_set() {
            self.game_menu_status = "Cloud saves are not set up yet.".to_string();
            return;
        }
        self.game_menu_status = "Syncing saves...".to_string();
        self.start_cloud_sync(0, None);
        cx.notify();
    }

    pub(crate) fn quit_from_game_menu(&mut self, cx: &mut Context<Self>) {
        self.in_game_menu = None;
        self.stop_emulator_without_reopen();
        cx.notify();
    }

    pub(crate) fn stop_emulator_inner(&mut self, reopen_nano: bool) {
        let was_verifying = self.launch_verifying.take().is_some();
        if let Some(handle) = self.launch_handle.take() {
            // Saving a state and closing can take a few seconds, so do it off the UI thread.
            let closing = self.closing.clone();
            closing.store(true, std::sync::atomic::Ordering::SeqCst);
            thread::spawn(move || {
                handle.shutdown();
                closing.store(false, std::sync::atomic::Ordering::SeqCst);
            });
            self.pending_refocus = true;
        }
        self.finish_play_session();
        if reopen_nano {
            self.end_play();
        } else {
            self.launching = None;
            self.launch_started = None;
            self.pending_launch = None;
            if let Some(flag) = self.watch_flag.take() {
                flag.store(false, std::sync::atomic::Ordering::SeqCst);
            }
            self.presence.clear();
        }
        if !was_verifying {
            self.start_cloud_sync(3, None);
        }
    }

    pub(crate) fn stop_emulator_without_reopen(&mut self) {
        self.stop_emulator_inner(false);
    }

    /// Stop the running emulator and return to the shell (same as the exit chord).
    pub(crate) fn stop_emulator(&mut self) {
        self.stop_emulator_inner(true);
    }

    /// The game just stopped: add the session length to its play time, stamp the exit
    /// time as "last played", and refresh every list so Home, Library and Game Details
    /// show the new numbers immediately. A session shorter than one second adds nothing.
    pub(crate) fn finish_play_session(&mut self) {
        let started = self.play_started_at.take();
        let game = self.launching.take();
        let (Some(started), Some(game)) = (started, game) else {
            self.reload_games();
            return;
        };
        let secs = started.elapsed().as_secs();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if let Ok(conn) = self.db.lock() {
            let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
            let _ = crate::application::LibraryUseCase::new(&repo)
                .record_play_session(&game.id, secs as i64, now);
        }
        if let Some(cur) = self.current_game.as_mut() {
            if cur.id == game.id {
                cur.playtime_seconds = cur.playtime_seconds.saturating_add(secs);
                cur.last_played_at = Some(now);
            }
        }
        self.reload_games();
    }

    /// The game ended: stop watching its saves and clear the Discord status.
    pub(crate) fn end_play(&mut self) {
        if let Some(flag) = self.watch_flag.take() {
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        self.presence.clear();
    }
}
