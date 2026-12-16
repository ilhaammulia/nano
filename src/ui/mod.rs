pub mod theme;
pub mod views;
pub mod components;

use crate::core::config::NanoConfig;
use crate::core::database;
use crate::core::models::Game;
use crate::emulator::installer;
use crate::emulator::{registry, runner};
use crate::input::audio::AudioPlayer;
use crate::input::gamepad::{Button, Gamepad};
use crate::rom::bundler::NanopackBundle;
use crate::rom::rawg::RawgClient;
use crate::ui::components::buttons::{hex, pill_button, tab_button, primary_button};
use crate::ui::views::cloud_login::{cloud_login_view, CloudLoginState};
use crate::ui::views::emulators::{emulators_view, EmuAction, EmulatorsState};
use crate::ui::views::saves::{saves_view, SaveAction, SavesState};
use crate::ui::views::quick_menu::{QuickAction, QuickMenuState, quick_menu_view};
use crate::ui::views::rom_manager::{
    RomManagerState, export_nanopack, fix_match, import_nanopack, rom_manager_view,
};
use crate::ui::views::settings::{SettingsAction, SettingsState, settings_view};
use gpui_kit::{
    AnyElement, App, AsyncApp, Bounds, Context, Entity, FocusHandle, Focusable,
    ExternalPaths, KeyDownEvent, ScrollHandle, Subscription, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, size,
};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use theme::{NanoTheme, ThemeEngine};

/// Library ribbons switched with LB / RB.
const RIBBONS: [&str; 3] = ["All Games", "Recently Played", "Favorites"];
/// Built-in theme names, in the same order as `ThemeEngine`.
const THEMES: [&str; 6] = [
    "Nano Dark",
    "Dracula",
    "Catppuccin Mocha",
    "Nord",
    "Tokyo Night",
    "Gruvbox Dark",
];
const CLOUD_PROVIDERS: [&str; 8] = [
    "none", "webdav", "s3", "sftp", "smb", "gdrive", "onedrive", "dropbox",
];
const STICK_DEADZONE: f32 = 0.25;

#[derive(Clone, Copy, PartialEq, Eq)]
enum StickDir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Home,
    Settings,
    QuickMenu,
    RomManager,
    Emulators,
    Saves,
    CloudLogin,
    Discord,
}

/// Root view of the console shell.
pub struct NanoShell {
    theme_engine: ThemeEngine,
    theme: NanoTheme,
    config: Arc<Mutex<NanoConfig>>,
    db: Arc<Mutex<rusqlite::Connection>>,
    data_dir: PathBuf,
    focus: FocusHandle,
    games: Vec<Game>,
    focused: usize,
    ribbon: usize,
    pub(crate) view: View,
    settings_state: SettingsState,
    quick_menu_state: QuickMenuState,
    rom_manager_state: RomManagerState,
    emulators_state: EmulatorsState,
    saves_state: SavesState,
    cloud_login_state: CloudLoginState,
    /// Result of the sign-in request: (token, created, server, username) or an error text.
    login_result: Arc<Mutex<Option<Result<(String, bool, String, String), String>>>>,
    /// Scroll position of the game grid.
    grid_scroll: ScrollHandle,
    /// Result message of a finished import / export, waiting to be shown.
    job_result: Arc<Mutex<Option<String>>>,
    /// Message from a finished cloud sync, picked up by `poll_background`.
    sync_result: Arc<Mutex<Option<String>>>,
    syncing: Arc<std::sync::atomic::AtomicBool>,
    /// Set to false to stop the save-file watcher of the running game.
    watch_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    presence: crate::discord::Presence,
    discord_state: crate::ui::views::discord_setup::DiscordState,
    /// A game waiting for the pre-launch sync to finish.
    pending_launch: Option<Game>,
    /// Short-lived message bubble.
    toast: Option<(String, std::time::Instant)>,
    /// Right-click menu on a game card: (game index, window position).
    context_menu: Option<(usize, gpui_kit::Point<gpui_kit::Pixels>)>,
    /// Cards per row, measured from the window width each frame.
    grid_cols: usize,
    /// Last focused card the grid was scrolled to.
    scrolled_to: Option<usize>,
    /// Progress panel for long jobs (adding games, fetching covers).
    progress: Arc<Mutex<crate::rom::library::ProgressState>>,
    /// Files chosen in the native picker, waiting to be added.
    picked_paths: Arc<Mutex<Option<Vec<PathBuf>>>>,
    /// Result of the last batch add, waiting to be shown.
    add_report: Arc<Mutex<Option<crate::rom::library::AddReport>>>,
    /// One line of feedback on the home screen (launch errors, favorites).
    notice: String,
    launching: Option<Game>,
    launch_handle: Option<runner::LaunchHandle>,
    stick_dir: Option<StickDir>,
    #[allow(dead_code)]
    subscription: Subscription,
}

