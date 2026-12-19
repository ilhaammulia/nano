pub mod theme;
pub mod nav;
pub mod focus;
pub mod views;
pub mod components;
mod library_state;
mod shell_home;
mod shell_library;
mod shell_menus;
mod shell_rawg;
mod shell_cloud;
mod shell_discord;
mod shell_metadata;
mod shell_roms;
mod shell_settings;
mod shell_nav;
mod shell_session;
mod shell_games;
mod shell_background;
use shell_background::{claim_progress, set_progress};
mod shell_input;
pub(crate) use library_state::{LibrarySort, LibraryState};
use shell_rawg::RawgPickerState;

use crate::core::config::NanoConfig;
use crate::core::database;
use crate::core::models::Game;
use crate::emulator::installer;
use crate::emulator::runner;
use crate::input::audio::AudioPlayer;
use crate::input::gamepad::{Button, Gamepad};
use crate::ui::focus::{FocusItem, FocusNav, MoveDir};
use crate::ui::nav::NavStack;
use crate::rom::rawg::RawgClient;
use crate::ui::components::buttons::{hex, pill_button, primary_button};
use crate::ui::components::file_browser::{FileBrowserState, file_browser_view};
use crate::ui::components::keyboard::{KeyboardState, keyboard_view, KeyboardAction};
use crate::ui::views::cloud_login::{cloud_login_view, CloudLoginState};
use crate::ui::views::emulators::{emulators_view, EmuAction, EmulatorsState};
use crate::ui::views::saves::{saves_view, SaveAction, SaveMenu, SavesState};
use crate::ui::views::quick_menu::{QuickAction, QuickMenuState, quick_menu_view};
use crate::ui::views::rom_manager::{RomManagerState, rom_manager_view};
use crate::ui::views::settings::{SettingsAction, SettingsState, settings_view};
use gpui_kit::{
    AnyElement, App, AsyncApp, Bounds, Context, Entity, FocusHandle, Focusable,
    ExternalPaths, KeyDownEvent, ScrollHandle, Subscription, TitlebarOptions, WeakEntity, Window, WindowBounds, WindowOptions, div,
    prelude::*, px, size, img, FontWeight, SharedString,
};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use theme::{NanoTheme, ThemeEngine};

/// Library ribbons switched with LB / RB.
pub(crate) const RIBBONS: [&str; 3] = ["All Games", "Recently Played", "Favorites"];
/// Built-in theme names, in the same order as `ThemeEngine`.
pub(crate) const THEMES: [&str; 6] = [
    "Nano Dark",
    "Dracula",
    "Catppuccin Mocha",
    "Nord",
    "Tokyo Night",
    "Gruvbox Dark",
];
pub(crate) const STICK_DEADZONE: f32 = 0.25;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StickDir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum View {
    Home,
    GameHub,
    Library,
    Settings,
    QuickMenu,
    RomManager,
    Emulators,
    Saves,
    CloudLogin,
    Discord,
    FileBrowser,
}

/// The main sections shown as tabs in the title bar, in order.
pub(crate) const TABS: [(&str, components::icons::Icon); 5] = [
    ("Home", components::icons::Icon::Grid),
    ("Library", components::icons::Icon::Disc),
    ("Emulators", components::icons::Icon::Gamepad),
    ("Saves", components::icons::Icon::Cloud),
    ("Settings", components::icons::Icon::Gear),
];

/// Which text field the on-screen keyboard is editing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum KeyboardTarget {
    CloudServer,
    CloudUsername,
    CloudPassword,
    DiscordId,
    LibrarySearch,
    RawgQuery,
    /// The RAWG API key typed from Settings → Library.
    RawgKey,
    /// The TheGamesDB API key typed from Settings → Library.
    GamesDbKey,
    /// RetroAchievements username typed from Settings → RetroAchievements.
    RaUsername,
    /// RetroAchievements Web API key typed from Settings → RetroAchievements.
    RaApiKey,
}

/// What the keyboard is currently editing (view + field).
#[derive(Clone, Copy, Debug)]
pub(crate) struct KeyboardEdit {
    pub target: KeyboardTarget,
    /// Field index within the target view (used by views with multiple fields).
    pub field: usize,
}

