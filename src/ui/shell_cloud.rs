//! Cloud save sync, login, and Saves manager handlers for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn cloud_cfg(&self) -> crate::sync::cloud::CloudCfg {
        let cfg = self.cfg();
        let device = if !cfg.device_name.trim().is_empty() {
            cfg.device_name.clone()
        } else {
            std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "this device".into())
        };
        crate::sync::cloud::CloudCfg { url: cfg.cloud.server_url, token: cfg.cloud.token, device }
    }

    /// Sync saves with the Nano server in the background. With `launch`, the game starts once
    /// the sync is done (even if the server could not be reached).
    pub(crate) fn start_cloud_sync(&mut self, delay_secs: u64, launch: Option<Game>) {
        let cfg = self.cloud_cfg();
        if !cfg.is_set() {
            if let Some(g) = launch {
                self.launch_game(g);
            }
            return;
        }
        if let Some(g) = &launch {
            self.notice = format!("Syncing saves before {}...", g.title);
        }
        self.pending_launch = launch;
        let slot = self.sync_result.clone();
        let conflicts_slot = self.sync_conflicts.clone();
        let flag = self.syncing.clone();
        let data_dir = self.data_dir.clone();
        thread::spawn(move || {
            if delay_secs > 0 {
                // Give the emulator a moment to finish writing its files.
                thread::sleep(std::time::Duration::from_secs(delay_secs));
            }
            // A mid-game upload may still be running: wait for it instead of skipping.
            while flag.swap(true, std::sync::atomic::Ordering::SeqCst) {
                thread::sleep(std::time::Duration::from_millis(300));
            }
            let text = match crate::application::CloudSyncUseCase::sync_all(&cfg, &data_dir, false) {
                Ok(report) => {
                    if !report.conflicts.is_empty() {
                        if let Ok(mut q) = conflicts_slot.lock() {
                            q.extend(report.conflicts.iter().cloned());
                        }
                    }
                    report.summary()
                }
                Err(e) => format!("Cloud sync failed: {e}"),
            };
            if let Ok(mut s) = slot.lock() {
                *s = Some(text);
            }
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    /// Resolve the frontmost save conflict using the user's choice.
    pub(crate) fn resolve_active_conflict(
        &mut self,
        choice: components::ConflictResolution,
        cx: &mut Context<Self>,
    ) {
        if self.active_conflicts.is_empty() {
            return;
        }
        let conflict = self.active_conflicts.remove(0);
        self.conflict_focus = 2;

        match choice {
            components::ConflictResolution::Cancel => {
                self.announce(&format!(
                    "Skipped conflict for {} (both copies kept unchanged)",
                    conflict.key
                ));
                if self.active_conflicts.is_empty() {
                    if let Some(game) = self.pending_launch.take() {
                        self.launch_game(game);
                    }
                }
            }
            components::ConflictResolution::UseLocal
            | components::ConflictResolution::UseCloud => {
                let use_local = choice == components::ConflictResolution::UseLocal;
                let cfg = self.cloud_cfg();
                let data_dir = self.data_dir.clone();
                let slot = self.sync_result.clone();
                let flag = self.syncing.clone();
                self.notice = format!("Resolving conflict for {}…", conflict.key);
                thread::spawn(move || {
                    while flag.swap(true, std::sync::atomic::Ordering::SeqCst) {
                        thread::sleep(std::time::Duration::from_millis(200));
                    }
                    let text = match crate::application::CloudSyncUseCase::resolve_conflict(
                        &cfg, &data_dir, &conflict, use_local,
                    ) {
                        Ok(msg) => msg,
                        Err(e) => format!("Conflict resolution failed: {e}"),
                    };
                    if let Ok(mut s) = slot.lock() {
                        *s = Some(text);
                    }
                    flag.store(false, std::sync::atomic::Ordering::SeqCst);
                });
            }
        }
        cx.notify();
    }

    /// Keep the Settings panel and the Quick Access cloud line in step with the stored
    /// Nano server sign-in (server address + username + saved token).
    pub(crate) fn update_cloud_status(&mut self) {
        let cfg = self.cfg();
        let server = cfg.cloud.server_url.trim().to_string();
        let user = cfg.cloud.username.trim().to_string();
        let signed_in = !server.is_empty() && !cfg.cloud.token.trim().is_empty();
        self.settings_state.cloud_server = server.clone();
        self.settings_state.cloud_username = user.clone();
        self.settings_state.cloud_signed_in = signed_in;
        self.quick_menu_state.cloud_status = if !signed_in {
            if server.is_empty() {
                "Not signed in".to_string()
            } else {
                format!("Not signed in · {server}")
            }
        } else if user.is_empty() {
            server
        } else {
            format!("{user} · {server}")
        };
    }

    /// Look through the save folders again. The account line updates at once; the cards
    /// follow when the scan, which runs off the UI thread, is done.
    pub(crate) fn refresh_saves(&mut self, cx: &mut Context<Self>) {
        let name = self.cfg().cloud.username;
        self.saves_state.account = self.cloud_cfg().is_set().then_some(name);
        self.saves_state.backups = self.data_dir.join("backups");
        self.saves_state.loading = self.saves_state.groups.is_empty();
        let games = self.all_games.clone();
        let scan = cx.background_executor().spawn(async move { SavesState::scan(&games) });
        self.saves_scan = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let result = scan.await;
            let _ = this.update(cx, |this, cx| {
                this.saves_state.apply_scan(result);
                cx.notify();
            });
        }));
    }

    /// Copy saves to the backups folder off the UI thread: memory cards and save states
    /// can be large, and the screen must keep answering meanwhile.
    fn start_backup(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) -> String {
        if self.saves_job {
            return "A backup is already running".into();
        }
        if paths.is_empty() {
            return "There are no saves to back up".into();
        }
        self.saves_job = true;
        let status = match paths.len() {
            1 => "Backing up 1 save file...".to_string(),
            n => format!("Backing up {n} save files..."),
        };
        let backups = self.data_dir.join("backups");
        let job = cx.background_executor().spawn(async move { back_up_all(&paths, &backups) });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let text = job.await;
            let _ = this.update(cx, |this, cx| {
                this.saves_job = false;
                if this.nav.current() == Some(&View::Saves) {
                    this.saves_state.status = text;
                } else {
                    this.saves_state.status.clear();
                    this.announce(&text);
                }
                this.refresh_saves(cx);
                cx.notify();
            });
        })
        .detach();
        status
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
                self.open_saves(cx);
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

    /// Open the Saves screen with a fresh scan.
    pub(crate) fn open_saves(&mut self, cx: &mut Context<Self>) {
        self.saves_state.status.clear();
        self.saves_state.menu = None;
        self.refresh_saves(cx);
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
        self.saves_state.status = match action {
            SaveAction::Open(dir) => {
                let _ = fs::create_dir_all(&dir);
                match crate::application::SavesUseCase::open_folder(&dir) {
                    Ok(()) => format!("Opened {}", dir.display()),
                    Err(e) => format!("Could not open the folder: {e}"),
                }
            }
            SaveAction::Backup(path) => self.start_backup(vec![path], cx),
            SaveAction::BackupAll(paths) => self.start_backup(paths, cx),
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
                self.refresh_saves(cx);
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
}

/// Copy each save into `backups` and describe the outcome in one line.
fn back_up_all(paths: &[PathBuf], backups: &std::path::Path) -> String {
    let total = paths.len();
    let mut done = 0usize;
    let mut dest = None;
    let mut first_error = None;
    for path in paths {
        match crate::application::SavesUseCase::backup(path, backups) {
            Ok(to) => {
                done += 1;
                dest = Some(to);
            }
            Err(e) => {
                first_error.get_or_insert(e.to_string());
            }
        }
    }
    let folder = dest.as_ref().and_then(|d| d.parent()).unwrap_or(backups).display().to_string();
    match (first_error, dest) {
        (None, Some(to)) if total == 1 => format!("Backed up to {}", to.display()),
        (None, _) => format!("Backed up {done} save file{} to {folder}", if done == 1 { "" } else { "s" }),
        (Some(e), _) if total == 1 => format!("Backup failed: {e}"),
        (Some(e), _) => format!("Backed up {done} of {total} save files. Some failed: {e}"),
    }
}