impl NanoShell {
    fn new(
        theme_engine: ThemeEngine,
        config: Arc<Mutex<NanoConfig>>,
        db: Arc<Mutex<rusqlite::Connection>>,
        data_dir: PathBuf,
        cx: &mut Context<Self>,
    ) -> Self {
        let config_ref = config.lock().map(|c| c.clone()).unwrap_or_default();
        let games = Self::load_games(&db, 0);
        let settings_state = SettingsState::new(&config_ref);
        let quick_menu_state = QuickMenuState::new(&config_ref);
        let rom_manager_state = RomManagerState::new(&db.lock().unwrap());
        let theme = theme_engine.active().cloned().expect("no built-in theme loaded");

        // Controller input is translated into the same key names the keyboard uses,
        // so every screen has exactly one input path.
        let subscription = cx.observe_global::<Gamepad>(|this, cx| {
            let (just_pressed, exit_requested, left_stick) = {
                let gp = cx.global::<Gamepad>();
                let s = gp.state();
                (s.just_pressed.clone(), s.exit_requested, s.left_stick)
            };

            let mut keys: Vec<&'static str> = Vec::new();
            for btn in &just_pressed {
                match btn {
                    Button::DPadUp => keys.push("up"),
                    Button::DPadDown => keys.push("down"),
                    Button::DPadLeft => keys.push("left"),
                    Button::DPadRight => keys.push("right"),
                    Button::South | Button::Start => keys.push("enter"),
                    Button::East => keys.push("escape"),
                    Button::North => keys.push("y"),
                    Button::Select | Button::Mode => keys.push("menu"),
                    Button::LeftTrigger => keys.push("lb"),
                    Button::RightTrigger => keys.push("rb"),
                    _ => {}
                }
            }
            let stick = if left_stick.1 < -STICK_DEADZONE {
                Some(StickDir::Up)
            } else if left_stick.1 > STICK_DEADZONE {
                Some(StickDir::Down)
            } else if left_stick.0 < -STICK_DEADZONE {
                Some(StickDir::Left)
            } else if left_stick.0 > STICK_DEADZONE {
                Some(StickDir::Right)
            } else {
                None
            };
            if stick.is_some() && stick != this.stick_dir {
                keys.push(match stick {
                    Some(StickDir::Up) => "up",
                    Some(StickDir::Down) => "down",
                    Some(StickDir::Left) => "left",
                    _ => "right",
                });
            }
            this.stick_dir = stick;

            // While an emulator runs it owns the controller: only the exit chord counts.
            if this.launching.is_none() {
                for key in keys {
                    {
                        let audio = cx.global::<AudioPlayer>();
                        match key {
                            "enter" => audio.play_select(),
                            "escape" | "menu" => audio.play_back(),
                            _ => audio.play_navigate(),
                        }
                    }
                    this.handle_key(key, cx);
                }
            }

            if exit_requested {
                if this.launch_handle.is_some() {
                    this.stop_emulator();
                } else {
                    cx.quit();
                }
            }

            this.poll_background(cx);

            // Reap an emulator that exited on its own.
            let exited = this
                .launch_handle
                .as_mut()
                .map(|h| h.try_wait().is_some())
                .unwrap_or(false);
            if exited {
                this.launch_handle = None;
                this.launching = None;
                this.reload_games();
                this.end_play();
                this.start_cloud_sync(2, None);
            }
            cx.notify();
        });

        let mut shell = Self {
            theme_engine,
            theme,
            config,
            db,
            data_dir,
            focus: cx.focus_handle(),
            games,
            focused: 0,
            ribbon: 0,
            view: View::Home,
            settings_state,
            quick_menu_state,
            rom_manager_state,
            emulators_state: EmulatorsState::default(),
            saves_state: SavesState::default(),
            cloud_login_state: CloudLoginState::default(),
            login_result: Arc::new(Mutex::new(None)),
            grid_scroll: ScrollHandle::new(),
            job_result: Arc::new(Mutex::new(None)),
            sync_result: Arc::new(Mutex::new(None)),
            syncing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            pending_launch: None,
            watch_flag: None,
            presence: crate::discord::Presence::new(),
            discord_state: Default::default(),
            toast: None,
            context_menu: None,
            grid_cols: 6,
            scrolled_to: None,
            progress: Arc::new(Mutex::new(Default::default())),
            picked_paths: Arc::new(Mutex::new(None)),
            add_report: Arc::new(Mutex::new(None)),
            notice: String::new(),
            launching: None,
            launch_handle: None,
            stick_dir: None,
            subscription,
        };
        let initial = if THEMES.contains(&config_ref.theme.as_str()) {
            config_ref.theme.clone()
        } else {
            THEMES[0].to_string()
        };
        shell.apply_theme(&initial, cx);
        shell.settings_state.status.clear();
        let discord_id = shell.cfg().discord.client_id;
        shell.presence.set_client_id(&discord_id);
        shell
    }

    // ----- library -------------------------------------------------------

    fn load_games(db: &Arc<Mutex<rusqlite::Connection>>, ribbon: usize) -> Vec<Game> {
        let mut games = db
            .lock()
            .ok()
            .and_then(|conn| database::load_games(&conn, None).ok())
            .unwrap_or_default();
        match ribbon {
            1 => {
                games.retain(|g| g.last_played_at.is_some());
                games.sort_by(|a, b| b.last_played_at.cmp(&a.last_played_at));
            }
            2 => games.retain(|g| g.is_favorite),
            _ => {}
        }
        games
    }

    fn reload_games(&mut self) {
        self.games = Self::load_games(&self.db, self.ribbon);
        if self.focused >= self.games.len() {
            self.focused = self.games.len().saturating_sub(1);
        }
    }

    /// Refresh every list that shows the library after the database changed.
    fn after_library_change(&mut self) {
        self.reload_games();
        if let Ok(conn) = self.db.lock() {
            self.rom_manager_state.refresh_games(&conn);
        }
    }

    fn set_ribbon(&mut self, index: usize) {
        self.ribbon = index % RIBBONS.len();
        self.focused = 0;
        self.notice.clear();
        self.games = Self::load_games(&self.db, self.ribbon);
    }

    /// Left / right: previous or next card (wraps around the whole list).
    fn move_game(&mut self, delta: isize) {
        let n = self.games.len();
        if n > 0 {
            self.focused = (self.focused as isize + delta).rem_euclid(n as isize) as usize;
        }
    }

    /// Up / down: one row in the grid. Stays put at the first and last row.
    fn move_row(&mut self, rows: isize) {
        let n = self.games.len();
        let cols = self.grid_cols.max(1) as isize;
        if n == 0 {
            return;
        }
        let target = self.focused as isize + rows * cols;
        if (0..n as isize).contains(&target) {
            self.focused = target as usize;
        } else if rows > 0 {
            // Last row may be shorter: jump to the final card.
            let last_row_start = ((n as isize - 1) / cols) * cols;
            if (self.focused as isize) < last_row_start {
                self.focused = n - 1;
            }
        }
    }

