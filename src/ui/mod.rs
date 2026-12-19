pub mod theme;
pub mod nav;
pub mod focus;
pub mod views;
pub mod components;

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
const STICK_DEADZONE: f32 = 0.25;

#[derive(Clone, Copy, PartialEq, Eq)]
enum StickDir {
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
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum LibraryFilter {
    #[default]
    All,
    PlayStation2,
    PlayStation1,
    PSP,
    GameCube,
    Nintendo3DS,
    Favorites,
    RecentlyPlayed,
}

/// Sort order for the library list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum LibrarySort {
    #[default]
    TitleAZ,
    LastPlayed,
    Rating,
    ReleaseYear,
}

/// State for the library view: filters + sorts the full game list.
#[derive(Clone, Debug, Default)]
pub(crate) struct LibraryState {
    pub filter: LibraryFilter,
    pub sort: LibrarySort,
    /// Index of the focused game in the filtered list.
    pub focused: usize,
    pub games: Vec<Game>,
    /// Title search typed with the on-screen keyboard (empty = no search).
    pub query: String,
    /// Games per filter, in tab order: All, PS2, PS1, PSP, GC, 3DS, Favorites, Recently Played.
    pub counts: [usize; 8],
}

impl LibraryState {
    /// Rebuild the filtered + sorted game list from the full library.
    pub fn refresh(&mut self, all: &[Game]) {
        let mut out: Vec<Game> = all.iter().cloned().collect();
        self.counts = [
            all.len(),
            all.iter().filter(|g| g.platform == "PS2").count(),
            all.iter().filter(|g| g.platform == "PS1").count(),
            all.iter().filter(|g| g.platform == "PSP").count(),
            all.iter().filter(|g| g.platform == "GC").count(),
            all.iter().filter(|g| g.platform == "3DS").count(),
            all.iter().filter(|g| g.is_favorite).count(),
            all.iter().filter(|g| g.last_played_at.is_some()).count(),
        ];
        let q = self.query.trim().to_lowercase();
        if !q.is_empty() {
            out.retain(|g| g.title.to_lowercase().contains(&q));
        }
        match self.filter {
            LibraryFilter::PlayStation2 => out.retain(|g| g.platform == "PS2"),
            LibraryFilter::PlayStation1 => out.retain(|g| g.platform == "PS1"),
            LibraryFilter::PSP => out.retain(|g| g.platform == "PSP"),
            LibraryFilter::GameCube => out.retain(|g| g.platform == "GC"),
            LibraryFilter::Nintendo3DS => out.retain(|g| g.platform == "3DS"),
            LibraryFilter::Favorites => out.retain(|g| g.is_favorite),
            LibraryFilter::RecentlyPlayed => {
                out.retain(|g| g.last_played_at.is_some());
            }
            LibraryFilter::All => {}
        }
        match self.sort {
            LibrarySort::TitleAZ => out.sort_by(|a, b| a.title.cmp(&b.title)),
            LibrarySort::LastPlayed => {
                out.sort_by(|a, b| b.last_played_at.cmp(&a.last_played_at));
            }
            LibrarySort::Rating => out.sort_by(|a, b| b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal)),
            LibrarySort::ReleaseYear => {
                out.sort_by(|a, b| b.release_year.cmp(&a.release_year));
            }
        }
        self.games = out;
        if self.focused >= self.games.len() {
            self.focused = self.games.len().saturating_sub(1);
        }
    }

    /// Move focus in the filtered list (wraps around).
    pub fn move_focus(&mut self, delta: isize) {
        if self.games.is_empty() {
            return;
        }
        let n = self.games.len() as isize;
        self.focused = (self.focused as isize + delta).rem_euclid(n) as usize;
    }

    /// Move in the cover grid: `dx` columns left/right, `dy` rows up/down. Stops at the edges.
    pub fn step(&mut self, dx: isize, dy: isize, cols: usize) {
        let n = self.games.len() as isize;
        if n == 0 {
            return;
        }
        let target = self.focused as isize + dx + dy * cols as isize;
        if (0..n).contains(&target) {
            self.focused = target as usize;
        }
    }

    /// Position of the current filter in the tab row.
    pub fn filter_index(&self) -> usize {
        match self.filter {
            LibraryFilter::All => 0,
            LibraryFilter::PlayStation2 => 1,
            LibraryFilter::PlayStation1 => 2,
            LibraryFilter::PSP => 3,
            LibraryFilter::GameCube => 4,
            LibraryFilter::Nintendo3DS => 5,
            LibraryFilter::Favorites => 6,
            LibraryFilter::RecentlyPlayed => 7,
        }
    }

    /// Jump to the tab at `index` (wraps). The caller must call `refresh` after.
    pub fn set_filter_index(&mut self, index: usize) {
        self.filter = [
            LibraryFilter::All,
            LibraryFilter::PlayStation2,
            LibraryFilter::PlayStation1,
            LibraryFilter::PSP,
            LibraryFilter::GameCube,
            LibraryFilter::Nintendo3DS,
            LibraryFilter::Favorites,
            LibraryFilter::RecentlyPlayed,
        ][index % 8];
        self.focused = 0;
    }

    /// Cycle to the next filter. The caller must call `refresh` with the full list after.
    pub fn next_filter(&mut self) {
        self.filter = match self.filter {
            LibraryFilter::All => LibraryFilter::PlayStation2,
            LibraryFilter::PlayStation2 => LibraryFilter::PlayStation1,
            LibraryFilter::PlayStation1 => LibraryFilter::PSP,
            LibraryFilter::PSP => LibraryFilter::GameCube,
            LibraryFilter::GameCube => LibraryFilter::Nintendo3DS,
            LibraryFilter::Nintendo3DS => LibraryFilter::Favorites,
            LibraryFilter::Favorites => LibraryFilter::RecentlyPlayed,
            LibraryFilter::RecentlyPlayed => LibraryFilter::All,
        };
    }

    /// Cycle to the next sort order.
    pub fn next_sort(&mut self) {
        self.sort = match self.sort {
            LibrarySort::TitleAZ => LibrarySort::LastPlayed,
            LibrarySort::LastPlayed => LibrarySort::Rating,
            LibrarySort::Rating => LibrarySort::ReleaseYear,
            LibrarySort::ReleaseYear => LibrarySort::TitleAZ,
        };
    }
}

/// State for the RAWG metadata picker modal opened from a game card's context menu or Game Options.
struct RawgPickerState {
    game: Game,
    query: String,
    query_dirty: bool,
    search_seq: u64,
    results: Vec<crate::rom::rawg::RawgGame>,
    /// Cached preview paths keyed by `RawgGame.id` as they finish downloading.
    thumbs: std::collections::HashMap<i32, PathBuf>,
    focused: usize,
    loading: bool,
    status: String,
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

    fn load_games(db: &Arc<Mutex<rusqlite::Connection>>, ribbon: usize) -> Vec<Game> {
        let mut games = db
            .lock()
            .ok()
            .and_then(|conn| {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo)
                    .load_games(None)
                    .ok()
            })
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