/// Filter applied to the library list.
pub struct NanoShell {
    theme_engine: ThemeEngine,
    theme: NanoTheme,
    config: Arc<Mutex<NanoConfig>>,
    db: Arc<Mutex<rusqlite::Connection>>,
    data_dir: PathBuf,
    focus: FocusHandle,
    games: Vec<Game>,
    focused: usize,
    /// Focus model for the home grid (2D D-pad navigation).
    home_focus: FocusNav,
    ribbon: usize,
    /// Navigation stack: last element is the screen currently on screen.
    nav: NavStack,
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
    /// Unix timestamp of the most recent completed cloud sync.
    last_sync_at: Option<i64>,
    /// Set to false to stop the save-file watcher of the running game.
    watch_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    presence: crate::discord::Presence,
    /// Bounded cache of decoded pictures (covers, art).
    images: Entity<components::image_lru::LruImageCache>,
    discord_state: crate::ui::views::discord_setup::DiscordState,
    /// A game waiting for the pre-launch sync to finish.
    pending_launch: Option<Game>,
    /// Set while the emulator is saving and closing in the background.
    closing: Arc<std::sync::atomic::AtomicBool>,
    /// Bring Nano back to the front once the emulator is gone.
    pending_refocus: bool,
    /// Notification cards in the top-right corner (newest last, max 3 shown).
    notifications: Vec<components::Notification>,
    /// Guide button overlay (controller legend) is open.
    show_guide: bool,
    /// In-game Guide menu is open while an emulator runs: highlighted row index.
    in_game_menu: Option<usize>,
    /// Handle of Nano's own window, used to bring it forward or minimize it.
    app_window: Option<gpui_kit::AnyWindowHandle>,
    /// Last result line shown in the in-game menu.
    game_menu_status: String,
    /// When the launch zoom started (ms since app start); zoom plays for 600ms.
    launch_started: Option<u128>,
    /// Window width in px, set every frame (the Library grid sizes its tiles from it).
    win_w: f32,
    win_h: f32,
    /// Tiles per row in the Library grid.
    library_cols: usize,
    /// Focused row in the Game Details action list.
    hub_focus: usize,
    /// When the quick menu opened (ms since app start); it slides in for 160ms.
    quick_menu_opened: Option<u128>,
    /// Right-click menu on a game card: (game index, window position).
    context_menu: Option<(usize, gpui_kit::Point<gpui_kit::Pixels>)>,
    /// Focused item inside the card context menu (0..=4).
    context_menu_focus: usize,
    /// Active RAWG metadata picker modal, if open.
    rawg_picker: Option<RawgPickerState>,
    /// Text typed for the RAWG API key while its keyboard is open.
    rawg_key_draft: String,
    tgdb_key_draft: String,
    ra_username_draft: String,
    ra_key_draft: String,
    /// Cached RetroAchievements summary labels keyed by `game.id`.
    ra_progress: std::collections::HashMap<String, Option<String>>,
    /// Cached RetroAchievements game lists keyed by console ID (fetched once per session).
    ra_lists: Arc<Mutex<std::collections::HashMap<u32, Vec<crate::retroachievements::RaGameEntry>>>>,
    /// Latest background RetroAchievements fetch result: `(game_id, label)`.
    ra_pending: Arc<Mutex<Option<(String, Option<String>)>>>,
    /// Cards per row, measured from the window width each frame.
    grid_cols: usize,
    /// Scroll handle for the horizontal home shelf.
    shelf_scroll: ScrollHandle,
    home_scroll: ScrollHandle,
    /// Library list scroll position; keeps the focused row on screen.
    library_scroll: gpui_kit::UniformListScrollHandle,
    /// Library (focused tile, columns, game count) the list was last scrolled to.
    /// Only a changed focus scrolls, so the mouse wheel and drag can move freely.
    library_scrolled_to: Option<(usize, usize, usize)>,
    /// Active touch/mouse drag on the shelf or the Library list.
    shelf_drag: Option<components::swipe::DragScroll>,
    library_drag: Option<components::swipe::DragScroll>,
    /// When the last drag ended; clicks right after are ignored.
    drag_ended: Option<std::time::Instant>,
    /// Text scale from the "Large text" setting (1.0 or 1.25).
    text_scale: f32,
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
    last_view: Option<View>,
    view_shown_at: Option<u128>,
    notice_seen: Option<(String, std::time::Instant)>,
    /// Tracks how long the current screen's own status toast has been visible.
    page_status_seen: Option<(String, std::time::Instant)>,
    launching: Option<Game>,
    launch_handle: Option<runner::LaunchHandle>,
    /// Wall-clock instant the running game was started, for play time accounting.
    play_started_at: Option<std::time::Instant>,
    /// The game currently shown in the Game Hub view.
    current_game: Option<Game>,
    stick_dir: Option<StickDir>,
    /// UI scale derived from window height: 800p handheld = 1.0, 1080p = 1.2, 4K = 2.0.
    ui_scale: f32,
    /// Library view state: current filter + sort over the game list.
    library_state: LibraryState,
    /// File browser state for the Add Games flow.
    file_browser_state: FileBrowserState,
    /// On-screen keyboard state, Some when a text field is active.
    keyboard_state: Option<KeyboardState>,
    /// Which field the keyboard is currently editing.
    keyboard_edit: Option<KeyboardEdit>,
    /// Local minute last shown in the title bar clock; a change repaints the screen.
    clock_minute: i64,
    /// When the boot splash started (anim ms), or None once dismissed.
    boot_started: Option<u128>,
    /// Previous game during a hero cross-fade, for the fade-out layer.
    hero_prev_game: Option<Game>,
    /// When the hero cross-fade started (anim ms), or None when idle.
    hero_fade_start: Option<u128>,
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