    fn toggle_favorite(&mut self) {
        let Some(game) = self.games.get(self.focused).cloned() else {
            return;
        };
        let now_fav = !game.is_favorite;
        let result = match self.db.lock() {
            Ok(conn) => conn
                .execute(
                    "UPDATE games SET is_favorite = ?1 WHERE id = ?2",
                    rusqlite::params![now_fav as i64, game.id],
                )
                .map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        match result {
            Ok(_) => {
                self.notice = format!(
                    "{} {}",
                    game.title,
                    if now_fav { "added to Favorites" } else { "removed from Favorites" }
                );
                self.reload_games();
                if let Some(pos) = self.games.iter().position(|g| g.id == game.id) {
                    self.focused = pos;
                }
            }
            Err(e) => self.notice = format!("Could not update favorite: {e}"),
        }
    }

    fn launch_focused(&mut self) {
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

    fn cloud_cfg(&self) -> crate::sync::cloud::CloudCfg {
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
    fn start_cloud_sync(&mut self, delay_secs: u64, launch: Option<Game>) {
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
            let text = match crate::sync::cloud::sync_all(&cfg, &data_dir, false) {
                Ok(report) => report.summary(),
                Err(e) => format!("Cloud sync failed: {e}"),
            };
            if let Ok(mut s) = slot.lock() {
                *s = Some(text);
            }
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    fn launch_game(&mut self, game: Game) {
        let Some(engine) = registry::default_profiles()
            .into_iter()
            .find(|e| e.id == game.emulator_id)
        else {
            self.notice = format!("No emulator profile for '{}'", game.emulator_id);
            return;
        };
        if !registry::is_available(&engine) {
            // Games can be added before any emulator exists: send the user to the installer.
            let rows = crate::ui::views::emulators::rows();
            self.emulators_state.focused = rows
                .iter()
                .position(|r| r.action == EmuAction::Install(engine.id.clone()))
                .unwrap_or(0);
            self.emulators_state.status = format!(
                "{} is not installed yet. Press A on Install to set it up, then play {}.",
                engine.name, game.title
            );
            self.notice = format!("Install {} to play this game", engine.name);
            self.view = View::Emulators;
            return;
        }
        match runner::launch(&engine, &game.rom_path) {
            Ok(handle) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                if let Ok(conn) = self.db.lock() {
                    let _ = conn.execute(
                        "UPDATE games SET last_played_at = ?1 WHERE id = ?2",
                        rusqlite::params![now, game.id],
                    );
                }
                self.notice.clear();
                self.presence.play(&game.title, &game.platform, now);
                let cloud = self.cloud_cfg();
                if cloud.is_set() {
                    // Upload saves the moment you save in the emulator, so a crash loses nothing.
                    let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
                    crate::sync::cloud::watch(
                        cloud,
                        self.data_dir.clone(),
                        running.clone(),
                        self.syncing.clone(),
                        self.sync_result.clone(),
                    );
                    self.watch_flag = Some(running);
                }
                self.launch_handle = Some(handle);
                self.launching = Some(game);
            }
            Err(err) => {
                self.notice = format!(
                    "Could not start {} ({}): {}",
                    engine.name, engine.exe_path, err
                );
            }
        }
    }

    // ----- settings helpers ---------------------------------------------

    fn cfg(&self) -> NanoConfig {
        self.config.lock().map(|c| c.clone()).unwrap_or_default()
    }

    fn apply_theme(&mut self, name: &str, cx: &mut Context<Self>) {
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
    fn sync_component_theme(&self, cx: &mut Context<Self>) {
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

    fn set_sounds(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Ok(mut cfg) = self.config.lock() {
            cfg.ui_sounds = on;
        }
        cx.global::<AudioPlayer>().set_enabled(on);
        self.settings_state.ui_sounds = on;
        self.settings_state.rows[3].value = if on { "On" } else { "Off" }.into();
        self.settings_state.status = format!("UI sounds: {}", if on { "On" } else { "Off" });
        self.refresh_quick_menu(Some(format!("UI sounds: {}", if on { "On" } else { "Off" })));
    }

    fn cycle_cloud_provider(&mut self) {
        let current = self.cfg().cloud.provider;
        let next = CLOUD_PROVIDERS
            .iter()
            .position(|p| *p == current)
            .map(|i| (i + 1) % CLOUD_PROVIDERS.len())
            .unwrap_or(0);
        let next = CLOUD_PROVIDERS[next];
        if let Ok(mut cfg) = self.config.lock() {
            cfg.cloud.provider = next.to_string();
        }
        self.settings_state.cloud_config.provider = next.to_string();
        self.settings_state.rows[1].value = next.to_string();
        self.settings_state.status = format!("Cloud provider: {next} (press Save config to keep it)");
        self.update_cloud_status();
    }

    fn update_cloud_status(&mut self) {
        let provider = self.cfg().cloud.provider;
        let provider = provider.trim();
        self.quick_menu_state.cloud_status =
            if provider.is_empty() || provider.eq_ignore_ascii_case("none") {
                "Not configured".to_string()
            } else {
                format!("Provider {provider}")
            };
    }

    /// Rebuild the quick menu from the current config, keeping focus and messages.
    fn refresh_quick_menu(&mut self, status: Option<String>) {
        let cfg = self.cfg();
        let focused = self.quick_menu_state.focused;
        let cloud = self.quick_menu_state.cloud_status.clone();
        let old_status = self.quick_menu_state.status.clone();
        self.quick_menu_state = QuickMenuState::new(&cfg);
        self.quick_menu_state.focused = focused;
        self.quick_menu_state.cloud_status = cloud;
        self.quick_menu_state.status = status.unwrap_or(old_status);
    }

    // ----- actions -------------------------------------------------------

    fn run_quick_action(&mut self, action: QuickAction, cx: &mut Context<Self>) {
        match action {
            QuickAction::Close => self.view = View::Home,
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
                self.update_cloud_status();
                self.quick_menu_state.status = "Cloud status refreshed".into();
            }
            QuickAction::ScanLibrary => self.scan_library(cx),
            QuickAction::RomManager => self.view = View::RomManager,
        }
    }

    fn run_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
        match action {
            SettingsAction::Back => self.view = View::Home,
            SettingsAction::SaveConfig => {
                let path = self.data_dir.join("nano.toml");
                let result = match self.config.lock() {
                    Ok(cfg) => cfg.save(&path).map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                };
                self.settings_state.status = match result {
                    Ok(()) => format!("Saved to {}", path.display()),
                    Err(e) => format!("Save failed: {e}"),
                };
            }
            SettingsAction::ToggleTheme => {
                let current = self.cfg().theme;
                let next = THEMES
                    .iter()
                    .position(|n| *n == current)
                    .map(|i| (i + 1) % THEMES.len())
                    .unwrap_or(0);
                self.apply_theme(THEMES[next], cx);
            }
            SettingsAction::CloudProvider => self.cycle_cloud_provider(),
            SettingsAction::EmulatorPath => self.view = View::Emulators,
            SettingsAction::Discord => self.open_discord_setup(),
            SettingsAction::ToggleSounds => {
                let on = !self.settings_state.ui_sounds;
                self.set_sounds(on, cx);
            }
        }
    }

    fn run_rom_action(&mut self, cx: &mut Context<Self>) {
        let n_games = self.rom_manager_state.games.len();
        let focused = self.rom_manager_state.focused;
        if focused < n_games {
            self.rom_manager_state.selected = focused;
            let title = self.rom_manager_state.games[focused].title.clone();
            self.rom_manager_state.status = format!("Selected {title}");
            return;
        }
        match focused - n_games {
            0 => self.pick_games(false),
            1 => self.pick_games(true),
            2 => self.import_nanopacks(),
            3 => self.export_selected(),
            4 => self.fix_match_all(cx),
            _ => self.view = View::Home,
        }
    }

    // ----- adding games --------------------------------------------------

    /// Open the native file picker (many files at once) or folder picker. The dialog runs
    /// on its own thread; the result is picked up by the frame loop.
    fn pick_games(&mut self, folder: bool) {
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
    pub(crate) fn add_paths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            self.notice.clear();
            self.rom_manager_state.status.clear();
            return;
        }
        self.notice = "Adding games...".into();
        self.rom_manager_state.status = self.notice.clone();
        let db = self.db.clone();
        let slot = self.add_report.clone();
        let progress = self.progress.clone();
        set_progress(&progress, "Looking for games...", 0, 0, "Scanning folders");
        thread::spawn(move || {
            let report = match db.lock() {
                Ok(conn) => {
                    let p = progress.clone();
                    crate::rom::library::add_games_with(&paths, &conn, move |done, total, name| {
                        set_progress(&p, "Adding games", done, total, name);
                    })
                }
                Err(_) => crate::rom::library::AddReport {
                    failed: vec!["database is busy".into()],
                    ..Default::default()
                },
            };
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(report);
            }
        });
    }

    /// Called every frame: collect finished pickers and finished batch adds.
    fn poll_background(&mut self, cx: &mut Context<Self>) {
        let picked = self.picked_paths.lock().ok().and_then(|mut s| s.take());
        if let Some(paths) = picked {
            self.add_paths(paths);
        }
        let finished = self.job_result.lock().ok().and_then(|mut s| s.take());
        if let Some(text) = finished {
            self.announce(&text);
            self.after_library_change();
        }
        let login = self.login_result.lock().ok().and_then(|mut s| s.take());
        if let Some(result) = login {
            self.finish_cloud_login(result, cx);
        }
        let synced = self.sync_result.lock().ok().and_then(|mut s| s.take());
        if let Some(text) = synced {
            // Stay quiet when nothing changed, unless the user asked for the sync.
            if !text.starts_with("Saves are up to date") || self.view == View::Saves {
                self.announce(&text);
            }
            if self.view == View::Saves {
                self.saves_state.status = text;
                self.refresh_saves();
            }
            if let Some(game) = self.pending_launch.take() {
                self.launch_game(game);
            }
        }
        let report = self.add_report.lock().ok().and_then(|mut s| s.take());
        if let Some(report) = report {
            if let Ok(mut p) = self.progress.lock() {
                p.active = false;
            }
            let text = report.summary();
            self.announce(&text);
            self.after_library_change();
            if !report.added_ids.is_empty() {
                self.fetch_metadata(report.added_ids.clone(), cx);
            }
        }
    }

    // ----- emulators -----------------------------------------------------

    fn run_emulator_action(&mut self) {
        let rows = crate::ui::views::emulators::rows();
        let Some(row) = rows.get(self.emulators_state.focused) else { return };
        self.emulators_state.status = match &row.action {
            EmuAction::Install(id) => match installer::install(id) {
                Ok(()) => "Installing... this can take a minute".into(),
                Err(e) => e,
            },
            EmuAction::Remove(id) => match installer::remove(id) {
                Ok(()) => "Removed".into(),
                Err(e) => e,
            },
            EmuAction::Busy => "Still working, please wait".into(),
            EmuAction::Unsupported => "This emulator has no build for your computer".into(),
            EmuAction::Back => {
                self.view = View::Home;
                String::new()
            }
        };
        let n = crate::ui::views::emulators::rows().len();
        if self.emulators_state.focused >= n {
            self.emulators_state.focused = n.saturating_sub(1);
        }
    }

    fn refresh_saves(&mut self) {
        let backups = self.data_dir.join("backups");
        let cloud = self.cloud_cfg();
        let name = self.cfg().cloud.username;
        let account = if cloud.is_set() { Some(name.as_str()) } else { None };
        self.saves_state.refresh(&backups, account);
    }

    /// Open the sign-in screen, prefilled with the current server and username.
    fn open_cloud_login(&mut self) {
        let cfg = self.cfg();
        let st = &mut self.cloud_login_state;
        st.server = cfg.cloud.server_url;
        st.username = cfg.cloud.username;
        st.password.clear();
        st.focused = if st.server.is_empty() { 0 } else if st.username.is_empty() { 1 } else { 2 };
        st.status.clear();
        st.busy = false;
        self.view = View::CloudLogin;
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
            let result = crate::sync::cloud::login(&server, &user, &pass)
                .map(|(token, created)| (token, created, server.trim().to_string(), user.trim().to_string()));
            if let Ok(mut s) = slot.lock() {
                *s = Some(result);
            }
        });
        cx.notify();
    }

    /// Typing in the sign-in form.
    fn login_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let m = &ev.keystroke.modifiers;
        match key {
            "escape" => {
                self.open_saves();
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
                _ => self.open_saves(),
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
    fn finish_cloud_login(&mut self, result: Result<(String, bool, String, String), String>, cx: &mut Context<Self>) {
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
    fn end_play(&mut self) {
        if let Some(flag) = self.watch_flag.take() {
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        self.presence.clear();
    }

    /// Open the Discord setup screen, prefilled with the current Application ID.
    fn open_discord_setup(&mut self) {
        let id = self.cfg().discord.client_id;
        self.discord_state = crate::ui::views::discord_setup::DiscordState { id, focused: 0, status: String::new() };
        self.view = View::Discord;
    }

    fn save_discord(&mut self, cx: &mut Context<Self>) {
        let id = self.discord_state.id.trim().to_string();
        if !id.is_empty() && !(id.chars().all(|c| c.is_ascii_digit()) && id.len() >= 15) {
            self.discord_state.status = "The Application ID is a long number (about 18 digits)".into();
            return;
        }
        if let Ok(mut cfg) = self.config.lock() {
            cfg.discord.client_id = id.clone();
        }
        let path = self.data_dir.join("nano.toml");
        if let Ok(cfg) = self.config.lock() {
            let _ = cfg.save(&path);
        }
        self.presence.set_client_id(&id);
        self.settings_state.rows[4].value = if id.is_empty() { "Off" } else { "On" }.into();
        self.settings_state.status =
            if id.is_empty() { "Discord status turned off".into() } else { "Discord status is on. It shows when you play a game".into() };
        self.view = View::Settings;
        cx.notify();
    }

    pub(crate) fn discord_state_focus(&mut self, i: usize) {
        self.discord_state.focused = i;
    }

    pub(crate) fn discord_save_click(&mut self, cx: &mut Context<Self>) {
        self.save_discord(cx);
    }

    pub(crate) fn discord_back(&mut self) {
        self.view = View::Settings;
    }

    fn discord_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let m = &ev.keystroke.modifiers;
        let st = &mut self.discord_state;
        match key {
            "escape" => self.view = View::Settings,
            "tab" | "down" => st.focused = (st.focused + 1) % 3,
            "up" => st.focused = (st.focused + 2) % 3,
            "enter" => match st.focused {
                2 => self.view = View::Settings,
                _ => self.save_discord(cx),
            },
            "backspace" if st.focused == 0 => {
                st.id.pop();
            }
            "v" if (m.control || m.platform) && st.focused == 0 => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    st.id.push_str(&text.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>());
                }
            }
            _ => {
                if st.focused == 0 && !(m.control || m.platform || m.alt) {
                    if let Some(t) = ev.keystroke.key_char.clone() {
                        st.id.push_str(&t.chars().filter(|c| !c.is_whitespace() && !c.is_control()).collect::<String>());
                    }
                }
            }
        }
        cx.notify();
    }

    /// Open the Saves screen with a fresh scan.
    pub(crate) fn open_saves(&mut self) {
        self.saves_state.status.clear();
        self.refresh_saves();
        self.view = View::Saves;
    }

    fn run_save_action(&mut self) {
        let backups = self.data_dir.join("backups");
        let Some(row) = self.saves_state.rows.get(self.saves_state.focused).cloned() else { return };
        self.saves_state.status = match row.action {
            SaveAction::Open(dir) => {
                let _ = fs::create_dir_all(&dir);
                match crate::ui::views::saves::open_folder(&dir) {
                    Ok(()) => format!("Opened {}", dir.display()),
                    Err(e) => format!("Could not open the folder: {e}"),
                }
            }
            SaveAction::Backup(path) => match crate::ui::views::saves::backup(&path, &backups) {
                Ok(dest) => {
                    self.refresh_saves();
                    format!("Backed up to {}", dest.display())
                }
                Err(e) => format!("Backup failed: {e}"),
            },
            SaveAction::Account => {
                self.open_cloud_login();
                String::new()
            }
            SaveAction::SignOut => {
                if let Ok(mut cfg) = self.config.lock() {
                    cfg.cloud.token.clear();
                }
                let path = self.data_dir.join("nano.toml");
                if let Ok(cfg) = self.config.lock() {
                    let _ = cfg.save(&path);
                }
                self.refresh_saves();
                "Signed out. Saves on this device are untouched".to_string()
            }
            SaveAction::Sync => {
                if self.syncing.load(std::sync::atomic::Ordering::SeqCst) {
                    "A sync is already running".into()
                } else {
                    self.start_cloud_sync(0, None);
                    "Syncing with your Nano server...".into()
                }
            }
            SaveAction::Back => {
                self.view = View::Home;
                String::new()
            }
        };
    }

    pub(crate) fn save_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.saves_state.focused = index;
        self.handle_key("enter", cx);
    }

    pub(crate) fn emulator_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.emulators_state.focused = index;
        self.handle_key("enter", cx);
    }

    /// Import every `.nanopack` found in `data/import`.
    /// Import: pick one or many .nanopack files, then unpack them in the background.
    fn import_nanopacks(&mut self) {
        let dir = self.data_dir.join("import");
        let _ = fs::create_dir_all(&dir);
        let db = self.db.clone();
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
            } else {
                let total = picked.len();
                let mut imported = 0;
                let mut failures: Vec<String> = Vec::new();
                for (n, file) in picked.iter().enumerate() {
                    let name = file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                    set_progress(&progress, "Importing", n, total, &name);
                    let result = match db.lock() {
                        Ok(conn) => {
                            let _ = database::ensure_emulators(&conn);
                            import_nanopack(file, &conn)
                        }
                        Err(e) => Err(e.to_string()),
                    };
                    match result {
                        Ok(_) => imported += 1,
                        Err(e) => failures.push(e),
                    }
                }
                if failures.is_empty() {
                    format!("Imported {imported} game(s)")
                } else {
                    format!("Imported {imported}, failed {}: {}", failures.len(), failures[0])
                }
            };
            if let Ok(mut p) = progress.lock() {
                p.active = false;
            }
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(message);
            }
        });
    }

    /// Export: choose where to save, then pack the selected game in the background.
    fn export_selected(&mut self) {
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
        let db = self.db.clone();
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
                    set_progress(&progress, "Exporting (big games take a while)", 0, 0, &game.title);
                    let result = match db.lock() {
                        Ok(conn) => export_nanopack(&game, &conn, &out),
                        Err(e) => Err(e.to_string()),
                    };
                    match result {
                        Ok(()) => format!("Exported to {}", out.display()),
                        Err(e) => format!("Export failed: {e}"),
                    }
                }
            };
            if let Ok(mut p) = progress.lock() {
                p.active = false;
            }
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(message);
            }
        });
    }

    /// Show a message on every screen's status line and as a toast.
    fn announce(&mut self, text: &str) {
        self.notice = text.to_string();
        self.rom_manager_state.status = text.to_string();
        self.quick_menu_state.status = text.to_string();
        self.toast = Some((text.to_string(), std::time::Instant::now()));
    }

    /// Fix Match button: re-read every game's disc serial, then refresh all info and covers.
    fn fix_match_all(&mut self, cx: &mut Context<Self>) {
        let games = self
            .db
            .lock()
            .ok()
            .and_then(|c| database::load_games(&c, None).ok())
            .unwrap_or_default();
        if games.is_empty() {
            self.announce("No games to update yet");
            return;
        }
        let total = games.len();
        self.announce(&format!("Updating {total} game(s)..."));
        let db = self.db.clone();
        let progress = self.progress.clone();
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                // Reading discs is slow: do it off the UI thread.
                let ids = app
                    .background_executor()
                    .spawn(async move {
                        let mut ids = Vec::with_capacity(total);
                        for (n, mut game) in games.into_iter().enumerate() {
                            set_progress(&progress, "Re-reading discs", n, total, &game.title);
                            let original = game.id.clone();
                            let id = match db.lock() {
                                Ok(conn) => fix_match(&mut game, &conn).unwrap_or(original),
                                Err(_) => original,
                            };
                            ids.push(id);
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
    fn fix_match_game(&mut self, game: crate::core::models::Game, cx: &mut Context<Self>) {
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
                            Ok(conn) => fix_match(&mut game, &conn),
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
                    this.rom_manager_state.status = format!("{serial_note}. Looking up \"{title}\" on RAWG...");
                    this.after_library_change();
                    cx.notify();
                });
                let message = if igdb.api_key.trim().is_empty() {
                    format!("{serial_note}. No RAWG key: add api_key under [rawg] in data/nano.toml (free at rawg.io/apidocs)")
                } else {
                    let mut igdb = igdb;
                    match NanopackBundle::enrich_with_rawg(&id, db, &mut igdb).await {
                        Ok(Some(m)) => match m.cover_note {
                            None => format!("{serial_note}. Matched \"{}\" on RAWG, info and cover updated", m.title),
                            Some(n) => format!("{serial_note}. Matched \"{}\" on RAWG, info updated but {n}", m.title),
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
    fn scan_library(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .db
            .lock()
            .ok()
            .and_then(|c| database::load_games(&c, None).ok())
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
    fn fetch_metadata(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        let igdb = cx.global::<RawgClient>().clone();
        if igdb.api_key.trim().is_empty() {
            let msg = "Covers and info need a RAWG key: add api_key under [rawg] in data/nano.toml (free at rawg.io/apidocs)";
            self.notice.push_str(&format!("  ·  {msg}"));
            self.quick_menu_state.status = msg.into();
            self.rom_manager_state.status = msg.into();
            return;
        }
        let msg = format!("Fetching covers and info for {} game(s)...", ids.len());
        self.notice = msg.clone();
        self.quick_menu_state.status = msg.clone();
        self.rom_manager_state.status = msg;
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
                        let out = NanopackBundle::enrich_with_rawg(&id, db, &mut igdb).await;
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

    // ----- input ---------------------------------------------------------

    fn handle_key(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.view {
            View::Home => match key {
                "right" => self.move_game(1),
                "left" => self.move_game(-1),
                "down" => self.move_row(1),
                "up" => self.move_row(-1),
                "rb" | "pagedown" => self.set_ribbon(self.ribbon + 1),
                "lb" | "pageup" => self.set_ribbon(self.ribbon + RIBBONS.len() - 1),
                "enter" => self.launch_focused(),
                "y" | "f" => self.toggle_favorite(),
                "menu" | "tab" => self.view = View::QuickMenu,
                _ => return,
            },
            View::QuickMenu => match key {
                "up" | "left" => self.quick_menu_state.move_focus(-1),
                "down" | "right" => self.quick_menu_state.move_focus(1),
                "enter" => {
                    if let Some(action) = self.quick_menu_state.activate() {
                        self.run_quick_action(action, cx);
                    }
                }
                "escape" | "menu" | "tab" => self.view = View::Home,
                _ => return,
            },
            View::Settings => match key {
                "up" | "left" => self.settings_state.move_focus(-1),
                "down" | "right" => self.settings_state.move_focus(1),
                "enter" => {
                    if let Some(action) = self.settings_state.activate() {
                        self.run_settings_action(action, cx);
                    }
                }
                "escape" | "menu" => self.view = View::Home,
                _ => return,
            },
            View::Emulators => match key {
                "up" | "left" => self.emulators_state.move_focus(-1),
                "down" | "right" => self.emulators_state.move_focus(1),
                "enter" => self.run_emulator_action(),
                "escape" | "menu" => self.view = View::Home,
                _ => return,
            },
            View::CloudLogin | View::Discord => return,
            View::Saves => match key {
                "up" | "left" => self.saves_state.move_focus(-1),
                "down" | "right" => self.saves_state.move_focus(1),
                "enter" => self.run_save_action(),
                "escape" | "menu" => self.view = View::Home,
                _ => return,
            },
            View::RomManager => match key {
                "up" | "left" => self.rom_manager_state.move_focus(-1),
                "down" | "right" => self.rom_manager_state.move_focus(1),
                "enter" => self.run_rom_action(cx),
                "escape" | "menu" => self.view = View::Home,
                _ => return,
            },
        }
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if self.launching.is_some() {
            if key == "escape" {
                self.stop_emulator();
                cx.notify();
            }
            return;
        }
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
            if key == "escape" {
                return;
            }
        }
        if self.view == View::CloudLogin {
            self.login_key(ev, cx);
            return;
        }
        if self.view == View::Discord {
            self.discord_key(ev, cx);
            return;
        }
        self.handle_key(key, cx);
    }

    /// Right click on a game card: focus it and open its menu.
    pub(crate) fn open_card_menu(
        &mut self,
        index: usize,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.focused = index;
        self.context_menu = Some((index, position));
        cx.notify();
    }

    /// Back to the home screen (Back buttons, closing overlays).
    pub(crate) fn go_home(&mut self, cx: &mut Context<Self>) {
        self.view = View::Home;
        cx.notify();
    }

    /// Click on a cover tile: focus it, or launch if it already has focus.
    pub(crate) fn tile_clicked(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.focused == index {
            self.launch_focused();
        } else {
            self.focused = index;
        }
        cx.notify();
    }

    /// Click on a quick menu item: focus it and run it.
    pub(crate) fn quick_menu_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.quick_menu_state.focused = index;
        self.handle_key("enter", cx);
    }

    /// Click on a settings row: focus it and run it.
    pub(crate) fn settings_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.settings_state.focused = index;
        self.handle_key("enter", cx);
    }

    /// Click on a ROM manager row or action: focus it and run it.
    pub(crate) fn rom_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.rom_manager_state.focused = index;
        self.handle_key("enter", cx);
    }

    /// Stop the running emulator and return to the shell (same as the exit chord).
    pub(crate) fn stop_emulator(&mut self) {
        if let Some(mut handle) = self.launch_handle.take() {
            handle.terminate();
            thread::spawn(move || {
                let _ = handle.wait();
            });
        }
        self.launching = None;
        self.reload_games();
        self.end_play();
        self.start_cloud_sync(3, None);
    }
}

impl Focusable for NanoShell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for NanoShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.focus(&self.focus, cx);
        let c = self.theme.colors.clone();
        // Cards are 180 wide with 16 gaps and 32 padding on each side.
        let width: f32 = window.viewport_size().width.into();
        self.grid_cols = (((width - 64. + 16.) / (180. + 16.)).floor() as usize).max(1);
        if self.view == View::Home && self.scrolled_to != Some(self.focused) {
            self.grid_scroll.scroll_to_item(self.focused);
            self.scrolled_to = Some(self.focused);
        }

        let body: AnyElement = match self.view {
            View::Home | View::QuickMenu => self.render_home(cx, &c),
            View::Settings => settings_view(&self.settings_state, &c, cx).into_any_element(),
            View::RomManager => rom_manager_view(&self.rom_manager_state, &c, cx).into_any_element(),
            View::Emulators => emulators_view(&self.emulators_state, &c, cx).into_any_element(),
            View::Saves => saves_view(&self.saves_state, &c, cx).into_any_element(),
            View::CloudLogin => cloud_login_view(&self.cloud_login_state, &c, cx).into_any_element(),
            View::Discord => crate::ui::views::discord_setup::discord_view(&self.discord_state, &c, cx).into_any_element(),
        };

        let working = self.syncing.load(std::sync::atomic::Ordering::Relaxed)
            || self.cloud_login_state.busy
            || self.pending_launch.is_some()
            || self.progress.lock().map(|p| p.active).unwrap_or(false)
            || ["pcsx2", "ppsspp"].iter().any(|id| installer::state(id).is_busy());
        let width: f32 = window.viewport_size().width.into();
        let mut root = div()
            .id("nano-shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .relative()
            .bg(hex(&c.bg_base))
            .text_color(hex(&c.text_primary))
            .flex()
            .flex_col()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_paths(paths.paths().to_vec());
                cx.notify();
            }))
            .child(components::title_strip(&c))
            .child(div().h(px(3.)).w_full().child(if working {
                components::busy::global_busy_bar(width, &c).into_any_element()
            } else {
                div().into_any_element()
            }))
            .child(div().flex_1().w_full().overflow_hidden().child(body));

        if self.view == View::QuickMenu {
            root = root.child(quick_menu_view(&self.quick_menu_state, &c, cx));
        }
        if let Some((index, pos)) = self.context_menu {
            if self.games.get(index).is_some() && self.view == View::Home {
                root = root.child(self.card_menu(index, pos, &c, cx));
            } else {
                self.context_menu = None;
            }
        }
        if self.toast.as_ref().map_or(false, |(_, at)| at.elapsed().as_secs() >= 6) {
            self.toast = None;
        }
        if let Some((text, _)) = self.toast.clone() {
            root = root.child(components::toast_panel(&text, &c));
        }
        let job = self.progress.lock().ok().map(|p| p.clone()).filter(|p| p.active);
        if let Some(job) = job {
            root = root.child(components::progress_panel(&job, &c));
        }
        if let Some(title) = self.launching.as_ref().map(|g| g.title.clone()) {
            root = root.child(components::launch_veil(&title, &c, cx));
        }
        root
    }
}