    /// Remove a game: its ROM file and its library entry go. Save files, save states,
    /// memory cards and the emulator settings are never touched.
    fn remove_game(&mut self, game: Game, cx: &mut Context<Self>) {
        let rom = std::path::Path::new(&game.rom_path);
        let rom_note = match std::fs::remove_file(rom) {
            Ok(()) => "ROM deleted",
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "ROM was already gone",
            Err(_) => "ROM file could not be deleted",
        };
        let result = match self.db.lock() {
            Ok(conn) => {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo).delete_game(&game.id)
            }
            Err(_) => Err("database is busy".to_string()),
        };
        match result {
            Ok(_) => {
                self.after_library_change();
                self.announce(&format!(
                    "Removed {} from the library. {rom_note}; saves are kept.",
                    game.title
                ));
            }
            Err(e) => self.announce(&format!("Could not remove {}: {e}", game.title)),
        }
        cx.notify();
    }

    fn reload_games(&mut self) {
        self.games = Self::load_games(&self.db, self.ribbon);
        if self.focused >= self.games.len() {
            self.focused = self.games.len().saturating_sub(1);
        }
        // Library view shows all games with its own filter/sort.
        self.refresh_library();
    }

    /// Re-load the full game list and re-apply the library filter/sort.
    fn refresh_library(&mut self) {
        self.library_scrolled_to = None;
        if let Ok(conn) = self.db.lock() {
            let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
            if let Ok(all) = crate::application::LibraryUseCase::new(&repo).load_games(None) {
                if let Some(cur_id) = self.current_game.as_ref().map(|g| g.id.as_str()) {
                    if let Some(updated) = all.iter().find(|g| g.id == cur_id) {
                        self.current_game = Some(updated.clone());
                    }
                }
                self.library_state.refresh(&all);
            }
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
        self.home_focus.set_items(Vec::new());
        self.refresh_library();
    }

    /// Move home focus in a direction and start a hero cross-fade when the
    /// focused game changes. Returns the new focused index.
    fn move_home_focus(&mut self, dir: MoveDir, _cx: &mut Context<Self>) -> usize {
        let prev = self.focused;
        self.home_focus.move_dir(dir);
        let focused = self.home_focus.focused();
        self.focused = focused;
        let game_count = self.games.len();
        if focused != prev && prev < game_count && focused < game_count {
            if let Some(game) = self.games.get(prev).cloned() {
                self.hero_prev_game = Some(game);
            }
            self.hero_fade_start = Some(crate::ui::components::busy::anim_ms());
        }
        // Scrolling the shelf to follow focus happens in `render` when `focused` changes.
        focused
    }

    fn toggle_favorite(&mut self) {
        let Some(game) = self.games.get(self.focused).cloned() else {
            return;
        };
        let now_fav = !game.is_favorite;
        let result = match self.db.lock() {
            Ok(conn) => {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo).set_favorite(&game.id, now_fav)
            }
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

    /// Open the Game Hub for the given game: push GameHub onto the nav stack
    /// and remember the game so the view can render it.
    fn launch_game_hub(&mut self, game: Game, cx: &mut Context<Self>) {
        self.fetch_ra_progress_if_needed(&game);
        self.current_game = Some(game);
        self.hub_focus = 0;
        self.nav.push(View::GameHub);
        cx.notify();
    }

    /// Fetch RetroAchievements progress once per game when enabled and configured.
    fn fetch_ra_progress_if_needed(&mut self, game: &Game) {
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

    /// Open the side panel with its slide-in animation.
    pub(crate) fn open_quick_menu(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() != Some(&View::QuickMenu) {
            self.nav.push(View::QuickMenu);
            cx.global::<AudioPlayer>().play_side_menu(true);
        }
        self.quick_menu_opened = Some(crate::ui::components::busy::anim_ms());
    }

    /// Close the on-screen keyboard without changing the text that was typed.
    pub(crate) fn close_keyboard(&mut self, cx: &mut Context<Self>) {
        cx.global::<AudioPlayer>().play_modal(false);
        self.keyboard_state = None;
        self.keyboard_edit = None;
        cx.notify();
    }

    /// The search button in the Library header: open the search modal with the on-screen keyboard.
    pub(crate) fn open_library(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() != Some(&View::Library) {
            self.refresh_library();
            self.nav.push(View::Library);
            cx.global::<AudioPlayer>().play_tab();
        }
        cx.notify();
    }

    /// Which title-bar tab the current screen belongs to (the deepest main section in the stack).
    fn active_tab(&self) -> usize {
        self.nav
            .as_slice()
            .iter()
            .rev()
            .find_map(|v| match v {
                View::Home => Some(0),
                View::Library => Some(1),
                View::Emulators => Some(2),
                View::Saves => Some(3),
                View::Settings => Some(4),
                _ => None,
            })
            .unwrap_or(0)
    }

    /// Jump straight to a main section from anywhere (title-bar tab, LT/RT, Ctrl+Tab, Alt+1..5).
    pub(crate) fn goto_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let target = match index {
            0 => View::Home,
            1 => View::Library,
            2 => View::Emulators,
            3 => View::Saves,
            _ => View::Settings,
        };
        if self.nav.len() == 1 && self.nav.current() == Some(&target) {
            return;
        }
        if self.nav.current() == Some(&target) {
            return;
        }
        self.context_menu = None;
        self.in_game_menu = None;
        self.nav.clear_to_home();
        cx.global::<AudioPlayer>().play_tab();
        match target {
            View::Library => {
                self.refresh_library();
                self.nav.push(View::Library);
            }
            View::Saves => self.open_saves(),
            View::Home => {}
            other => {
                self.nav.push(other);
            }
        }
        cx.notify();
    }

    fn cycle_tab(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = TABS.len() as isize;
        let next = (self.active_tab() as isize + delta).rem_euclid(n) as usize;
        self.goto_tab(next, cx);
    }

    pub(crate) fn open_search(&mut self, cx: &mut Context<Self>) {
        cx.global::<AudioPlayer>().play_modal(true);
        if self.nav.current() != Some(&View::Library) {
            self.refresh_library();
            self.nav.push(View::Library);
        }
        self.keyboard_state = Some(KeyboardState::default());
        self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::LibrarySearch, field: 0 });
        cx.notify();
    }

    /// Run one row of the Game Details action list.
    pub(crate) fn hub_activate(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => {
                if let Some(game) = self.current_game.clone() {
                    cx.global::<AudioPlayer>().play_launch();
                    self.launch_game(game);
                }
            }
            1 => self.hub_toggle_favorite(cx),
            2 => self.open_saves(),
            _ => self.open_detail_context_menu(cx),
        }
        cx.notify();
    }

    fn open_detail_context_menu(&mut self, cx: &mut Context<Self>) {
        let Some(ref game) = self.current_game else { return };
        if let Some(idx) = self.games.iter().position(|g| g.id == game.id) {
            self.context_menu_focus = 0;
            let pos = gpui_kit::point(px(320.0), px(340.0));
            self.context_menu = Some((idx, pos));
            cx.global::<AudioPlayer>().play_select();
            cx.notify();
        }
    }

    fn run_detail_context_item(&mut self, game: Game, item_idx: usize, cx: &mut Context<Self>) {
        self.context_menu = None;
        match item_idx {
            0 => self.fix_match_game(game, cx),
            1 => self.open_rawg_picker(game, cx),
            2 => {
                let target = std::path::Path::new(&game.rom_path);
                if let Err(e) = crate::infrastructure::saves_fs::reveal_file(target) {
                    self.notice = format!("Could not open folder: {e}");
                } else {
                    self.notice = format!("Showing {}", game.title);
                }
            }
            3 => {
                if self.current_game.as_ref().map(|g| g.id.as_str()) == Some(game.id.as_str()) {
                    self.hub_toggle_favorite(cx);
                } else if let Some(idx) = self.games.iter().position(|g| g.id == game.id) {
                    self.focused = idx;
                    self.toggle_favorite();
                }
            }
            4 => {
                self.remove_game(game, cx);
                if self.nav.current() == Some(&View::GameHub) {
                    self.nav.pop();
                }
                self.current_game = None;
            }
            _ => {}
        }
        cx.notify();
    }

    /// Favorite or unfavorite the game shown on the Game Details screen.
    pub(crate) fn hub_toggle_favorite(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.current_game.clone() else { return };
        let now_fav = !game.is_favorite;
        let saved = match self.db.lock() {
            Ok(conn) => {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo)
                    .set_favorite(&game.id, now_fav)
                    .is_ok()
            }
            Err(_) => false,
        };
        if saved {
            if let Some(g) = self.current_game.as_mut() {
                g.is_favorite = now_fav;
            }
            self.reload_games();
            self.announce(&format!(
                "{} {}",
                game.title,
                if now_fav { "added to Favorites" } else { "removed from Favorites" }
            ));
        }
        cx.notify();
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
            let text = match crate::application::CloudSyncUseCase::sync_all(&cfg, &data_dir, false) {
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
                self.launch_handle = Some(handle);
                self.launch_started = Some(crate::ui::components::busy::anim_ms());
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

    /// Route keyboard input to the field identified by `edit`.
    fn type_into_keyboard_target(&mut self, edit: KeyboardEdit, text: &str) {
        match edit.target {
            KeyboardTarget::CloudServer => {
                self.cloud_login_state.type_into_field(edit.field, text);
            }
            KeyboardTarget::CloudUsername => {
                self.cloud_login_state.type_into_field(edit.field, text);
            }
            KeyboardTarget::CloudPassword => {
                self.cloud_login_state.type_into_field(edit.field, text);
            }
            KeyboardTarget::DiscordId => {
                self.discord_state.type_text(text);
            }
            KeyboardTarget::LibrarySearch => {
                self.library_state.query.push_str(text);
                self.library_state.focused = 0;
                self.refresh_library();
            }
            KeyboardTarget::RawgQuery => {
                if let Some(ref mut p) = self.rawg_picker {
                    p.query.push_str(text);
                    p.query_dirty = true;
                }
            }
            KeyboardTarget::RawgKey => {
                self.rawg_key_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
            KeyboardTarget::GamesDbKey => {
                self.tgdb_key_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
            KeyboardTarget::RaUsername => {
                self.ra_username_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
            KeyboardTarget::RaApiKey => {
                self.ra_key_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
        }
    }

    /// Backspace into the field identified by `edit`.
    fn backspace_keyboard_target(&mut self, edit: KeyboardEdit) {
        match edit.target {
            KeyboardTarget::CloudServer | KeyboardTarget::CloudUsername | KeyboardTarget::CloudPassword => {
                self.cloud_login_state.backspace_field(edit.field);
            }
            KeyboardTarget::DiscordId => {
                self.discord_state.backspace();
            }
            KeyboardTarget::LibrarySearch => {
                self.library_state.query.pop();
                self.library_state.focused = 0;
                self.refresh_library();
            }
            KeyboardTarget::RawgQuery => {
                if let Some(ref mut p) = self.rawg_picker {
                    p.query.pop();
                    p.query_dirty = true;
                }
            }
            KeyboardTarget::RawgKey => {
                self.rawg_key_draft.pop();
            }
            KeyboardTarget::GamesDbKey => {
                self.tgdb_key_draft.pop();
            }
            KeyboardTarget::RaUsername => {
                self.ra_username_draft.pop();
            }
            KeyboardTarget::RaApiKey => {
                self.ra_key_draft.pop();
            }
        }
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

    /// Keep the Settings panel and the Quick Access cloud line in step with the stored
    /// Nano server sign-in (server address + username + saved token).
    fn update_cloud_status(&mut self) {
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
        self.update_cloud_status();
    }

    // ----- actions -------------------------------------------------------

    fn run_quick_action(&mut self, action: QuickAction, cx: &mut Context<Self>) {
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

    fn run_settings_action(&mut self, action: SettingsAction, cx: &mut Context<Self>) {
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

    fn run_rom_action(&mut self, cx: &mut Context<Self>) {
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

    /// True while a background job is using the shared progress card.
    fn progress_busy(&self) -> bool {
        self.progress.lock().map(|p| p.active).unwrap_or(false)
    }

    /// Called every frame: collect finished pickers and finished batch adds.
    /// True while something on screen moves (busy bar, dots, toast timeout). Only then
    /// does the shell repaint on its own; an idle Nano draws nothing and uses no CPU.
    fn is_animating(&self) -> bool {
        self.is_busy()
            || !self.notifications.is_empty()
            || self.page_status_fresh()
            || self.notice_is_fresh()
            || self.launch_zoom_running()
            || self.quick_menu_running()
            || self.view_fade_running()
            || crate::ui::components::motion::focus_anim_running()
    }

    /// True while the fallback status notice (`self.notice`) is still within its 6s window.
    fn notice_is_fresh(&self) -> bool {
        !self.notice.is_empty()
            && self
                .notice_seen
                .as_ref()
                .map(|(t, at)| {
                    t == &self.notice
                        && std::time::Instant::now().duration_since(*at)
                            < std::time::Duration::from_secs(6)
                })
                .unwrap_or(false)
    }

    /// True for the first 140 ms after the screen changes, while the new screen fades in.
    fn view_fade_running(&self) -> bool {
        self.view_shown_at
            .map_or(false, |s| crate::ui::components::busy::anim_ms().saturating_sub(s) < 170)
    }

    /// True during the first 160ms after the quick menu opens, while its panel slides in.
    fn quick_menu_running(&self) -> bool {
        self.quick_menu_opened
            .map_or(false, |s| crate::ui::components::busy::anim_ms().saturating_sub(s) < 160)
    }

    /// Horizontal offset of the quick menu panel: 620px off to the right, easing to 0.
    fn quick_menu_offset(&self) -> f32 {
        self.quick_menu_opened
            .map_or(0.0, |s| crate::ui::components::motion::ease_out(620.0, 0.0, s, 160))
    }

    /// True during the first 600ms after a launch, while the cover zooms in.
    fn launch_zoom_running(&self) -> bool {
        self.launch_started
            .map_or(false, |s| crate::ui::components::busy::anim_ms().saturating_sub(s) < 600)
    }

    /// Error notifications can be cleared early by pressing any controller button.
    /// They also auto-close after their TTL and close when clicked.
    fn dismiss_error_notices(&mut self) {
        self.notifications.retain(|n| n.kind != components::NotificationKind::Error);
    }

    /// Close one notification card (clicked by the mouse or touch).
    fn dismiss_notification(&mut self, id: u64) {
        self.notifications.retain(|n| n.id != id);
    }

    /// Close the fallback status toast.
    pub(crate) fn dismiss_notice(&mut self) {
        self.notice.clear();
        self.notice_seen = None;
    }

    /// Close the current screen's own status toast (clicked by the mouse or touch).
    pub(crate) fn dismiss_page_status(&mut self) {
        self.clear_current_page_status();
    }

    fn current_page_status(&self) -> String {
        match self.nav.current() {
            Some(View::Settings) => self.settings_state.status.clone(),
            Some(View::RomManager) => self.rom_manager_state.status.clone(),
            Some(View::Saves) => self.saves_state.status.clone(),
            Some(View::CloudLogin) => self.cloud_login_state.status.clone(),
            Some(View::Discord) => self.discord_state.status.clone(),
            Some(View::Emulators) => self.emulators_state.status.clone(),
            _ => String::new(),
        }
    }

    fn clear_current_page_status(&mut self) {
        match self.nav.current() {
            Some(View::Settings) => self.settings_state.status.clear(),
            Some(View::RomManager) => self.rom_manager_state.status.clear(),
            Some(View::Saves) => self.saves_state.status.clear(),
            Some(View::CloudLogin) => self.cloud_login_state.status.clear(),
            Some(View::Discord) => self.discord_state.status.clear(),
            Some(View::Emulators) => self.emulators_state.status.clear(),
            _ => {}
        }
        self.page_status_seen = None;
    }

    /// Remember when the current screen's status appeared and clear it once it has
    /// been visible for its full TTL. Clicking the toast clears it sooner.
    fn sync_page_status(&mut self, now: std::time::Instant) {
        let text = self.current_page_status();
        if text.trim().is_empty() {
            self.page_status_seen = None;
            return;
        }
        let ttl = components::notifications::ttl(components::notifications::infer_kind(&text));
        let expired = match &self.page_status_seen {
            Some((seen, at)) if seen == &text => now.duration_since(*at) >= ttl,
            _ => {
                self.page_status_seen = Some((text, now));
                false
            }
        };
        if expired {
            self.clear_current_page_status();
        }
    }

    fn page_status_fresh(&self) -> bool {
        let text = self.current_page_status();
        if text.trim().is_empty() {
            return false;
        }
        let ttl = components::notifications::ttl(components::notifications::infer_kind(&text));
        self.page_status_seen
            .as_ref()
            .map(|(seen, at)| seen == &text && at.elapsed() < ttl)
            .unwrap_or(false)
    }

    fn is_busy(&self) -> bool {
        self.syncing.load(std::sync::atomic::Ordering::Relaxed)
            || self.cloud_login_state.busy
            || self.pending_launch.is_some()
            || self.progress.lock().map(|p| p.active).unwrap_or(false)
            || ["pcsx2", "ppsspp", "azahar", "duckstation", "dolphin"]
                .iter()
                .any(|id| installer::state(id).is_busy())
            || crate::updater::is_busy()
    }

    /// Runs on a timer: collects results of background jobs and reaps a finished emulator.
    /// Returns true when the screen needs a repaint.
    fn tick_background(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = self.poll_background(cx);
        if let Some((game_id, label)) = self.ra_pending.lock().ok().and_then(|mut slot| slot.take()) {
            self.ra_progress.insert(game_id, label);
            changed = true;
        }
        // Auto-close expired notifications and screen status toasts even while idle.
        let now = std::time::Instant::now();
        let before = self.notifications.len();
        self.notifications.retain(|n| n.expires_at > now);
        if self.notifications.len() != before {
            changed = true;
        }
        let had_page_status = !self.current_page_status().trim().is_empty();
        self.sync_page_status(now);
        if had_page_status && self.current_page_status().trim().is_empty() {
            changed = true;
        }
        // The title bar clock shows minutes, so repaint once each minute turns over.
        let minute = chrono::Local::now().timestamp() / 60;
        if minute != self.clock_minute {
            self.clock_minute = minute;
            changed = true;
        }
        // Esc inside the emulator: save a state, close it and come back to Nano.
        let esc = self.launch_handle.as_mut().map(|h| h.esc_pressed()).unwrap_or(false);
        if esc {
            self.stop_emulator();
            changed = true;
        }
        let exited = self
            .launch_handle
            .as_mut()
            .map(|h| h.try_wait().is_some())
            .unwrap_or(false);
        if exited {
            self.pending_refocus = true;
            self.launch_handle = None;
            self.in_game_menu = None;
            self.finish_play_session();
            self.end_play();
            self.start_cloud_sync(2, None);
            changed = true;
        }
        if self.pending_refocus && !self.closing.load(std::sync::atomic::Ordering::SeqCst) {
            self.pending_refocus = false;
            self.focus_nano(cx);
            changed = true;
        }
        changed
    }

    /// Bring the Nano window back to the front, un-minimizing it if needed.
    fn focus_nano(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.app_window {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        cx.activate(true);
    }

    fn poll_background(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let picked = self.picked_paths.lock().ok().and_then(|mut s| s.take());
        if let Some(paths) = picked {
            changed = true;
            self.add_paths(paths);
        }
        let finished = self.job_result.lock().ok().and_then(|mut s| s.take());
        if let Some(text) = finished {
            changed = true;
            self.announce(&text);
            self.after_library_change();
        }
        let login = self.login_result.lock().ok().and_then(|mut s| s.take());
        if let Some(result) = login {
            changed = true;
            self.finish_cloud_login(result, cx);
        }
        let synced = self.sync_result.lock().ok().and_then(|mut s| s.take());
        if let Some(text) = synced {
            changed = true;
            if !text.to_lowercase().contains("fail") && !text.to_lowercase().contains("could not") {
                self.last_sync_at = Some(chrono::Utc::now().timestamp());
            }
            // Stay quiet when nothing changed, unless the user asked for the sync.
            if !text.starts_with("Saves are up to date") || self.nav.current() == Some(&View::Saves) {
                self.announce(&text);
            }
            if self.nav.current() == Some(&View::Saves) {
                self.saves_state.status = text;
                self.refresh_saves();
            }
            if let Some(game) = self.pending_launch.take() {
                self.launch_game(game);
            }
        }
        let report = self.add_report.lock().ok().and_then(|mut s| s.take());
        if let Some(report) = report {
            changed = true;
            if let Ok(mut p) = self.progress.lock() {
                p.active = false;
            }
            let text = report.summary();
            self.announce(&text);
            self.after_library_change();
            if !report.added_ids.is_empty() && self.cfg().auto_scan {
                self.fetch_metadata(report.added_ids.clone(), cx);
            }
        }
        changed
    }

    // ----- emulators -----------------------------------------------------

    fn run_emulator_action(&mut self) {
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

    fn refresh_saves(&mut self) {
        let backups = self.data_dir.join("backups");
        let cloud = self.cloud_cfg();
        let name = self.cfg().cloud.username;
        let account = if cloud.is_set() { Some(name.as_str()) } else { None };
        if let Ok(db) = self.db.lock() {
            self.saves_state.refresh(&db, &backups, account);
        }
    }

    /// Open the sign-in screen, prefilled with the current server and username.
    fn open_cloud_login(&mut self) {
        self.open_cloud_login_at(None);
    }

    /// Open the sign-in screen, optionally focusing one field (0 host, 1 username, 2 password).
    fn open_cloud_login_at(&mut self, field: Option<usize>) {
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
    fn login_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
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
    fn end_play(&mut self) {
        if let Some(flag) = self.watch_flag.take() {
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
        }
        self.presence.clear();
    }

    /// Push the saved Discord settings to the presence worker and the Settings screen.
    fn apply_discord_config(&mut self) {
        let cfg = self.cfg().discord;
        self.presence.set_client_id(&cfg.effective_id());
        self.settings_state.discord_enabled = cfg.is_on();
        self.settings_state.discord_custom_id = cfg.client_id.trim().to_string();
    }

    /// Open the Discord setup screen, prefilled with the saved settings.
    fn open_discord_setup(&mut self) {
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

    fn save_discord(&mut self, cx: &mut Context<Self>) {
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
    fn save_tgdb_key(&mut self, cx: &mut Context<Self>) {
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
    fn save_ra_username(&mut self, cx: &mut Context<Self>) {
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
    fn save_ra_key(&mut self, cx: &mut Context<Self>) {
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
    fn save_rawg_key(&mut self, cx: &mut Context<Self>) {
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
    const DISCORD_ROWS: usize = 4;

    pub(crate) fn discord_toggle(&mut self) {
        self.discord_state.enabled = !self.discord_state.enabled;
    }

    pub(crate) fn discord_open_keyboard(&mut self, cx: &mut Context<Self>) {
        self.discord_state.focused = 1;
        self.keyboard_state = Some(KeyboardState::default());
        self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::DiscordId, field: 0 });
        cx.notify();
    }

    fn discord_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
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

    fn run_save_action(&mut self, action: SaveAction, cx: &mut Context<Self>) {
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
    fn import_nanopacks(&mut self) {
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
    fn export_selected(&mut self) {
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
    fn announce(&mut self, text: &str) {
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
    fn fix_match_all(&mut self, cx: &mut Context<Self>) {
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
    fn scan_library(&mut self, cx: &mut Context<Self>) {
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
    fn fetch_metadata(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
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

    /// Scale a size by `ui_scale` (1.0 at 800p, ~1.2 at 1080p, 2.0 at 4K).
    fn spx(&self, v: f32) -> gpui_kit::Pixels {
        px(v * self.ui_scale)
    }

    /// The Library list's inner scroll position, shared with the drag-to-scroll helper.
    fn library_base(&self) -> ScrollHandle {
        self.library_scroll.0.borrow().base_handle.clone()
    }

    // ----- input ---------------------------------------------------------

    fn handle_key(&mut self, key: &str, cx: &mut Context<Self>) {
        // One place for UI sounds: every input path (controller, keyboard, on-screen keys
        // and mouse clicks that call handle_key) makes the same tone for the same action.
        // Nothing played here while the boot splash is still up or an emulator is in front.
        if self.boot_started.is_none() && self.launching.is_none() {
            let audio = cx.global::<AudioPlayer>();
            let in_quick_menu = self.nav.current() == Some(&View::QuickMenu);
            let keyboard_open = self.keyboard_state.is_some();
            match key {
                // The sounds row: switching off plays the off clip here; switching on plays
                // the on clip from set_sounds once the player is enabled.
                "enter" if in_quick_menu
                    && matches!(self.quick_menu_state.activate(), Some(QuickAction::ToggleSounds)) =>
                {
                    if self.cfg().ui_sounds {
                        audio.play_toggle(false);
                    }
                }
                "enter" if keyboard_open => audio.play_typing(),
                "enter" => audio.play_select(),
                "escape" | "menu" | "tab" if keyboard_open => {} // the keyboard branch closes with its own clip
                "escape" | "menu" | "tab" if in_quick_menu => audio.play_side_menu(false),
                "menu" | "tab" if self.nav.current() == Some(&View::Home) => {} // open_quick_menu plays the slide-in clip itself
                "escape" | "menu" => audio.play_back(),
                "guide" => audio.play_modal(!self.show_guide),
                "up" | "down" | "left" | "right" => audio.play_navigate(),
                "lb" | "rb" | "pageup" | "pagedown" => audio.play_tab(),
                _ => {}
            }
        }
        // While a game runs, Guide opens the in-game menu over it.
        if self.launch_handle.is_some() {
            if key == "guide" {
                if self.in_game_menu.is_some() {
                    self.resume_game(cx);
                } else {
                    self.open_game_menu(cx);
                }
                return;
            }
            if let Some(index) = self.in_game_menu {
                let last = components::game_menu::ROWS.len() - 1;
                match key {
                    "up" => self.in_game_menu = Some(index.saturating_sub(1)),
                    "down" => self.in_game_menu = Some((index + 1).min(last)),
                    "escape" => self.resume_game(cx),
                    "enter" => match index {
                        0 => self.resume_game(cx),
                        1 => self.sync_from_game_menu(cx),
                        _ => self.quit_from_game_menu(cx),
                    },
                    _ => {}
                }
                cx.notify();
                return;
            }
        }
        // Guide button toggles the controller legend from anywhere.
        if key == "guide" {
            self.show_guide = !self.show_guide;
            cx.notify();
            return;
        }
        if self.show_guide {
            if matches!(key, "escape" | "enter") {
                self.show_guide = false;
                cx.notify();
            }
            return;
        }
        // Dismiss the boot splash on any input.
        if self.boot_started.is_some() {
            self.boot_started = None;
            cx.notify();
            return;
        }
        // When the on-screen keyboard is active, route all input to it.
        if let Some(ref mut kb) = self.keyboard_state {
            match key {
                "up" | "down" | "left" | "right" => {
                    kb.move_focus(match key {
                        "up" => MoveDir::Up,
                        "down" => MoveDir::Down,
                        "left" => MoveDir::Left,
                        _ => MoveDir::Right,
                    });
                }
                "enter" => {
                    if let Some(action) = kb.activate() {
                        match action {
                            KeyboardAction::Done => {
                                cx.global::<AudioPlayer>().play_modal(false);
                                let was_rawg = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RawgQuery)
                                );
                                let was_key = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RawgKey)
                                );
                                let was_tgdb = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::GamesDbKey)
                                );
                                let was_ra_user = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RaUsername)
                                );
                                let was_ra_key = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RaApiKey)
                                );
                                self.keyboard_state = None;
                                self.keyboard_edit = None;
                                if was_key {
                                    self.save_rawg_key(cx);
                                }
                                if was_tgdb {
                                    self.save_tgdb_key(cx);
                                }
                                if was_ra_user {
                                    self.save_ra_username(cx);
                                }
                                if was_ra_key {
                                    self.save_ra_key(cx);
                                }
                                if was_rawg {
                                    if let Some(q) = self.rawg_picker.as_ref().map(|p| p.query.clone()) {
                                        self.run_rawg_search(q, cx);
                                    }
                                }
                            }
                            KeyboardAction::Backspace => {
                                if let Some(edit) = self.keyboard_edit {
                                    self.backspace_keyboard_target(edit);
                                    cx.notify();
                                }
                            }
                            KeyboardAction::ShiftToggled => {}
                            KeyboardAction::Typed(ch) => {
                                if let Some(edit) = self.keyboard_edit {
                                    self.type_into_keyboard_target(edit, &ch.to_string());
                                    cx.notify();
                                }
                            }
                        }
                    }
                }
                "escape" | "menu" => {
                    self.keyboard_state = None;
                    self.keyboard_edit = None;
                    cx.global::<AudioPlayer>().play_modal(false);
                }
                _ => return,
            }
            cx.notify();
            return;
        }
        // Gamepad/controller navigation for the RAWG picker modal when the OSK is closed.
        if self.rawg_picker.is_some() && self.keyboard_state.is_none() {
            match key {
                "up" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = p.focused.saturating_sub(1);
                        }
                    }
                }
                "down" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = (p.focused + 1).min(p.results.len() - 1);
                        }
                    }
                }
                "x" => self.open_rawg_query_keyboard(cx),
                "enter" => {
                    let action = self.rawg_picker.as_ref().map(|p| {
                        if p.query_dirty || p.results.is_empty() {
                            (Some(p.query.clone()), None)
                        } else if !p.loading {
                            (None, p.results.get(p.focused).cloned().map(|h| (p.game.clone(), h)))
                        } else {
                            (None, None)
                        }
                    });
                    if let Some((Some(q), _)) = action {
                        self.run_rawg_search(q, cx);
                    } else if let Some((_, Some((target, match_game)))) = action {
                        self.apply_rawg_match(target, match_game, cx);
                    }
                }
                "escape" | "menu" => self.rawg_picker = None,
                _ => return,
            }
            cx.notify();
            return;
        }
        // Game options menu (card menu or Game Hub "More"): the D-pad, stick and keyboard move
        // inside it, A / Enter runs the highlighted entry, B / Esc / Menu closes it.
        if let Some((idx, _)) = self.context_menu {
            let in_hub = self.nav.current() == Some(&View::GameHub) && self.current_game.is_some();
            let menu_count = if in_hub {
                crate::ui::views::game_detail::HUB_CONTEXT_ITEMS.len()
            } else {
                5
            };
            match key {
                "up" => {
                    self.context_menu_focus = if self.context_menu_focus == 0 {
                        menu_count - 1
                    } else {
                        self.context_menu_focus - 1
                    };
                }
                "down" => {
                    self.context_menu_focus = (self.context_menu_focus + 1) % menu_count;
                }
                "enter" => {
                    let focus = self.context_menu_focus;
                    if in_hub {
                        if let Some(game) = self.current_game.clone() {
                            self.run_detail_context_item(game, focus, cx);
                        } else {
                            self.context_menu = None;
                        }
                    } else {
                        self.activate_card_menu_item(idx, focus, cx);
                    }
                }
                "escape" | "menu" => self.context_menu = None,
                // Anything else is ignored while the menu is open, so a stray button never
                // acts on the screen behind it.
                _ => {}
            }
            cx.notify();
            return;
        }
        match key {
            "tab_prev" => {
                self.cycle_tab(-1, cx);
                return;
            }
            "tab_next" => {
                self.cycle_tab(1, cx);
                return;
            }
            _ => {}
        }

        match self.nav.current() {
            Some(View::Home) => match key {
                "right" => {
                    self.move_home_focus(MoveDir::Right, cx);
                }
                "left" => {
                    self.move_home_focus(MoveDir::Left, cx);
                }
                "rb" | "pagedown" => self.set_ribbon(self.ribbon + 1),
                "lb" | "pageup" => self.set_ribbon(self.ribbon + RIBBONS.len() - 1),
                "enter" => {
                    if self.focused >= self.games.len() {
                        if self.focused == self.games.len() {
                            self.open_library(cx);
                        } else {
                            self.pick_games(false);
                            cx.notify();
                        }
                    } else if let Some(game) = self.games.get(self.focused).cloned() {
                        self.launch_game_hub(game, cx);
                    }
                }
                "x" => self.open_library(cx),
                "y" | "f" => self.toggle_favorite(),
                "select" | "c" => {
                    if !self.games.is_empty() {
                        self.context_menu_focus = 0;
                        let pos = gpui_kit::point(px((self.win_w * 0.5 - 120.0).max(24.0)), px(180.0));
                        self.open_card_menu(self.focused, pos, cx);
                    }
                }
                "menu" | "tab" => self.open_quick_menu(cx),
                _ => return,
            },
            Some(View::QuickMenu) => match key {
                "up" | "left" => self.quick_menu_state.move_focus(-1),
                "down" | "right" => self.quick_menu_state.move_focus(1),
                "enter" => {
                    if let Some(action) = self.quick_menu_state.activate() {
                        self.run_quick_action(action, cx);
                    }
                }
                "escape" | "menu" | "tab" => self.nav.clear_to_home(),
                _ => return,
            },
            Some(View::GameHub) => match key {
                "escape" | "menu" => {
                    self.nav.pop();
                    self.current_game = None;
                }
                "up" => self.hub_focus = self.hub_focus.saturating_sub(1),
                "down" => {
                    self.hub_focus = (self.hub_focus + 1).min(crate::ui::views::game_detail::HUB_ACTIONS - 1)
                }
                "enter" => self.hub_activate(self.hub_focus, cx),
                _ => return,
            },
            Some(View::Library) => match key {
                "up" => self.library_state.step(0, -1, self.library_cols),
                "down" => self.library_state.step(0, 1, self.library_cols),
                "left" => self.library_state.step(-1, 0, self.library_cols),
                "right" => self.library_state.step(1, 0, self.library_cols),
                "lb" | "pageup" => {
                    let i = self.library_state.filter_index();
                    self.library_state.set_filter_index(i + 5);
                    self.refresh_library();
                }
                "rb" | "pagedown" => {
                    let i = self.library_state.filter_index();
                    self.library_state.set_filter_index(i + 1);
                    self.refresh_library();
                }
                "y" => {
                    self.library_state.next_sort();
                    self.refresh_library();
                }
                "x" | "f" => self.open_search(cx),
                "enter" => {
                    if let Some(game) = self.library_state.games.get(self.library_state.focused).cloned()
                    {
                        self.launch_game_hub(game, cx);
                    }
                }
                "escape" | "menu" => {
                    self.nav.pop();
                }
                _ => return,
            },
            Some(View::Settings) => match key {
                "up" | "down" => {
                    if self.settings_state.in_category {
                        self.settings_state.move_option_focus(if key == "up" { -1 } else { 1 });
                    } else {
                        self.settings_state.move_category_focus(if key == "up" { -1 } else { 1 });
                    }
                }
                "left" => {
                    if self.settings_state.in_category {
                        self.settings_state.in_category = false;
                    }
                }
                "right" => {
                    if !self.settings_state.in_category {
                        self.settings_state.in_category = true;
                        self.settings_state.option_focused = 0;
                    }
                }
                "enter" => {
                    if self.settings_state.in_category {
                        if let Some(action) = self.settings_state.activate_option() {
                            self.run_settings_action(action, cx);
                        }
                    } else {
                        self.settings_state.in_category = true;
                        self.settings_state.option_focused = 0;
                    }
                }
                "escape" | "menu" => {
                    if self.settings_state.in_category {
                        self.settings_state.in_category = false;
                    } else {
                        let _ = self.nav.pop();
                    }
                }
                _ => return,
            },
            Some(View::Emulators) => {
                let cols = crate::ui::views::emulators::grid_cols(self.win_w);
                match key {
                    "up" => self.emulators_state.move_focus(0, -1, cols),
                    "down" => self.emulators_state.move_focus(0, 1, cols),
                    "left" => self.emulators_state.move_focus(-1, 0, cols),
                    "right" => self.emulators_state.move_focus(1, 0, cols),
                    "enter" => self.run_emulator_action(),
                    "escape" | "menu" => {
                        if self.emulators_state.menu.is_some() {
                            self.emulators_state.menu = None;
                        } else {
                            let _ = self.nav.pop();
                        }
                    }
                    _ => return,
                }
            }
            Some(View::CloudLogin) => match key {
                "up" => self.cloud_login_state.move_focus(-1),
                "down" | "tab" => self.cloud_login_state.move_focus(1),
                "y" if self.cloud_login_state.focused == 2 => {
                    self.cloud_login_state.reveal_password =
                        !self.cloud_login_state.reveal_password;
                }
                "x" if self.cloud_login_state.focused < 3 => {
                    let target = match self.cloud_login_state.focused {
                        0 => KeyboardTarget::CloudServer,
                        1 => KeyboardTarget::CloudUsername,
                        _ => KeyboardTarget::CloudPassword,
                    };
                    self.keyboard_state = Some(KeyboardState::default());
                    self.keyboard_edit = Some(KeyboardEdit {
                        target,
                        field: self.cloud_login_state.focused,
                    });
                }
                "enter" | "start" => match self.cloud_login_state.focused {
                    0..=1 => self.cloud_login_state.move_focus(1),
                    2 | 3 => {
                        self.cloud_login_state.focused = 3;
                        self.submit_cloud_login(cx);
                    }
                    _ => { let _ = self.nav.pop(); }
                },
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            Some(View::Discord) => match key {
                "up" => {
                    self.discord_state.focused =
                        (self.discord_state.focused + Self::DISCORD_ROWS - 1) % Self::DISCORD_ROWS
                }
                "down" | "tab" => {
                    self.discord_state.focused = (self.discord_state.focused + 1) % Self::DISCORD_ROWS
                }
                "x" if self.discord_state.focused == 1 => self.discord_open_keyboard(cx),
                "enter" => match self.discord_state.focused {
                    0 => self.discord_toggle(),
                    1 => self.discord_open_keyboard(cx),
                    3 => { let _ = self.nav.pop(); }
                    _ => self.save_discord(cx),
                },
                "start" => self.save_discord(cx),
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            Some(View::Saves) => {
                if let Some(menu) = self.saves_state.menu.clone() {
                    // The save options popup is open: move inside it, Enter runs the entry.
                    let n = self.saves_state.menu_entries(menu.card).len() as isize;
                    match key {
                        "up" | "left" if n > 0 => {
                            if let Some(m) = self.saves_state.menu.as_mut() {
                                m.focused = (menu.focused as isize - 1).rem_euclid(n) as usize;
                            }
                        }
                        "down" | "right" if n > 0 => {
                            if let Some(m) = self.saves_state.menu.as_mut() {
                                m.focused = (menu.focused as isize + 1).rem_euclid(n) as usize;
                            }
                        }
                        "enter" => self.save_menu_click(menu.focused, cx),
                        "escape" | "menu" => self.close_save_menu(cx),
                        _ => return,
                    }
                } else {
                    let cols = if self.win_w >= crate::ui::views::saves::SAVES_TWO_COLUMN_W { 2 } else { 1 };
                    match key {
                        "up" => self.saves_state.move_focus(0, -1, cols),
                        "down" => self.saves_state.move_focus(0, 1, cols),
                        "left" => self.saves_state.move_focus(-1, 0, cols),
                        "right" => self.saves_state.move_focus(1, 0, cols),
                        // A, Enter, or Y open what you can do; B / Menu go back.
                        "enter" | "y" => {
                            let card = self.saves_state.focused;
                            self.open_save_menu(card, None, cx);
                        }
                        "escape" | "menu" => { let _ = self.nav.pop(); }
                        _ => return,
                    }
                }
            }
            Some(View::RomManager) => match key {
                "up" => self.rom_manager_state.move_vertical(-1),
                "down" => self.rom_manager_state.move_vertical(1),
                "left" => self.rom_manager_state.focus_games(),
                "right" => self.rom_manager_state.focus_actions(),
                "lb" => self.rom_manager_state.cycle_filter(-1),
                "rb" => self.rom_manager_state.cycle_filter(1),
                "enter" => self.run_rom_action(cx),
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            Some(View::FileBrowser) => match key {
                "up" | "left" => self.file_browser_state.move_focus(-1),
                "down" | "right" => self.file_browser_state.move_focus(1),
                "enter" => self.file_browser_pick(cx),
                "start" => self.file_browser_add(cx),
                "x" => self.file_browser_state.select_all_games(),
                "y" => self.file_browser_state.toggle_select(),
                "backspace" => {
                    if !self.file_browser_state.go_up() {
                        let _ = self.nav.pop();
                    }
                }
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            None => return,
        }
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Dismiss the boot splash on any input.
        if self.boot_started.is_some() {
            self.boot_started = None;
            cx.notify();
            return;
        }
        let key = ev.keystroke.key.as_str();
        if self.launching.is_some() {
            if key == "escape" {
                self.stop_emulator();
                cx.notify();
            }
            return;
        }
        // Section shortcuts: Ctrl+Tab / Ctrl+Shift+Tab cycle, Alt+1..5 jump.
        if self.rawg_picker.is_none() && self.keyboard_state.is_none() && self.context_menu.is_none() {
            let m = &ev.keystroke.modifiers;
            if m.control && key == "tab" {
                self.cycle_tab(if m.shift { -1 } else { 1 }, cx);
                return;
            }
            if m.alt {
                if let Some(d) = key.chars().next().and_then(|ch| ch.to_digit(10)) {
                    if key.len() == 1 && (1..=TABS.len() as u32).contains(&d) {
                        self.goto_tab(d as usize - 1, cx);
                        return;
                    }
                }
            }
        }
        // When the RAWG picker modal is open (and the on-screen keyboard is not), route navigation to it.
        if self.rawg_picker.is_some() && self.keyboard_state.is_none() {
            let m = &ev.keystroke.modifiers;
            match key {
                "up" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = p.focused.saturating_sub(1);
                        }
                    }
                    cx.notify();
                }
                "down" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = (p.focused + 1).min(p.results.len() - 1);
                        }
                    }
                    cx.notify();
                }
                "backspace" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        p.query.pop();
                        p.query_dirty = true;
                    }
                    cx.notify();
                }
                "delete" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        p.query.clear();
                        p.query_dirty = true;
                    }
                    cx.notify();
                }
                "v" if m.control || m.platform => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        if let Some(p) = self.rawg_picker.as_mut() {
                            p.query.push_str(&text);
                            p.query_dirty = true;
                        }
                        cx.notify();
                    }
                }
                "enter" => {
                    let action = self.rawg_picker.as_ref().map(|p| {
                        if p.query_dirty || p.results.is_empty() {
                            (Some(p.query.clone()), None)
                        } else if !p.loading {
                            (None, p.results.get(p.focused).cloned().map(|h| (p.game.clone(), h)))
                        } else {
                            (None, None)
                        }
                    });
                    if let Some((Some(q), _)) = action {
                        self.run_rawg_search(q, cx);
                    } else if let Some((_, Some((target, match_game)))) = action {
                        self.apply_rawg_match(target, match_game, cx);
                    }
                }
                "escape" | "menu" => {
                    self.rawg_picker = None;
                    cx.notify();
                }
                _ => {
                    if !(m.control || m.platform || m.alt) {
                        if let Some(text) = ev.keystroke.key_char.clone().filter(|t| !t.is_empty()) {
                            if let Some(p) = self.rawg_picker.as_mut() {
                                p.query.push_str(&text);
                                p.query_dirty = true;
                            }
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }
        // When the on-screen keyboard is active, route all input to it.
        if self.keyboard_state.is_some() {
            // A physical keyboard types and deletes directly into the active field.
            if let Some(edit) = self.keyboard_edit {
                let m = &ev.keystroke.modifiers;
                match key {
                    "backspace" => {
                        self.backspace_keyboard_target(edit);
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::LibrarySearch => {
                        self.library_state.query.clear();
                        self.library_state.focused = 0;
                        self.refresh_library();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RawgKey => {
                        self.rawg_key_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::GamesDbKey => {
                        self.tgdb_key_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RaUsername => {
                        self.ra_username_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RaApiKey => {
                        self.ra_key_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RawgQuery => {
                        if let Some(ref mut p) = self.rawg_picker {
                            p.query.clear();
                            p.query_dirty = true;
                        }
                        cx.notify();
                        return;
                    }
                    "v" if m.control || m.platform => {
                        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                            self.type_into_keyboard_target(edit, &text);
                            cx.notify();
                        }
                        return;
                    }
                    "up" | "down" | "left" | "right" | "enter" | "escape" | "menu" | "tab" => {}
                    _ => {
                        if !(m.control || m.platform || m.alt) {
                            if let Some(text) = ev.keystroke.key_char.clone().filter(|t| !t.is_empty()) {
                                self.type_into_keyboard_target(edit, &text);
                                cx.notify();
                                return;
                            }
                        }
                    }
                }
            }
            self.handle_key(key, cx);
            return;
        }
        if self.nav.current() == Some(&View::CloudLogin) {
            self.login_key(ev, cx);
            return;
        }
        if self.nav.current() == Some(&View::Discord) {
            self.discord_key(ev, cx);
            return;
        }
        self.handle_key(key, cx);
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

    /// Right click on a game card: focus it and open its menu.
    pub(crate) fn open_card_menu(
        &mut self,
        index: usize,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.focused = index;
        self.home_focus.set_focused(index);
        self.context_menu = Some((index, position));
        cx.notify();
    }

    /// Back one screen in the navigation stack (Back buttons).
    pub(crate) fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() == Some(&View::QuickMenu) {
            cx.global::<AudioPlayer>().play_side_menu(false);
        } else {
            cx.global::<AudioPlayer>().play_back();
        }
        let _ = self.nav.pop();
        cx.notify();
    }

    /// Back to the home screen (closing QuickMenu or explicit Home actions).
    pub(crate) fn go_home(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() == Some(&View::QuickMenu) {
            cx.global::<AudioPlayer>().play_side_menu(false);
        } else {
            cx.global::<AudioPlayer>().play_back();
        }
        self.nav.clear_to_home();
        cx.notify();
    }

    /// Click on a cover tile: focus it, or open Game Hub if it already has focus.
    pub(crate) fn tile_clicked(&mut self, index: usize, cx: &mut Context<Self>) {
        if components::swipe::click_is_guarded(self.drag_ended) {
            return;
        }
        if self.focused == index {
            if let Some(game) = self.games.get(index).cloned() {
                self.launch_game_hub(game, cx);
            }
        } else {
            self.focused = index;
            self.home_focus.set_focused(index);
        }
        cx.notify();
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

    /// Click a file browser row: focus it, then open a folder or tick a game file.
    pub(crate) fn file_browser_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.file_browser_state.focused = index;
        self.file_browser_pick(cx);
    }

    fn file_browser_pick(&mut self, cx: &mut Context<Self>) {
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

    /// Click an on-screen keyboard key: focus it and press it.
    pub(crate) fn keyboard_click(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(kb) = self.keyboard_state.as_mut() else { return };
        if index >= kb.key_count() {
            return;
        }
        kb.focused = index;
        self.handle_key("enter", cx);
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

    /// Guide pressed during play: bring Nano forward and show the menu on Resume.
    fn open_game_menu(&mut self, cx: &mut Context<Self>) {
        self.in_game_menu = Some(0);
        self.game_menu_status.clear();
        self.show_guide = false;
        if let Some(handle) = self.app_window {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        cx.activate(true);
    }

    /// Close the menu and minimize Nano so the running emulator is visible again.
    fn resume_game(&mut self, cx: &mut Context<Self>) {
        self.in_game_menu = None;
        if let Some(handle) = self.app_window {
            let _ = handle.update(cx, |_, window, _| window.minimize_window());
        }
    }

    fn sync_from_game_menu(&mut self, cx: &mut Context<Self>) {
        if !self.cloud_cfg().is_set() {
            self.game_menu_status = "Cloud saves are not set up yet.".to_string();
            return;
        }
        self.game_menu_status = "Syncing saves...".to_string();
        self.start_cloud_sync(0, None);
        cx.notify();
    }

    fn quit_from_game_menu(&mut self, cx: &mut Context<Self>) {
        self.in_game_menu = None;
        self.stop_emulator_without_reopen();
        cx.notify();
    }

    fn stop_emulator_inner(&mut self, reopen_nano: bool) {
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
        self.start_cloud_sync(3, None);
    }

    fn stop_emulator_without_reopen(&mut self) {
        self.stop_emulator_inner(false);
    }

    /// Stop the running emulator and return to the shell (same as the exit chord).
    pub(crate) fn stop_emulator(&mut self) {
        self.stop_emulator_inner(true);
    }

    /// The game just stopped: add the session length to its play time, stamp the exit
    /// time as "last played", and refresh every list so Home, Library and Game Details
    /// show the new numbers immediately. A session shorter than one second adds nothing.
    fn finish_play_session(&mut self) {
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

impl NanoShell {
    fn activate_card_menu_item(&mut self, index: usize, item_idx: usize, cx: &mut Context<Self>) {
        self.context_menu = None;
        match item_idx {
            0 => {
                if let Some(game) = self.games.get(index).cloned() {
                    self.fix_match_game(game, cx);
                }
            }
            1 => {
                if let Some(game) = self.games.get(index).cloned() {
                    self.open_rawg_picker(game, cx);
                }
            }
            2 => {
                cx.global::<AudioPlayer>().play_select();
                self.focused = index;
                if let Some(game) = self.games.get(index).cloned() {
                    self.launch_game_hub(game, cx);
                }
            }
            3 => {
                if let Some(game) = self.games.get(index).cloned() {
                    self.remove_game(game, cx);
                }
            }
            4 => {
                self.focused = index;
                self.toggle_favorite();
            }
            _ => {}
        }
        cx.notify();
    }

    /// Search RAWG for a specific game so the user can pick the right entry manually.
    fn open_rawg_picker(&mut self, game: crate::core::models::Game, cx: &mut Context<Self>) {
        let client = cx.global::<RawgClient>().clone();
        if !client.has_key() {
            self.announce("Add a TheGamesDB or RAWG key in Settings → Library");
            cx.notify();
            return;
        }
        let query = game.title.clone();
        self.rawg_picker = Some(RawgPickerState {
            game: game.clone(),
            query: query.clone(),
            query_dirty: false,
            search_seq: 0,
            results: Vec::new(),
            thumbs: std::collections::HashMap::new(),
            focused: 0,
            loading: true,
            status: format!("Searching RAWG for \"{}\"...", query),
        });
        cx.notify();
        self.run_rawg_search(query, cx);
    }

    fn run_rawg_search(&mut self, raw_query: String, cx: &mut Context<Self>) {
        let query = raw_query.trim().to_string();
        if query.is_empty() {
            if let Some(picker) = self.rawg_picker.as_mut() {
                picker.loading = false;
                picker.status = "Enter a search query first".to_string();
            }
            cx.notify();
            return;
        }

        let client = cx.global::<RawgClient>().clone();
        if !client.has_key() {
            self.announce("Add a TheGamesDB or RAWG key in Settings → Library");
            cx.notify();
            return;
        }

        let platform_id: Option<u32> = self
            .rawg_picker
            .as_ref()
            .map(|p| p.game.platform.to_ascii_lowercase())
            .and_then(|plat| match plat.as_str() {
                "ps2" => Some(8),
                "ps1" | "psx" => Some(10),
                "psp" => Some(38),
                "gc" | "gamecube" => Some(2),
                "3ds" => Some(37),
                _ => None,
            });

        let seq = if let Some(picker) = self.rawg_picker.as_mut() {
            picker.query = query.clone();
            picker.query_dirty = false;
            picker.search_seq = picker.search_seq.wrapping_add(1);
            picker.loading = true;
            picker.focused = 0;
            picker.status = format!("Searching RAWG for \"{}\"...", query);
            picker.search_seq
        } else {
            return;
        };
        cx.notify();

        let search_query = query.clone();
        let cache_dir = self.data_dir.join("cache").join("media");
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let mut client = client;
                let res = client.search_games(&search_query, platform_id).await;
                let hits_for_thumbs: Vec<(i32, crate::rom::rawg::RawgImage)> = match &res {
                    Ok(list) => list
                        .iter()
                        .filter_map(|g| {
                            g.cover
                                .clone()
                                .or_else(|| g.banner.clone())
                                .map(|img| (g.id, img))
                        })
                        .collect(),
                    Err(_) => Vec::new(),
                };
                let _ = this.update(&mut app, |this, cx| {
                    if let Some(picker) = this.rawg_picker.as_mut() {
                        if picker.search_seq != seq {
                            return;
                        }
                        picker.loading = false;
                        picker.focused = 0;
                        picker.thumbs.clear();
                        match res {
                            Ok(list) if list.is_empty() => {
                                picker.results.clear();
                                picker.status = format!("No RAWG results found for \"{query}\"");
                            }
                            Ok(list) => {
                                picker.status = format!(
                                    "{} result(s) for \"{query}\" — Click or Enter to apply, or edit query above",
                                    list.len()
                                );
                                picker.results = list;
                            }
                            Err(e) => {
                                picker.results.clear();
                                picker.status = format!("RAWG search error: {e}");
                            }
                        }
                    }
                    cx.notify();
                });

                for (rawg_id, img) in hits_for_thumbs {
                    if let Some(path) =
                        crate::rom::rawg::download_preview_thumb(&img, rawg_id, &cache_dir).await
                    {
                        let still_valid = this
                            .update(&mut app, |this, cx| {
                                let Some(picker) = this.rawg_picker.as_mut() else {
                                    return false;
                                };
                                if picker.search_seq != seq {
                                    return false;
                                }
                                picker.thumbs.insert(rawg_id, path);
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !still_valid {
                            break;
                        }
                    }
                }
            }
        })
        .detach();
    }

    fn open_rawg_query_keyboard(&mut self, cx: &mut Context<Self>) {
        let current_query = self
            .rawg_picker
            .as_ref()
            .map(|p| p.query.clone())
            .unwrap_or_default();
        cx.global::<AudioPlayer>().play_modal(true);
        let mut kb = KeyboardState::default();
        kb.text = current_query;
        self.keyboard_state = Some(kb);
        self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::RawgQuery, field: 0 });
        cx.notify();
    }

    /// Apply the user-selected RAWG entry to the target game and download its cover if available.
    fn apply_rawg_match(
        &mut self,
        target: crate::core::models::Game,
        chosen: crate::rom::rawg::RawgGame,
        cx: &mut Context<Self>,
    ) {
        self.rawg_picker = None;
        self.announce(&format!("Applying \"{}\" to {}...", chosen.title, target.title));
        cx.notify();

        let db = self.db.clone();
        let cache_dir = self.data_dir.join("cache").join("media");
        let game_id = target.id.clone();

        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let mut cover_path: Option<String> = None;
                let mut backdrop_path: Option<String> = None;
                let mut cover_note: Option<String> = None;
                if let Some(ref img) = chosen.cover {
                    match crate::rom::rawg::download_cover_art(img, &game_id, &cache_dir).await {
                        Ok(path) => cover_path = Some(path.to_string_lossy().into_owned()),
                        Err(e) => cover_note = Some(format!("cover download failed: {e}")),
                    }
                } else {
                    cover_note = Some("no artwork URL on the match".to_string());
                }
                if let Some(ref b_img) = chosen.banner {
                    if let Ok(path) = crate::rom::rawg::download_banner_art(b_img, &game_id, &cache_dir).await {
                        backdrop_path = Some(path.to_string_lossy().into_owned());
                    }
                }
                // The old banner belongs to the previous match: drop it when there is no new one.
                if backdrop_path.is_none() {
                    crate::rom::rawg::remove_old_art(&cache_dir.join(&game_id), "banner", None);
                }

                let genres_str = chosen.genres.as_ref().map(|gs| {
                    gs.iter()
                        .map(|g| g.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                });
                let year = chosen.release_year();
                let rating = chosen.rating;
                let summary = chosen.summary.clone();
                let new_title = chosen.title.clone();

                let save_res = app
                    .background_executor()
                    .spawn(async move {
                        let conn = db.lock().map_err(|e| e.to_string())?;
                        let meta = crate::domain::ports::MetadataUpdate {
                            title: new_title,
                            summary,
                            genres_json: genres_str,
                            release_year: year,
                            rating,
                            cover_path,
                            backdrop_path,
                        };
                        let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                        crate::application::LibraryUseCase::new(&repo)
                            .update_metadata(&game_id, &meta)
                    })
                    .await;

                let msg = match save_res {
                    Ok(()) => match cover_note {
                        None => format!("Updated \"{}\" with RAWG match \"{}\"", target.title, chosen.title),
                        Some(n) => format!("Updated \"{}\" ({n})", chosen.title),
                    },
                    Err(e) => format!("Failed saving RAWG match: {e}"),
                };

                let _ = this.update(&mut app, |this, cx| {
                    this.announce(&msg);
                    this.after_library_change();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn rawg_picker_view(
        &mut self,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(picker) = self.rawg_picker.as_ref() else {
            return div().into_any_element();
        };

        let mut rows = div()
            .id("rawg-picker-rows")
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .max_h(px(360.))
            .overflow_y_scroll();
        if picker.loading {
            rows = rows.child(
                div()
                    .p_4()
                    .text_color(hex(&c.text_secondary))
                    .child(gpui_kit::SharedString::from(picker.status.clone())),
            );
        } else if picker.results.is_empty() {
            rows = rows.child(
                div()
                    .p_4()
                    .text_color(hex(&c.text_secondary))
                    .child(gpui_kit::SharedString::from(picker.status.clone())),
            );
        } else {
            let focused_idx = picker.focused.min(picker.results.len() - 1);
            for (i, hit) in picker.results.iter().enumerate() {
                let selected = i == focused_idx;
                let meta_year = hit
                    .release_year()
                    .map(|y| y.to_string())
                    .unwrap_or_else(|| "—".to_string());
                let meta_genres = hit
                    .genres
                    .as_ref()
                    .map(|gs| gs.iter().take(2).map(|g| g.name.as_str()).collect::<Vec<_>>().join(", "))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Genre unknown".to_string());
                let meta_rating = hit
                    .rating
                    .map(|r| format!("{:.0}%", r))
                    .unwrap_or_else(|| "—".to_string());
                let sub = format!("{meta_year}  ·  {meta_genres}  ·  {meta_rating}");

                let row_bg = if selected {
                    hex(&c.accent_primary)
                } else {
                    hex(&c.bg_surface)
                };
                let row_fg = if selected {
                    hex(&c.on_fill(&c.accent_primary))
                } else {
                    hex(&c.text_primary)
                };
                let sub_fg = if selected {
                    hex(&c.on_fill(&c.accent_primary))
                } else {
                    hex(&c.text_secondary)
                };

                let target_game = picker.game.clone();
                let chosen_hit = hit.clone();
                let thumb_path = picker
                    .thumbs
                    .get(&hit.id)
                    .filter(|p| p.is_file())
                    .cloned();
                let fallback_monogram = crate::ui::components::game_card::monogram(&hit.title);
                let thumb_cell = div()
                    .w(px(72.))
                    .h(px(48.))
                    .flex_none()
                    .rounded(px(10.))
                    .overflow_hidden()
                    .bg(hex(&c.bg_elevated))
                    .border_1()
                    .border_color(if selected {
                        hex(&c.focus_ring)
                    } else {
                        hex(&c.line())
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(match thumb_path {
                        Some(path) => img(path)
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover)
                            .into_any_element(),
                        None => div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(&c.text_muted))
                            .child(gpui_kit::SharedString::from(fallback_monogram))
                            .into_any_element(),
                    });

                rows = rows.child(
                    div()
                        .id(("rawg-hit", i))
                        .px_4()
                        .py_3()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .bg(row_bg)
                        .border_1()
                        .border_color(if selected { hex(&c.focus_ring) } else { hex(&c.line()) })
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(thumb_cell)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(row_fg)
                                        .child(gpui_kit::SharedString::from(hit.title.clone())),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(sub_fg)
                                        .child(gpui_kit::SharedString::from(sub)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(row_fg)
                                .child(if selected { "Select" } else { "Apply" }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.apply_rawg_match(target_game.clone(), chosen_hit.clone(), cx);
                        })),
                );
            }
        }

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .id("rawg-picker-backdrop")
                    .occlude()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(hex("#00000099"))
                    .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.rawg_picker = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("rawg-picker-card")
                    .occlude()
                    .relative()
                    .w_full()
                    .max_w(px(640.))
                    .p_5()
                    .rounded(px(10.))
                    .bg(hex(&c.bg_elevated))
                    .border_2()
                    .border_color(hex(&c.line()))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child(gpui_kit::SharedString::from(format!(
                                        "Choose RAWG metadata — {}",
                                        picker.game.title
                                    ))),
                            )
                            .child(
                                div()
                                    .id("rawg-picker-close")
                                    .px_3()
                                    .py_1()
                                    .rounded(px(10.))
                                    .cursor_pointer()
                                    .bg(hex(&c.bg_surface))
                                    .border_1()
                                    .border_color(hex(&c.line()))
                                    .text_xs()
                                    .text_color(hex(&c.text_secondary))
                                    .child("Cancel (B)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.rawg_picker = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("rawg-query-box")
                                    .flex_1()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .bg(hex(&c.bg_surface))
                                    .border_1()
                                    .border_color(hex(&c.focus_ring))
                                    .text_sm()
                                    .text_color(hex(&c.text_primary))
                                    .child(gpui_kit::SharedString::from(if picker.query.is_empty() {
                                        "Type or click to enter search query...".to_string()
                                    } else {
                                        picker.query.clone()
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_rawg_query_keyboard(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("rawg-query-edit")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .bg(hex(&c.bg_surface))
                                    .border_1()
                                    .border_color(hex(&c.line()))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child("Edit Query")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_rawg_query_keyboard(cx);
                                    })),
                            )
                            .child({
                                let q = picker.query.clone();
                                div()
                                    .id("rawg-query-search")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .bg(hex(&c.accent_primary))
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.on_fill(&c.accent_primary)))
                                    .child("Search")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.run_rawg_search(q.clone(), cx);
                                    }))
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(hex(&c.text_muted))
                            .child(gpui_kit::SharedString::from(picker.status.clone())),
                    )
                    .child(rows),
            )
            .into_any_element()
    }

    fn detail_context_menu(
        &mut self,
        pos: gpui_kit::Point<gpui_kit::Pixels>,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focus = self.context_menu_focus;
        let game_opt = self.current_game.clone();
        let title = game_opt.as_ref().map(|g| g.title.clone()).unwrap_or_default();
        let fav_label = game_opt
            .as_ref()
            .map(|g| {
                if g.is_favorite {
                    "Remove from Favorites"
                } else {
                    "Add to Favorites"
                }
            })
            .unwrap_or("Favorite / unfavorite");
        let labels: [&str; 5] = [
            "Update info & cover",
            "Choose metadata from RAWG",
            "Find game in folder",
            fav_label,
            "Remove game (keeps saves)",
        ];

        let mut list = div()
            .id("detail-context-menu")
            .occlude()
            .absolute()
            .left(pos.x)
            .top(pos.y)
            .w(px(280.))
            .p_2()
            .rounded(px(6.))
            .bg(hex(&c.bg_elevated))
            .border_1()
            .border_color(hex(&c.line()))
            .shadow_lg()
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
            );

        for (idx, label) in labels.iter().enumerate() {
            let active = idx == focus;
            let hover_bg = c.accent_primary.clone();
            let hover_fg = c.on_fill(&c.accent_primary);
            let active_fg = hover_fg.clone();
            let mut el = div()
                .id(("hub-ctx-item", idx))
                .px_4()
                .py_2()
                .rounded(px(10.))
                .cursor_pointer()
                .hover(move |s| s.bg(hex(&hover_bg)).text_color(hex(&hover_fg)));
            if active {
                el = el
                    .bg(hex(&c.accent_primary))
                    .text_color(hex(&active_fg))
                    .font_weight(FontWeight::SEMIBOLD);
            } else {
                el = el.text_color(hex(&c.text_primary));
            }
            if let Some(ref g) = game_opt {
                let target_game = g.clone();
                el = el.child(*label).on_click(cx.listener(move |this, _, _, cx| {
                    this.run_detail_context_item(target_game.clone(), idx, cx);
                }));
            } else {
                el = el.child(*label);
            }
            list = list.child(el);
        }

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                div()
                    .id("hub-ctx-backdrop")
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
            .child(list)
    }

    /// Right-click menu for one game card, with a click-away backdrop.
    fn card_menu(
        &mut self,
        index: usize,
        pos: gpui_kit::Point<gpui_kit::Pixels>,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focus = self.context_menu_focus;
        let item = |idx: usize, id: &'static str, label: &'static str| {
            let active = idx == focus;
            let hover_bg = c.accent_primary.clone();
            let hover_fg = c.on_fill(&c.accent_primary);
            let active_fg = hover_fg.clone();
            let mut el = div()
                .id(id)
                .px_4()
                .py_2()
                .rounded(px(10.))
                .cursor_pointer()
                .hover(move |s| s.bg(hex(&hover_bg)).text_color(hex(&hover_fg)));
            if active {
                el = el
                    .bg(hex(&c.accent_primary))
                    .text_color(hex(&active_fg))
                    .font_weight(FontWeight::SEMIBOLD);
            } else {
                el = el.text_color(hex(&c.text_primary));
            }
            el.child(label)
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
                    .w(px(260.))
                    .p_2()
                    .rounded(px(10.))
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
                    .child(item(0, "ctx-update", "Update info & cover").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 0, cx);
                        },
                    )))
                    .child(item(1, "ctx-rawg", "Choose metadata from RAWG").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 1, cx);
                        },
                    )))
                    .child(item(2, "ctx-play", "Play").on_click(cx.listener(move |this, _, _, cx| {
                        this.activate_card_menu_item(index, 2, cx);
                    })))
                    .child(item(3, "ctx-remove", "Remove game (keeps saves)").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 3, cx);
                        },
                    )))
                    .child(item(4, "ctx-fav", "Favorite / unfavorite").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 4, cx);
                        },
                    ))),
            )
    }

    fn render_home(
        &mut self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> AnyElement {
        let s = self.ui_scale;
        let n = self.games.len();
        let pad = 32.0 * s.min(1.5);
        let focused = self.focused.min(n.saturating_sub(1));
        let counts = self.library_state.counts;
        let tab_counts = [counts[0], counts[5], counts[4]];

        // Ribbon tabs (All / Recently played / Favorites) sit at the top right like the
        // Home / Library tabs on a Steam Deck, switched with LB / RB.
        let mut tabs = div().flex().items_center().gap_1();
        for (i, label) in RIBBONS.iter().enumerate() {
            let active = i == self.ribbon;
            let hover_fg = c.text_primary.clone();
            let hover_bg = crate::ui::components::buttons::alpha(&c.text_primary, "14");
            tabs = tabs.child(
                div()
                    .id(("ribbon", i))
                    .h(px(36.))
                    .px_4()
                    .rounded(px(18.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(hex(&crate::ui::components::buttons::alpha(&c.text_primary, "1f")))
                            .text_color(hex(&c.text_primary))
                    })
                    .when(!active, |d| d.text_color(hex(&c.text_secondary)))
                    .when(!active, move |d| d.hover(move |st| st.bg(hex(&hover_bg)).text_color(hex(&hover_fg))))
                    .text_size(gpui_kit::rems(14. / 16.))
                    .font_weight(FontWeight::BOLD)
                    .child(SharedString::from(label.to_uppercase()))
                    .child(
                        div()
                            .text_color(hex(&c.text_muted))
                            .child(SharedString::from(tab_counts[i].to_string())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_ribbon(i);
                        cx.notify();
                    })),
            );
        }

        // Empty library: quiet centered card with the two ways to add games.
        if n == 0 {
            let message = if self.ribbon == 2 {
                "No favorites yet"
            } else if self.ribbon == 1 {
                "Nothing played yet"
            } else {
                "Your library is empty"
            };
            return div()
                .relative()
                .size_full()
                .overflow_hidden()
                .child(components::console::backdrop(None, 0.0, c))
                .child(
                    div()
                        .relative()
                        .size_full()
                        .flex()
                        .flex_col()
                        .child(div().w_full().flex().justify_end().px(px(pad)).pt(px(4.)).child(tabs))
                        .child(
                            div()
                                .flex_1()
                                .flex()
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .gap(self.spx(4.))
                                .child(
                                    div()
                                        .text_size(gpui_kit::rems(48. * s / 16.))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(hex(&c.text_primary))
                                        .child(message),
                                )
                                .child(
                                    div()
                                        .text_size(gpui_kit::rems(20. * s / 16.))
                                        .text_color(hex(&c.text_secondary))
                                        .child("Add game files (one or many), or drag them onto this window."),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(self.spx(3.))
                                        .child(primary_button("empty-add", "Add Games", c, cx).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.pick_games(false);
                                                cx.notify();
                                            }),
                                        ))
                                        .child(pill_button("empty-folder", "Add Folder", false, c, cx).h(self.spx(52.)).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.pick_games(true);
                                                cx.notify();
                                            }),
                                        )),
                                ),
                        ),
                )
                .into_any_element();
        }

        let hero_game = self.games[focused].clone();

        // Backdrop cross-fade: the previous game's art sits on top and fades out over 180 ms.
        let mut fade: Option<f32> = None;
        if let Some(started) = self.hero_fade_start {
            let elapsed = crate::ui::components::busy::anim_ms().saturating_sub(started);
            if elapsed >= 180 {
                self.hero_prev_game = None;
                self.hero_fade_start = None;
            } else {
                fade = Some(1.0 - elapsed as f32 / 180.0);
            }
        }
        let mut backdrop = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .child(components::console::backdrop(components::console::game_art(&hero_game), 0.12, c));
        if let (Some(prev), Some(t)) = (self.hero_prev_game.clone(), fade) {
            backdrop = backdrop.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .opacity(t)
                    .child(
                        components::console::backdrop(components::console::game_art(&prev), 0.12, c)
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    ),
            );
        }

        // ---- Title block above the shelf -------------------------------------------------
        let fmt_playtime = |secs: u64| -> String {
            if secs >= 6000 {
                format!("{:.1} HOURS PLAYED", secs as f32 / 3600.0)
            } else if secs >= 60 {
                format!("{} MIN PLAYED", secs / 60)
            } else {
                String::new()
            }
        };
        let last_played = |ts: Option<i64>| -> String {
            let Some(ts) = ts else { return String::new() };
            let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) else { return String::new() };
            let days = (chrono::Local::now().date_naive() - dt.with_timezone(&chrono::Local).date_naive()).num_days();
            match days {
                i64::MIN..=0 => "PLAYED TODAY".into(),
                1 => "PLAYED YESTERDAY".into(),
                d @ 2..=13 => format!("PLAYED {d} DAYS AGO"),
                _ => format!("LAST PLAYED {}", dt.with_timezone(&chrono::Local).format("%b %-d, %Y").to_string().to_uppercase()),
            }
        };

        let mut title_block = div()
            .w_full()
            .px(px(pad))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap_2();

        if self.focused < n {
            let game = hero_game.clone();
            let mut meta: Vec<String> = Vec::new();
            let lp = last_played(game.last_played_at);
            if game.playtime_seconds >= 60 {
                meta.push(fmt_playtime(game.playtime_seconds));
            }
            if !lp.is_empty() {
                meta.push(lp);
            }
            if meta.is_empty() {
                meta.push("NEW TO LIBRARY".into());
            }

            let fg = c.on_fill(&c.accent_primary);
            let play_hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.14);
            let play_fg = fg.clone();
            let play_game = game.clone();
            let play_btn = div()
                .id("home-play")
                .h(px(56.))
                .px(px(26.))
                .rounded(px(28.))
                .flex()
                .items_center()
                .gap_3()
                .cursor_pointer()
                .bg(hex(&c.accent_primary))
                .text_color(hex(&fg))
                .text_size(gpui_kit::rems(19. / 16.))
                .font_weight(FontWeight::BOLD)
                .hover(move |st| st.bg(hex(&play_hover)))
                .child(components::icons::icon(components::icons::Icon::Play, 22., &play_fg))
                .child("PLAY")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.global::<AudioPlayer>().play_launch();
                    this.launch_game(play_game.clone());
                    cx.notify();
                }));

            let meta_row = div()
                .flex()
                .items_center()
                .gap_3()
                .child(components::console::meta_chip(game.platform.to_uppercase(), c))
                .child(components::console::eyebrow(meta.join("  ·  "), c));

            title_block = title_block
                .child(meta_row)
                .child(
                    div()
                        .max_w(px(980.))
                        .w_full()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(gpui_kit::rems(52. * s / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.clone())),
                )
                .child(div().flex().items_center().gap_3().pt_1().child(play_btn));
        } else {
            // A utility tile at the end of the shelf is focused: Library or Add games.
            let library = self.focused == n;
            let (title, meta, cta) = if library {
                ("Library", "ALL YOUR GAMES IN ONE GRID", "OPEN LIBRARY")
            } else {
                ("Add Games", "ISO, CHD, CSO, ZIP, 7Z OR NANOPACK", "ADD GAMES")
            };
            let fg = c.on_fill(&c.accent_primary);
            let hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.14);
            let cta_btn = div()
                .id("home-util-action")
                .h(px(56.))
                .px(px(26.))
                .rounded(px(28.))
                .flex()
                .items_center()
                .gap_3()
                .cursor_pointer()
                .bg(hex(&c.accent_primary))
                .text_color(hex(&fg))
                .text_size(gpui_kit::rems(19. / 16.))
                .font_weight(FontWeight::BOLD)
                .hover(move |st| st.bg(hex(&hover)))
                .child(SharedString::from(cta))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if library {
                        this.open_library(cx);
                    } else {
                        this.pick_games(false);
                        cx.notify();
                    }
                }));
            title_block = title_block
                .child(div().flex().items_center().gap_3().child(components::console::meta_chip("NANO", c)).child(components::console::eyebrow(meta, c)))
                .child(
                    div()
                        .text_size(gpui_kit::rems(52. * s / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(title)),
                )
                .child(div().flex().items_center().gap_3().pt_1().child(cta_btn));
        }

        // ---- Shelf: one horizontal row of 16:9 cards, ending with utility tiles -----------
        let card_h = (160.0 * s).clamp(144.0, 220.0);
        let card_w = (card_h * 16.0 / 9.0).floor();
        let shelf_h = card_h + 34.0;
        let gap = (18.0 * s).clamp(14.0, 26.0);

        let mut shelf = div()
            .id("home-shelf")
            .w_full()
            .h(px(shelf_h + 14.))
            .flex()
            .items_center()
            .gap(px(gap))
            .px(px(pad))
            .overflow_x_scroll()
            .track_scroll(&self.shelf_scroll);

        for i in 0..n {
            shelf = shelf.child(
                components::console::shelf_card(
                    "home-shelf",
                    i,
                    ("shelf-card", i),
                    &self.games[i],
                    card_w,
                    card_h,
                    self.focused == i,
                    c,
                )
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                        this.open_card_menu(i, ev.position, cx);
                    }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if components::swipe::click_is_guarded(this.drag_ended) {
                        return;
                    }
                    if let Some(game) = this.games.get(i).cloned() {
                        cx.global::<AudioPlayer>().play_select();
                        this.focused = i;
                        this.home_focus.set_focused(i);
                        this.launch_game_hub(game, cx);
                    }
                    cx.notify();
                })),
            );
        }
        // PS5-style end tiles: Library then Add games, both reachable with the D-pad.
        shelf = shelf.child(
            components::console::utility_card(
                n,
                ("shelf-util", 0usize),
                components::icons::Icon::Grid,
                "Library",
                &format!("{n} GAMES"),
                self.focused == n,
                card_w,
                card_h,
                c,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if components::swipe::click_is_guarded(this.drag_ended) {
                    return;
                }
                cx.global::<AudioPlayer>().play_tab();
                this.focused = this.games.len();
                this.home_focus.set_focused(this.focused);
                this.open_library(cx);
                cx.notify();
            })),
        );
        shelf = shelf.child(
            components::console::utility_card(
                n + 1,
                ("shelf-util", 1usize),
                components::icons::Icon::Plus,
                "Add Games",
                "IMPORT ROMS",
                self.focused == n + 1,
                card_w,
                card_h,
                c,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                if components::swipe::click_is_guarded(this.drag_ended) {
                    return;
                }
                this.focused = this.games.len() + 1;
                this.home_focus.set_focused(this.focused);
                this.pick_games(false);
                cx.notify();
            })),
        );

        // Trailing breathing room so the last focused tile, which grows, is never clipped.
        shelf = shelf.child(div().w(px(34.)).h(px(1.)).flex_none());

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(backdrop)
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(div().w_full().flex().justify_end().px(px(pad)).pt(px(4.)).child(tabs))
                    .child(div().flex_1().min_h_0())
                    .child(title_block)
                    .child(shelf),
            )
            .into_any_element()
    }

    /// Library view: a grid of covers with captions over a dimmed wash of the focused game's
    /// art, filter chips on top, like a console library.
    fn library_view(
        &mut self,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = self.ui_scale;
        let state = &self.library_state;
        let focused = state.focused;
        let n = state.games.len();
        let active = state.filter_index();
        let counts = state.counts;
        let sort_label = match state.sort {
            LibrarySort::TitleAZ => "Title A–Z",
            LibrarySort::LastPlayed => "Last played",
            LibrarySort::Rating => "Rating",
            LibrarySort::ReleaseYear => "Year",
        };
        let searching = !state.query.is_empty();

        // Tiles fill the width: as many as fit at about 200px each, shared out evenly.
        let pad = 32.0 * s.min(1.5);
        let gap = 24.0 * s.min(1.5);
        let content_w = (self.win_w - 2.0 * pad).max(320.0);
        let caption_h = 76.0 * s.min(1.4);
        // Title bar, header with filter tabs and action bar take roughly this much; the
        // filter tabs wrap onto a second line in a narrow window.
        let chrome_h = 63.0 + 170.0 * s + 70.0 * s + if self.win_w < 1100.0 { 50.0 } else { 0.0 };
        let viewport_h = (self.win_h - chrome_h).max(200.0);
        let mut cols = (((content_w + gap) / (200.0 * s + gap)).floor() as usize).max(2);
        let tile_size = |cols: usize| {
            let w = ((content_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            (w, (w * 1.5).floor())
        };
        // In a short window one row of tiles taller than the list would lose its top or its
        // caption: add columns (smaller tiles) until a whole row fits.
        while cols < 12 {
            let (w, h) = tile_size(cols);
            if h + caption_h + gap <= viewport_h || w <= 120.0 {
                break;
            }
            cols += 1;
        }
        self.library_cols = cols;
        let (tile_w, tile_h) = tile_size(cols);

        let pad_type = components::glyphs::current_type(cx.global::<Gamepad>().state());
        let shoulders = components::glyphs::hint_key_glyph("LB RB", pad_type);
        let mut parts = shoulders.split_whitespace();
        let (lb, rb) = (parts.next().unwrap_or("LB").to_string(), parts.last().unwrap_or("RB").to_string());
        let badge = |text: String| {
            div()
                .min_w(px(40.))
                .h(px(34.))
                .px_2()
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&crate::ui::components::buttons::alpha(&c.text_primary, "1a")))
                .text_color(hex(&c.text_primary))
                .text_size(gpui_kit::rems(15. / 16.))
                .font_weight(FontWeight::BOLD)
                .child(SharedString::from(text))
        };

        // Filter chips, left aligned under the page title.
        let labels = ["All Games", "PS2", "PS1", "PSP", "GC", "3DS", "Favorites", "Recently Played"];
        let mut tabs = div().flex().flex_wrap().items_center().gap_2();
        for (i, label) in labels.iter().enumerate() {
            tabs = tabs.child(
                components::buttons::chip_tab(("lib-tab", i), label, Some(counts[i]), i == active, true, c)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.global::<AudioPlayer>().play_tab();
                        this.library_state.set_filter_index(i);
                        this.refresh_library();
                        cx.notify();
                    })),
            );
        }

        // Search pill on the right of the title row.
        let search_hover = crate::ui::mix(&c.bg_elevated, &c.text_primary, 0.10);
        let search_border = c.accent_secondary.clone();
        let show_label = self.win_w >= 1000.0;
        let search_button = div()
            .id("lib-search")
            .h(px(44.))
            .px_4()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(22.))
            .border_1()
            .border_color(hex(&crate::ui::components::buttons::alpha(&c.line(), "cc")))
            .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_elevated, "d9")))
            .text_color(hex(&c.text_primary))
            .text_size(gpui_kit::rems(17. / 16.))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(move |st| st.bg(hex(&search_hover)).border_color(hex(&search_border)))
            .child(components::icons::icon(components::icons::Icon::Search, 20., &c.text_primary))
            .when(searching, |d| d.border_color(hex(&c.accent_secondary)))
            .when(searching, |d| {
                d.child(
                    div()
                        .max_w(px(260.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(SharedString::from(self.library_state.query.clone())),
                )
            })
            .when(!searching && show_label, |d| d.child("Search"))
            .on_click(cx.listener(|this, _, _, cx| this.open_search(cx)));

        let subtitle = if searching {
            format!("Results for “{}”", self.library_state.query)
        } else if n == 0 {
            "Nothing here yet".to_string()
        } else {
            format!(
                "{} {} · sorted by {}",
                n,
                if n == 1 { "game" } else { "games" },
                sort_label.to_lowercase()
            )
        };

        let header = div()
            .w_full()
            .flex_none()
            .px(px(32.))
            .pt_6()
            .pb_3()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_6()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(components::console::eyebrow("LIBRARY", c))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_4()
                                    .child(
                                        div()
                                            .text_size(gpui_kit::rems(38. / 16.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(&c.text_primary))
                                            .child("Library"),
                                    )
                                    .child(
                                        div()
                                            .text_size(gpui_kit::rems(16. / 16.))
                                            .text_color(hex(&c.text_secondary))
                                            .child(SharedString::from(subtitle)),
                                    ),
                            ),
                    )
                    .child(search_button),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(tabs)
                    .child(div().flex_1())
                    .when(self.win_w >= 1000.0, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(badge(lb))
                                .child(badge(rb)),
                        )
                    }),
            );

        // Only when focus, column count or filter result changes: scroll that row into view.
        // Doing this every frame snapped the grid back to the focused tile on every repaint,
        // which stopped the mouse wheel and drag from scrolling down the list.
        let scroll_key = (focused, cols, n);
        let row_h = tile_h + caption_h + gap;
        if self.library_scrolled_to != Some(scroll_key) {
            self.library_scrolled_to = Some(scroll_key);
            // A row taller than the list would be pushed up and lose its top edge: align its top.
            let strategy = if row_h > viewport_h {
                gpui_kit::ScrollStrategy::Top
            } else {
                gpui_kit::ScrollStrategy::Nearest
            };
            self.library_scroll.scroll_to_item(focused / cols, strategy);
        }
        // Virtual list: one list row = one row of tiles, so only the rows on screen are built.
        let row_count = n.div_ceil(cols);
        let list = gpui_kit::uniform_list(
            "library-list",
            row_count,
            cx.processor(move |this: &mut NanoShell, range: std::ops::Range<usize>, _window, cx| {
                let focused = this.library_state.focused;
                let games = this.library_state.games.clone();
                range
                    .map(|r| {
                        let mut row = div()
                            .w_full()
                            .h(px(row_h))
                            .px(px(pad))
                            .flex()
                            .gap(px(gap));
                        for i in (r * cols)..((r + 1) * cols).min(games.len()) {
                            let colors = this.theme.colors.clone();
                            row = row.child(
                                components::console::library_tile(
                                    "library",
                                    i,
                                    format!("lib-tile-{i}"),
                                    &games[i],
                                    tile_w,
                                    tile_h,
                                    i == focused,
                                    &colors,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if components::swipe::click_is_guarded(this.drag_ended) {
                                        return;
                                    }
                                    // A click opens the game right away (no select-first step).
                                    if let Some(game) = this.library_state.games.get(i).cloned() {
                                        cx.global::<AudioPlayer>().play_select();
                                        this.library_state.focused = i;
                                        this.launch_game_hub(game, cx);
                                    }
                                    cx.notify();
                                })),
                            );
                        }
                        row
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .track_scroll(&self.library_scroll)
        .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, e: &gpui_kit::MouseDownEvent, _, _| {
            this.library_drag = Some(components::swipe::DragScroll::begin(
                &this.library_base(), false, f32::from(e.position.y),
            ));
        }))
        .on_mouse_move(cx.listener(|this, e: &gpui_kit::MouseMoveEvent, _, _| {
            if e.pressed_button == Some(gpui_kit::MouseButton::Left) {
                let base = this.library_base();
                if let Some(d) = this.library_drag.as_mut() {
                    d.update(&base, f32::from(e.position.y));
                }
            }
        }))
        .on_mouse_up(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, _| {
            if let Some(d) = this.library_drag.take() {
                if d.moved() {
                    this.drag_ended = Some(std::time::Instant::now());
                }
            }
        }));

        let body = if n == 0 {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_4()
                .text_size(gpui_kit::rems(24. * s / 16.))
                .text_color(hex(&c.text_secondary))
                .child(if searching { "No games match your search" } else { "Nothing here yet" })
                .when(searching, |d| {
                    d.child(primary_button("lib-clear-search", "Clear search", c, cx).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.library_state.query.clear();
                            this.library_state.focused = 0;
                            this.refresh_library();
                            cx.notify();
                        },
                    )))
                })
                .into_any_element()
        } else {
            list.into_any_element()
        };

        // Dimmed wash of the focused game's art behind the grid.
        let art = self.library_state.games.get(focused).and_then(components::console::game_art);
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(components::console::backdrop(art, 0.62, c))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(body),
            )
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

/// Reserve the shared progress panel for one worker. Returns false when another
/// job already owns it, so a late dialog result never steals or hides its progress.
fn claim_progress(progress: &Arc<Mutex<crate::rom::library::ProgressState>>) -> bool {
    match progress.lock() {
        Ok(mut p) if !p.active => {
            p.active = true;
            true
        }
        _ => false,
    }
}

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
