//! Quick menu, settings, themes, sound, emulator actions, and status announcer for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn cfg(&self) -> NanoConfig {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    pub(crate) fn apply_theme(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(index) = THEMES.iter().position(|n| *n == name) else {
            return;
        };
        if self.theme_engine.set_active(index) {
            if let Some(theme) = self.theme_engine.active().cloned() {
                self.theme = theme;
            }
        }
        if let Ok(mut cfg) = self.config.lock() {
            cfg.theme = name.to_string();
        }
        self.settings_state.set_theme(name);
        self.refresh_quick_menu(None);
        self.sync_component_theme(cx);
    }

    /// Push the active Nano colors into GPUI Component's global theme so every
    /// stock component (scrollbars, tooltips, focus rings) follows the Nano theme.
    pub(crate) fn sync_component_theme(&self, cx: &mut Context<Self>) {
        let c = &self.theme.colors;
        let app: &mut App = &mut *cx;
        let t = gpui_kit::component::Theme::global_mut(app);
        t.background = hex(&c.bg_base).into();
        t.foreground = hex(&c.text_primary).into();
        t.border = hex(&c.line()).into();
        t.accent = hex(&c.accent_secondary).into();
        t.accent_foreground = hex(&c.on_fill(&c.accent_secondary)).into();
        t.primary = hex(&c.accent_primary).into();
        t.primary_foreground = hex(&c.on_fill(&c.accent_primary)).into();
        t.secondary = hex(&c.bg_surface).into();
        t.secondary_foreground = hex(&c.text_primary).into();
        t.muted = hex(&c.bg_surface).into();
        t.muted_foreground = hex(&c.text_muted).into();
        t.ring = hex(&c.focus_ring).into();
        t.popover = hex(&c.bg_elevated).into();
        t.popover_foreground = hex(&c.text_primary).into();
        cx.refresh_windows();
    }

    pub(crate) fn set_sounds(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Ok(mut cfg) = self.config.lock() {
            cfg.ui_sounds = on;
        }
        let audio = cx.global::<AudioPlayer>();
        audio.set_enabled(on);
        // Turning sounds on gives an immediate confirmation and proves the output device works.
        if on {
            audio.play_toggle(true);
        }
        let status = if on && !audio.is_available() {
            "UI sounds: On, but no audio output device was found".to_string()
        } else {
            format!("UI sounds: {}", if on { "On" } else { "Off" })
        };
        self.settings_state.ui_sounds = on;
        self.settings_state.status = status.clone();
        self.refresh_quick_menu(Some(status));
    }

    /// Rebuild the quick menu from the current config, keeping focus and messages.
    pub(crate) fn refresh_quick_menu(&mut self, status: Option<String>) {
        let cfg = self.cfg();
        let focused = self.quick_menu_state.focused;
        let cloud = self.quick_menu_state.cloud_status.clone();
        let old_status = self.quick_menu_state.status.clone();
        self.quick_menu_state = QuickMenuState::new(&cfg);
        self.quick_menu_state.focused = focused;
        self.quick_menu_state.cloud_status = cloud;
        self.quick_menu_state.status = status.unwrap_or(old_status);
        self.update_cloud_status();
    }

    /// Click on a quick menu item: focus it and run it.
    pub(crate) fn quick_menu_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.quick_menu_state.focused = index;
        self.handle_key("enter", cx);
    }

    /// Click a category in the left pane: focus it and show its options.
    pub(crate) fn settings_category_click(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.settings_state.categories.len() {
            self.settings_state.category_focused = index;
            self.settings_state.in_category = true;
            self.settings_state.option_focused = 0;
        }
        cx.notify();
    }

    /// Click an option row in the right pane: focus it and run it.
    pub(crate) fn settings_option_click(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.settings_state.in_category || index >= self.settings_state.options().len() {
            return;
        }
        self.settings_state.option_focused = index;
        self.handle_key("enter", cx);
        cx.notify();
    }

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
                    "Auto-scan: On. New games get covers and info automatically".into()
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
            SettingsAction::ToggleHomeNews => {
                self.settings_state.show_news = !self.settings_state.show_news;
                let on = self.settings_state.show_news;
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.show_news = on,
                );
                if on {
                    if self.news_items.is_empty() {
                        let region = shell_news::NewsRegion::from_config(&self.settings_state.news_region);
                        shell_news::spawn_fetch(
                            self.news_pending.clone(),
                            region,
                            self.data_dir.join("cache").join("news"),
                        );
                    }
                    self.settings_state.status = "Home news: On".into();
                } else {
                    self.news_items.clear();
                    if let Ok(mut slot) = self.news_pending.lock() {
                        *slot = None;
                    }
                    self.settings_state.status = "Home news: Off".into();
                }
                cx.notify();
            }
            SettingsAction::CycleNewsRegion => {
                let next = match shell_news::NewsRegion::from_config(&self.settings_state.news_region) {
                    shell_news::NewsRegion::Global => shell_news::NewsRegion::Indonesian,
                    shell_news::NewsRegion::Indonesian => shell_news::NewsRegion::Global,
                };
                let value = match next {
                    shell_news::NewsRegion::Global => "global",
                    shell_news::NewsRegion::Indonesian => "indonesian",
                };
                self.settings_state.news_region = value.to_string();
                let path = self.data_dir.join("nano.toml");
                let _ = crate::application::SettingsUseCase::update_and_save(
                    &self.config,
                    &path,
                    |cfg| cfg.news_region = value.to_string(),
                );
                self.news_items.clear();
                if let Ok(mut slot) = self.news_pending.lock() {
                    *slot = None;
                }
                if self.settings_state.show_news {
                    shell_news::spawn_fetch(
                        self.news_pending.clone(),
                        next,
                        self.data_dir.join("cache").join("news"),
                    );
                }
                self.settings_state.status = format!("News region: {}", next.label());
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
            SettingsAction::OpenGitHub => {
                shell_news::open_url("https://github.com/ilhaammulia/nano");
                self.settings_state.status = "Opening GitHub…".into();
                cx.notify();
            }
            SettingsAction::OpenDonate => {
                shell_news::open_url("https://tako.id/itoscience");
                self.settings_state.status = "Opening donation page…".into();
                cx.notify();
            }
            SettingsAction::OpenEmulators => { self.nav.push(View::Emulators); }
            SettingsAction::OpenDiscord => self.open_discord_setup(),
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

    /// Show a message on every screen's status line and as a toast.
    pub(crate) fn announce(&mut self, text: &str) {
        self.notice = text.to_string();
        self.rom_manager_state.status = text.to_string();
        self.quick_menu_state.status = text.to_string();
        let lower = text.to_lowercase();
        let kind = if lower.contains("could not") || lower.contains("failed") || lower.contains("error") {
            components::NotificationKind::Error
        } else if lower.contains("warn") || lower.contains("not installed") || lower.contains("conflict") || lower.contains("two devices") {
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
}