impl NanoShell {
    /// Right-click menu for one game card, with a click-away backdrop.
    fn card_menu(
        &mut self,
        index: usize,
        pos: gpui_kit::Point<gpui_kit::Pixels>,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let item = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_4()
                .py_2()
                .rounded(px(8.))
                .cursor_pointer()
                .text_color(hex(&c.text_primary))
                .hover({
                    let bg = c.accent_primary.clone();
                    let fg = c.on_fill(&c.accent_primary);
                    move |s| s.bg(hex(&bg)).text_color(hex(&fg))
                })
                .child(label)
        };
        let title = self.games.get(index).map(|g| g.title.clone()).unwrap_or_default();
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                div()
                    .id("card-menu-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    }))
                    .on_mouse_down(gpui_kit::MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("card-menu")
                    .occlude()
                    .absolute()
                    .left(pos.x)
                    .top(pos.y)
                    .w(px(240.))
                    .p_2()
                    .rounded(px(12.))
                    .bg(hex(&c.bg_elevated))
                    .border_1()
                    .border_color(hex(&c.line()))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .px_4()
                            .py_1()
                            .text_xs()
                            .text_color(hex(&c.text_muted))
                            .overflow_hidden()
                            .max_h(px(20.))
                            .child(gpui_kit::SharedString::from(title)),
                    )
                    .child(item("ctx-update", "Update info & cover").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.context_menu = None;
                            if let Some(game) = this.games.get(index).cloned() {
                                this.fix_match_game(game, cx);
                            }
                            cx.notify();
                        },
                    )))
                    .child(item("ctx-play", "Play").on_click(cx.listener(move |this, _, _, cx| {
                        this.context_menu = None;
                        this.focused = index;
                        this.launch_focused();
                        cx.notify();
                    })))
                    .child(item("ctx-fav", "Favorite / unfavorite").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.context_menu = None;
                            this.focused = index;
                            this.toggle_favorite();
                            cx.notify();
                        },
                    ))),
            )
    }

    fn render_home(
        &mut self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> AnyElement {
        // Top bar: brand, library ribbons, game count.
        let mut ribbons = div().flex().gap_4();
        for (i, label) in RIBBONS.iter().enumerate() {
            ribbons = ribbons.child(
                tab_button(("ribbon", i), *label, i == self.ribbon, c, cx).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.set_ribbon(i);
                        cx.notify();
                    }),
                ),
            );
        }
        ribbons = ribbons.child(
            tab_button(("ribbon", RIBBONS.len()), "Emulators", false, c, cx).on_click(
                cx.listener(|this, _, _, cx| {
                    this.view = View::Emulators;
                    cx.notify();
                }),
            ),
        );
        ribbons = ribbons.child(
            tab_button(("ribbon", RIBBONS.len() + 1), "Saves", false, c, cx).on_click(
                cx.listener(|this, _, _, cx| {
                    this.open_saves();
                    cx.notify();
                }),
            ),
        );
        let top = div()
            .flex()
            .items_center()
            .justify_between()
            .px_8()
            .pt_4()
            .border_b_1()
            .border_color(hex(&c.line()))
            .child(ribbons)
            .child(
                div()
                    .pb_2()
                    .text_size(px(12.))
                    .text_color(hex(&c.text_muted))
                    .child(format!("{} games", self.games.len())),
            );

        let n = self.games.len();
        let stage: AnyElement = if n == 0 {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_4()
                .child(
                    div()
                        .font_family("Georgia")
                        .text_size(px(36.))
                        .child(if self.ribbon == 2 {
                            "No favorites yet"
                        } else if self.ribbon == 1 {
                            "Nothing played yet"
                        } else {
                            "Your library is empty"
                        }),
                )
                .child(
                    div()
                        .text_color(hex(&c.text_secondary))
                        .child("Add ISO files (one or many), or drag them onto this window."),
                )
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .child(primary_button("empty-add", "Add Games", c, cx).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.pick_games(false);
                                cx.notify();
                            }),
                        ))
                        .child(pill_button("empty-folder", "Add Folder", false, c, cx).h(px(52.)).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.pick_games(true);
                                cx.notify();
                            }),
                        )),
                )
                .into_any_element()
        } else {
            // Fixed-size cards in a wrapping grid; the grid scrolls vertically and the
            // scroll follows the focused card.
            let mut grid = div()
                .id("game-grid")
                .track_scroll(&self.grid_scroll)
                .overflow_y_scroll()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_6()
                .px_8()
                .py_6()
                .content_start();
            for i in 0..n {
                grid = grid.child(components::game_card(
                    components::GameCardProps {
                        game: self.games[i].clone(),
                        focused: i == self.focused,
                        index: i,
                    },
                    c,
                    cx,
                ));
            }

            let game = self.games[self.focused].clone();
            let mut meta: Vec<String> = vec![game.platform.clone()];
            if let Some(year) = game.release_year {
                meta.push(year.to_string());
            }
            if let Some(rating) = game.rating {
                meta.push(format!("★ {rating:.0}"));
            }
            if game.playtime_seconds > 0 {
                meta.push(format!("{} min played", game.playtime_seconds / 60));
            }
            let fav_label = if game.is_favorite { "★  Favorited" } else { "☆  Favorite" };

            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(grid)
                .child(
                    div()
                        .px_8()
                        .py_3()
                        .flex()
                        .items_center()
                        .justify_between()
                        .bg(hex(&c.bg_surface))
                        .border_t_1()
                        .border_color(hex(&c.line()))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .font_family("Georgia")
                                        .text_size(px(24.))
                                        .child(game.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_color(hex(&c.text_secondary))
                                        .child(meta.join("  ·  ")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_3()
                                .child(primary_button("play", "▶  Play", c, cx).on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.launch_focused();
                                        cx.notify();
                                    },
                                )))
                                .child(pill_button("fav", fav_label, game.is_favorite, c, cx).h(px(52.)).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_favorite();
                                        cx.notify();
                                    }),
                                )),
                        ),
                )
                .into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(top)
            .child(stage)
            .child(
                div()
                    .h(px(32.))
                    .px_8()
                    .text_size(px(14.))
                    .text_color(hex(&c.accent_secondary))
                    .child(self.notice.clone()),
            )
            .child(components::action_bar(c, cx))
            .into_any_element()
    }
}