            if !just_pressed.is_empty() {
                // Error cards stay until the user presses a button.
                this.dismiss_error_notices();
            }
            let mut keys: Vec<&'static str> = Vec::new();
            for btn in &just_pressed {
                match btn {
                    Button::DPadUp => keys.push("up"),
                    Button::DPadDown => keys.push("down"),
                    Button::DPadLeft => keys.push("left"),
                    Button::DPadRight => keys.push("right"),
                    Button::South => keys.push("enter"),
                    Button::Start => keys.push("start"),
                    Button::East => keys.push("escape"),
                    Button::West => keys.push("x"),
                    Button::North => keys.push("y"),
                    Button::Select => keys.push("menu"),
                    Button::Mode => keys.push("guide"),
                    Button::LeftTrigger => keys.push("lb"),
                    Button::RightTrigger => keys.push("rb"),
                    Button::LeftTrigger2 => keys.push("tab_prev"),
                    Button::RightTrigger2 => keys.push("tab_next"),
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

            cx.notify();
        });

        let text_scale = if config.lock().map(|c| c.large_text).unwrap_or(false) { 1.25 } else { 1.0 };
        let mut shell = Self {
            theme_engine,
            theme,
            config,
            db,
            data_dir,
            focus: cx.focus_handle(),
            games: games.clone(),
            focused: 0,
            home_focus: FocusNav::new(Vec::new()),
            ribbon: 0,
            nav: NavStack::from(View::Home),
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
            last_sync_at: None,
            pending_launch: None,
            closing: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            pending_refocus: false,
            watch_flag: None,
            presence: crate::discord::Presence::new(),
            images: components::image_lru::LruImageCache::new(cx),
            discord_state: Default::default(),
            notifications: Vec::new(),
            show_guide: false,
            in_game_menu: None,
            app_window: None,
            game_menu_status: String::new(),
            launch_started: None,
            win_w: 1280.0,
            win_h: 800.0,
            library_cols: 5,
            hub_focus: 0,
            quick_menu_opened: None,
            context_menu: None,
            context_menu_focus: 0,
            rawg_picker: None,
            rawg_key_draft: String::new(),
            tgdb_key_draft: String::new(),
            ra_username_draft: String::new(),
            ra_key_draft: String::new(),
            ra_progress: std::collections::HashMap::new(),
            ra_lists: Arc::new(Mutex::new(std::collections::HashMap::new())),
            ra_pending: Arc::new(Mutex::new(None)),
            grid_cols: 6,
            shelf_scroll: ScrollHandle::new(),
            home_scroll: ScrollHandle::new(),
            library_scroll: gpui_kit::UniformListScrollHandle::new(),
            library_scrolled_to: None,
            shelf_drag: None,
            library_drag: None,
            drag_ended: None,
            text_scale,
            scrolled_to: None,
            progress: Arc::new(Mutex::new(Default::default())),
            picked_paths: Arc::new(Mutex::new(None)),
            add_report: Arc::new(Mutex::new(None)),
            notice: String::new(),
            last_view: None,
            view_shown_at: None,
            notice_seen: None,
            page_status_seen: None,
            launching: None,
            launch_handle: None,
            play_started_at: None,
            current_game: None,
            stick_dir: None,
            ui_scale: 1.0,
            library_state: LibraryState::default(),
            file_browser_state: FileBrowserState::default(),
            keyboard_state: None,
            keyboard_edit: None,
            clock_minute: chrono::Local::now().timestamp() / 60,
            boot_started: Some(crate::ui::components::busy::anim_ms()),
            hero_prev_game: None,
            hero_fade_start: None,
            subscription,
        };
        let initial = if THEMES.contains(&config_ref.theme.as_str()) {
            config_ref.theme.clone()
        } else {
            THEMES[0].to_string()
        };
        shell.apply_theme(&initial, cx);
        shell.settings_state.status.clear();
        shell.apply_discord_config();
        crate::rom::rawg::set_download_covers(config_ref.download_covers);
        // Fill in covers and info for games that never got them, once the window is up.
        if config_ref.auto_scan {
            shell.scan_missing(cx);
        }
        // Boot chime, played once at startup.
        let audio = cx.global::<AudioPlayer>();
        audio.play_boot();
        // Seed the library view with all games (its own filter/sort applies on top).
        shell.library_state.refresh(&games);
        // Covers saved by older versions get a small card-sized copy, off the UI thread.
        let covers: Vec<String> = shell.games.iter().filter_map(|g| g.cover_path.clone()).collect();
        if !covers.is_empty() {
            thread::spawn(move || crate::rom::thumbs::backfill(covers));
        }
        // Background results are checked 5 times a second while idle, or 60 while something animates.
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let mut was_animating = false;
                loop {
                    let wait = if was_animating { 16 } else { 200 };
                    app.background_executor().timer(Duration::from_millis(wait)).await;
                    let step = this.update(&mut app, |this, cx| {
                        let changed = this.tick_background(cx);
                        let animating = this.is_animating();
                        if changed || animating || was_animating {
                            cx.notify();
                        }
                        animating
                    });
                    match step {
                        Ok(a) => was_animating = a,
                        Err(_) => break,
                    }
                }
            }
        })
        .detach();
        shell
    }

    // ----- library -------------------------------------------------------

    // ----- settings helpers ---------------------------------------------

    // ----- actions -------------------------------------------------------

    // ----- input ---------------------------------------------------------

}