pub fn run() {
    let engine = ThemeEngine::load_builtin();
    assert!(engine.active().is_some(), "no built-in theme loaded");

    // IGDB and cloud code use reqwest, which needs a Tokio runtime. GPUI polls our
    // futures on the main thread, so keep a runtime alive and entered for the whole run.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("failed to start async runtime");
    let _runtime_guard = runtime.enter();

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

    let data_dir = if exe_dir.join("data").join("nano.db").exists() {
        exe_dir.join("data")
    } else {
        std::env::current_dir().unwrap_or_default().join("data")
    };
    fs::create_dir_all(&data_dir).expect("failed to create data dir");
    fs::create_dir_all(data_dir.join("cache").join("media")).expect("failed to create cache dir");
    fs::create_dir_all(data_dir.join("roms")).expect("failed to create roms dir");
    fs::create_dir_all(data_dir.join("saves")).expect("failed to create saves dir");
    fs::create_dir_all(data_dir.join("saves").join("states")).expect("failed to create states dir");
    fs::create_dir_all(data_dir.join("backups")).expect("failed to create backups dir");
    fs::create_dir_all(data_dir.join("themes")).expect("failed to create themes dir");
    let config_path = data_dir.join("nano.toml");
    let config = NanoConfig::load(&config_path).unwrap_or_default();
    let config = Arc::new(Mutex::new(config));

    let db_path = data_dir.join("nano.db");
    let conn = database::open(db_path.to_str().unwrap_or("data/nano.db"))
        .expect("failed to open nano.db");
    // Games reference emulator rows, so they must exist before the first game is added.
    let _ = database::ensure_emulators(&conn);
    let db = Arc::new(Mutex::new(conn));

    installer::set_root(data_dir.join("emulators"));
    crate::rom::rawg::set_data_dir(data_dir.clone());
    let shell_data_dir = data_dir.clone();
    let mut engine = Some(engine);
    gpui_kit::application().run(move |cx: &mut App| {
        // Initialize the GPUI Kit layers (component library, theme) before any window.
        gpui_kit::init(cx);
        cx.set_global(Gamepad::new());
        let audio = AudioPlayer::new();
        audio.set_enabled(config.lock().map(|c| c.ui_sounds).unwrap_or(false));
        cx.set_global(audio);
        let rawg_cfg = {
            let lock = config.lock().ok();
            lock.as_deref()
                .unwrap_or(&NanoConfig::default())
                .rawg
                .clone()
        };
        cx.set_global(RawgClient::new(rawg_cfg.api_key));
        cx.spawn(|cx: &mut AsyncApp| {
            let app = (&*cx).clone();
            async move {
                let mut gilrs = gilrs::Gilrs::new().ok();
                loop {
                    app.update_global::<Gamepad, ()>(|gp, _app| gp.tick(&mut gilrs));
                    // Yield to GPUI's executor instead of blocking the main thread,
                    // which would stall the window event loop (nothing draws).
                    app.background_executor()
                        .timer(Duration::from_millis(16))
                        .await;
                }
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1280.), px(720.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Hide the OS caption; Nano draws its own title strip with window buttons.
            titlebar: Some(TitlebarOptions {
                title: Some("Nano".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            ..Default::default()
        };
        eprintln!("nano: opening window (1280x720)");
        let window_ctx = gpui_kit::open_window(options, cx, move |_, cx| {
            let engine = engine.take().expect("shell is built once");
            let config = config.clone();
            let db = db.clone();
            let data_dir = shell_data_dir.clone();
            cx.new(|cx| NanoShell::new(engine, config, db, data_dir, cx))
        });
        eprintln!("nano: activating");
        cx.activate(true);
        eprintln!("nano: activated");
        // open_window returns a Task that only runs once the event loop is polling.
        // Dropping it cancels the window, so hand it to a spawned future and log the result.
        cx.spawn(move |_: &mut AsyncApp| async move {
            match window_ctx.await {
                Ok(_) => eprintln!("nano: window open ok"),
                Err(e) => eprintln!("nano: window open FAILED: {e:?}"),
            }
        })
        .detach();
    });
}

#[allow(dead_code)]
type _ShellEntity = Entity<NanoShell>;

/// Update the shared progress panel (called from worker threads and futures).
fn set_progress(
    progress: &Arc<Mutex<crate::rom::library::ProgressState>>,
    title: &str,
    done: usize,
    total: usize,
    detail: &str,
) {
    if let Ok(mut p) = progress.lock() {
        p.active = true;
        p.title = title.to_string();
        p.done = done;
        p.total = total;
        p.detail = detail.to_string();
    }
}

/// Blend two "#RRGGBB" colors: `t` = 0 gives `a`, 1 gives `b`.
pub(crate) fn mix(a: &str, b: &str, t: f32) -> String {
    let parse = |s: &str| {
        let v = u32::from_str_radix(s.trim_start_matches('#').get(..6).unwrap_or("000000"), 16).unwrap_or(0);
        [(v >> 16) as f32, ((v >> 8) & 0xFF) as f32, (v & 0xFF) as f32]
    };
    let (x, y) = (parse(a), parse(b));
    let ch = |i: usize| (x[i] + (y[i] - x[i]) * t).round() as u32;
    format!("#{:02X}{:02X}{:02X}", ch(0), ch(1), ch(2))
}