impl Focusable for NanoShell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for NanoShell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.focus(&self.focus, cx);
        self.app_window = Some(window.window_handle());
        self.sync_page_status(std::time::Instant::now());
        // Every text size in the app is in rems, so one value scales all of them.
        window.set_rem_size(px(16. * self.text_scale));
        let c = self.theme.colors.clone();
        // Cards are 180 wide with 16 gaps and 32 padding on each side.
        let width: f32 = window.viewport_size().width.into();
        let height: f32 = window.viewport_size().height.into();
        // UI scale: 1.0 at 800p handheld, rising to 2.0 at 4K.
        self.ui_scale = (height / 800.0).clamp(1.0, 2.0);
        self.win_w = width;
        self.win_h = height;
        self.grid_cols = (((width - 64. + 16.) / (180. * self.ui_scale + 16.)).floor() as usize).max(1);
        if self.nav.current() == Some(&View::Home) && !self.games.is_empty() {
            // Games first, then the two utility tiles (Library, Add games).
            let n = (self.games.len() + 2) as usize;
            if self.home_focus.len() != n || self.home_focus.focused() >= n {
                let items: Vec<FocusItem> = (0..n)
                    .map(|i| FocusItem {
                        id: i,
                        col: i as i32,
                        row: 0,
                    })
                    .collect();
                self.home_focus.set_items(items);
                self.home_focus.set_focused(0);
            } else {
                let positions: Vec<(i32, i32)> = (0..n)
                    .map(|i| (i as i32, 0))
                    .collect();
                self.home_focus.set_positions(&positions);
            }
            self.focused = self.home_focus.focused();
        }
        if self.nav.current() == Some(&View::Home) && self.scrolled_to != Some(self.focused) {
            // Minimal scroll: the focused card is always fully on screen, and the shelf
            // only moves when focus would otherwise leave the viewport.
            self.shelf_scroll.scroll_to_item(self.focused.min(self.games.len() + 1));
            self.scrolled_to = Some(self.focused);
        }

        // Fade the screen body in when the view changes (the Quick Menu overlay does not count).
        let view_now = self.nav.current().cloned();
        if view_now != self.last_view {
            let overlay = matches!(view_now, Some(View::QuickMenu))
                || matches!(self.last_view, Some(View::QuickMenu));
            if self.last_view.is_some() && !overlay {
                self.view_shown_at = Some(crate::ui::components::busy::anim_ms());
            }
            self.last_view = view_now;
        }
        // New screens fade in and drift up ~10 px into place (Switch/PS5 crisp cadence).
        let (body_opacity, body_lift) = match self.view_shown_at {
            Some(start) if !crate::ui::components::busy::reduce_motion() => {
                let t = (crate::ui::components::busy::anim_ms().saturating_sub(start) as f32 / 140.0).clamp(0.0, 1.0);
                if t >= 1.0 {
                    self.view_shown_at = None;
                }
                let eased = 1.0 - (1.0 - t) * (1.0 - t);
                (0.45 + 0.55 * eased, (1.0 - eased) * 10.0)
            }
            Some(_) => {
                self.view_shown_at = None;
                (1.0, 0.0)
            }
            None => (1.0, 0.0),
        };
        let body: AnyElement = match self.nav.current() {
            Some(View::Home) | Some(View::QuickMenu) => self.render_home(cx, &c),
            Some(View::GameHub) => {
                if let Some(ref game) = self.current_game {
                    let achievements = self.ra_progress.get(&game.id).and_then(|v| v.clone());
                    crate::ui::views::game_detail::game_detail_view(
                        &crate::ui::views::game_detail::GameDetailProps {
                            game: game.clone(),
                            focused: self.hub_focus,
                            achievements,
                            win_w: self.win_w,
                            win_h: window.viewport_size().height.into(),
                        },
                        &c,
                        cx,
                    )
                    .into_any_element()
                } else {
                    div().into_any_element()
                }
            }
            Some(View::Library) => self.library_view(&c, cx).into_any_element(),
            Some(View::Settings) => settings_view(&self.settings_state, &c, cx).into_any_element(),
            Some(View::RomManager) => rom_manager_view(&self.rom_manager_state, &c, cx).into_any_element(),
            Some(View::Emulators) => emulators_view(&self.emulators_state, self.win_w, &c, cx).into_any_element(),
            Some(View::Saves) => saves_view(&self.saves_state, self.win_w, window.viewport_size().height.into(), &c, cx).into_any_element(),
            Some(View::CloudLogin) => cloud_login_view(&self.cloud_login_state, &c, cx).into_any_element(),
            Some(View::Discord) => crate::ui::views::discord_setup::discord_view(&self.discord_state, &c, cx).into_any_element(),
            Some(View::FileBrowser) => file_browser_view(&self.file_browser_state, &c, cx).into_any_element(),
            None => div().into_any_element(),
        };

        // Per-screen controller hints shown in the bottom action bar (SteamOS/PS5 style).
        let hints: &[(&str, &str)] = match self.nav.current() {
            Some(View::Home) => &[("A", "Open"), ("Y", "Favorite"), ("LB RB", "Tabs"), ("LT RT", "Sections"), ("≡", "Menu")],
            Some(View::GameHub) => &[("A", "Play / Select"), ("B", "Back")],
            Some(View::Library) => &[("LB RB", "Filter"), ("X", "Search"), ("Y", "Sort"), ("A", "Open"), ("B", "Back")],
            Some(View::QuickMenu) => &[("↑ ↓", "Move"), ("A", "Select"), ("B", "Close")],
            Some(View::Settings) => &[("↑ ↓", "Move"), ("← →", "Pane"), ("A", "Change"), ("B", "Back")],
            Some(View::Emulators) => &[("↑ ↓", "Move"), ("A", "Install / Use"), ("B", "Back")],
            Some(View::Saves) => &[("↑ ↓ ← →", "Move"), ("A / Y", "Options"), ("B", "Back")],
            Some(View::RomManager) => &[("↑ ↓", "Move"), ("← →", "Pane"), ("LB RB", "Filter"), ("A", "Run"), ("B", "Back")],
            Some(View::FileBrowser) => &[("↑ ↓", "Move"), ("A", "Pick"), ("Start", "Add"), ("X", "All"), ("Y", "Select"), ("B", "Back")],
            Some(View::CloudLogin) | Some(View::Discord) => &[("↑ ↓", "Move"), ("X", "Keyboard"), ("A", "Confirm"), ("B", "Back")],
            None => &[],
        };
        // Show the glyphs of the connected controller (PlayStation, Nintendo, Xbox).
        let pad_type = components::glyphs::current_type(cx.global::<Gamepad>().state());
        let hint_glyphs: Vec<(String, &str)> = hints
            .iter()
            .map(|(key, text)| (components::glyphs::hint_key_glyph(key, pad_type), *text))
            .collect();
        let hint_pairs_all: Vec<(&str, &str)> =
            hint_glyphs.iter().map(|(g, t)| (g.as_str(), *t)).collect();
        // Narrow windows (handhelds): smaller hints and at most four, so the bar never overflows.
        let compact_hints = self.win_w < 1100.0;
        let hint_pairs: Vec<(&str, &str)> = if compact_hints && hint_pairs_all.len() > 4 {
            hint_pairs_all[..4].to_vec()
        } else {
            hint_pairs_all
        };

        let sync_label = if self.syncing.load(std::sync::atomic::Ordering::Relaxed) {
            "Syncing…".to_string()
        } else if let Some(ts) = self.last_sync_at {
            chrono::DateTime::from_timestamp(ts, 0)
                .map(|dt| format!("Last sync {}", dt.with_timezone(&chrono::Local).format("%b %-d, %-I:%M %p")))
                .unwrap_or_else(|| "Last sync: Never".to_string())
        } else {
            "Last sync: Never".to_string()
        };
        let working = self.is_busy();
        let width: f32 = window.viewport_size().width.into();
        let mut root = div()
            .image_cache(components::image_lru::LruProvider(self.images.clone()))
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
            .child(components::title_strip(
                match self.nav.current() {
                    Some(View::GameHub) => "Game",
                    Some(View::QuickMenu) => "Quick Menu",
                    Some(View::RomManager) => "ROM Manager",
                    Some(View::CloudLogin) => "Cloud sign-in",
                    Some(View::Discord) => "Discord",
                    Some(View::FileBrowser) => "Add games",
                    _ => "",
                },
                self.active_tab(),
                self.win_w < 1150.0,
                &chrono::Local::now().format("%-I:%M %p").to_string(),
                &sync_label,
                self.syncing.load(std::sync::atomic::Ordering::Relaxed),
                &c,
                cx,
            ))
            .child(div().h(px(3.)).w_full().child(if working {
                components::busy::global_busy_bar(width, &c).into_any_element()
            } else {
                div().into_any_element()
            }))
            .child(div().flex_1().w_full().overflow_hidden().opacity(body_opacity).relative().top(px(body_lift)).child(body))
            .child(components::action_bar(
                &hint_pairs,
                compact_hints,
                self.nav.current() != Some(&View::Library),
                &c,
                cx,
            ));

        if self.nav.current() == Some(&View::QuickMenu) {
            let slide = self.quick_menu_offset();
            root = root.child(quick_menu_view(&self.quick_menu_state, &c, slide, self.ui_scale, cx));
        }
        if let Some((index, pos)) = self.context_menu {
            let in_hub = self.nav.current() == Some(&View::GameHub) && self.current_game.is_some();
            if in_hub {
                root = root.child(self.detail_context_menu(pos, &c, cx));
            } else if self.games.get(index).is_some() && self.nav.current() == Some(&View::Home) {
                root = root.child(self.card_menu(index, pos, &c, cx));
            } else {
                self.context_menu = None;
            }
        }
        let now = std::time::Instant::now();
        self.notifications.retain(|n| n.expires_at > now);
        // The status toast hides itself 6 s after its text last changed.
        if self.notice_seen.as_ref().map(|(t, _)| t != &self.notice).unwrap_or(true) {
            self.notice_seen = Some((self.notice.clone(), now));
        }
        let notice_fresh = self
            .notice_seen
            .as_ref()
            .map(|(_, at)| now.duration_since(*at) < std::time::Duration::from_secs(6))
            .unwrap_or(false)
            || self.is_busy();
        let shown_notice = if notice_fresh
            && !self.notifications.iter().any(|n| n.body.as_deref() == Some(self.notice.as_str()) || n.title == self.notice)
        {
            self.notice.as_str()
        } else {
            ""
        };
        if !self.notifications.is_empty() || !shown_notice.is_empty() {
            root = root.child(components::notification_stack(&self.notifications, shown_notice, &c, cx));
        }
        let job = self.progress.lock().ok().map(|p| p.clone()).filter(|p| p.active);
        if let Some(job) = job {
            root = root.child(components::progress_panel(&job, &c));
        }
        if let Some(title) = self.launching.as_ref().map(|g| g.title.clone()) {
            match self.launch_started.filter(|_| self.launch_zoom_running()) {
                Some(started) => {
                    let cover = self
                        .launching
                        .as_ref()
                        .and_then(|g| g.cover_path.clone())
                        .filter(|p| std::path::Path::new(p).exists())
                        .map(|p| crate::rom::thumbs::card_image(&p));
                    root = root.child(components::launch_zoom(&title, started, cover, &c));
                }
                None => root = root.child(components::launch_veil(&title, &c, cx)),
            }
        }
        if let Some(index) = self.in_game_menu {
            let title = self.launching.as_ref().map(|g| g.title.clone()).unwrap_or_default();
            root = root.child(components::in_game_menu(index, &title, &self.game_menu_status, &c, cx));
        }
        if self.show_guide {
            let controller = components::glyphs::current_type(cx.global::<Gamepad>().state());
            root = root.child(components::guide_overlay(controller, &c));
        }

        // Boot splash: centered logo that fades in over the first second, skippable by any button.
        if let Some(started) = self.boot_started {
            let now = crate::ui::components::busy::anim_ms();
            let elapsed = now.saturating_sub(started);
            if elapsed < 1100 {
                // Overlay fades from opaque (bg_base) to transparent over 1s.
                let t = (elapsed as f32 / 1000.0).clamp(0.0, 1.0);
                let alpha = ((1.0 - t) * 255.0) as u8;
                root = root.child(
                    div()
                        .id("boot-splash")
                        .size_full()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bg(hex(&format!("{}{:02X}", &c.bg_base[1..7], alpha)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_col()
                        .child(
                            div()
                                .font_family("Georgia")
                                .text_size(gpui_kit::rems(64. / 16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&c.accent_secondary))
                                .child("Nano"),
                        )
                        .child(
                            div()
                                .text_size(gpui_kit::rems(18. / 16.))
                                .text_color(hex(&c.text_secondary))
                                .mt(px(8.))
                                .child("Press any button to continue"),
                        ),
                );
            } else {
                self.boot_started = None;
            }
        }

        if self.rawg_picker.is_some() {
            root = root.child(self.rawg_picker_view(&c, cx));
        }

        // On-screen keyboard overlay when a text field is active.
        if let Some(ref kb) = self.keyboard_state {
            let target = self.keyboard_edit.map(|e| e.target);
            let (title, text) = match target {
                Some(KeyboardTarget::LibrarySearch) => ("Search library", self.library_state.query.clone()),
                Some(KeyboardTarget::RawgQuery) => (
                    "Search RAWG",
                    self.rawg_picker
                        .as_ref()
                        .map(|p| p.query.clone())
                        .unwrap_or_else(|| kb.text.clone()),
                ),
                Some(KeyboardTarget::CloudServer) => ("Server address", kb.text.clone()),
                Some(KeyboardTarget::CloudUsername) => ("Username", kb.text.clone()),
                Some(KeyboardTarget::CloudPassword) => ("Password", kb.text.clone()),
                Some(KeyboardTarget::DiscordId) => ("Discord Application ID", self.discord_state.id.clone()),
                Some(KeyboardTarget::RawgKey) => ("RAWG API key", self.rawg_key_draft.clone()),
                Some(KeyboardTarget::GamesDbKey) => ("TheGamesDB API key", self.tgdb_key_draft.clone()),
                Some(KeyboardTarget::RaUsername) => ("RetroAchievements username", self.ra_username_draft.clone()),
                Some(KeyboardTarget::RaApiKey) => ("RetroAchievements Web API key", self.ra_key_draft.clone()),
                None => ("Type", kb.text.clone()),
            };
            root = root.child(keyboard_view(kb, title, &text, &c, cx));
        }

        root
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
    let config = crate::application::SettingsUseCase::load(&config_path).unwrap_or_default();
    let config = Arc::new(Mutex::new(config));

    let db_path = data_dir.join("nano.db");
    let conn = database::open(db_path.to_str().unwrap_or("data/nano.db"))
        .expect("failed to open nano.db");
    // Games reference emulator rows, so they must exist before the first game is added.
    let _ = crate::application::EmulatorUseCase::ensure_emulators(&conn);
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
        crate::ui::components::busy::set_reduce_motion(
            config.lock().map(|c| c.reduce_motion).unwrap_or(false),
        );
        cx.set_global(audio);
        let rawg_cfg = {
            let lock = config.lock().ok();
            lock.as_deref()
                .unwrap_or(&NanoConfig::default())
                .rawg
                .clone()
        };
        let tgdb_key = config.lock().ok().map(|c| c.thegamesdb.api_key.clone()).unwrap_or_default();
        cx.set_global(RawgClient::new(rawg_cfg.api_key).with_thegamesdb(tgdb_key));
        cx.spawn(|cx: &mut AsyncApp| {
            let app = (&*cx).clone();
            async move {
                let mut gilrs = gilrs::Gilrs::new().ok();
                let mut chord = false;
                // Which controller is in the player's hands, so button pictures match it.
                let pad_info = |g: &gilrs::Gilrs, id: gilrs::GamepadId| {
                    let pad = g.gamepad(id);
                    (pad.name().to_string(), pad.vendor_id())
                };
                let mut last_info: Option<(String, Option<u16>)> = None;
                // A pad that was already plugged in before Nano started.
                let mut announce_info: Option<(String, Option<u16>)> = gilrs
                    .as_ref()
                    .and_then(|g| g.gamepads().find(|(_, p)| p.is_connected()).map(|(id, _)| pad_info(g, id)));
                loop {
                    // Only wake the window when the controller did something. Updating the
                    // global on every poll would repaint the whole UI 60 times a second.
                    let mut events = Vec::new();
                    if let Some(g) = gilrs.as_mut() {
                        // Some pads report the D-pad as buttons and others as two axes: turn
                        // the axes into buttons so both work, and let a held D-pad repeat.
                        use gilrs::ev::filter::{axis_dpad_to_button, Filter, Repeat};
                        while let Some(e) = g
                            .next_event()
                            .filter_ev(&axis_dpad_to_button, g)
                            .filter_ev(&Repeat { after: Duration::from_millis(400), every: Duration::from_millis(110) }, g)
                        {
                            events.push(e);
                        }
                    }
                    if let (Some(g), Some(e)) = (gilrs.as_ref(), events.last()) {
                        // The pad that was just used is the one to draw buttons for.
                        let info = pad_info(g, e.id);
                        if last_info.as_ref() != Some(&info) {
                            announce_info = Some(info);
                        }
                    }
                    if !events.is_empty() || chord || announce_info.is_some() {
                        let info = announce_info.take();
                        if let Some(i) = &info {
                            last_info = Some(i.clone());
                        }
                        chord = app.update_global::<Gamepad, bool>(|gp, _app| {
                            if let Some((name, vendor)) = info {
                                gp.set_controller(name, vendor);
                            }
                            gp.tick(events);
                            gp.chord_pending()
                        });
                    }
                    // No pad plugged in: only hot-plug needs noticing, so wake rarely.
                    let pad_present = gilrs.as_ref().map_or(false, |g| g.gamepads().any(|(_, p)| p.is_connected()));
                    let wait = if chord { 16 } else if pad_present { 25 } else { 250 };
                    app.background_executor().timer(Duration::from_millis(wait)).await;
                }
            }
        })
        .detach();

        // Open big (1600x900), but never larger than 92% of the screen.
        let (win_w, win_h) = match cx.primary_display() {
            Some(d) => {
                let b = d.bounds().size;
                (
                    (f32::from(b.width) * 0.92).min(1600.0).max(1000.0),
                    (f32::from(b.height) * 0.92).min(900.0).max(640.0),
                )
            }
            None => (1600.0, 900.0),
        };
        let bounds = Bounds::centered(None, size(px(win_w), px(win_h)), cx);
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
        eprintln!("nano: opening window ({win_w}x{win_h})");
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
