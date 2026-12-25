pub mod theme;
pub mod nav;
pub mod focus;
pub mod views;
pub mod components;
mod library_state;
mod shell_home;
mod shell_news;
mod shell_library;
mod shell_menus;
mod shell_rawg;
mod shell_rawg_view;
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
mod shell_keyboard;
mod shell_init;
mod shell_render;
mod shell_app;
pub use shell_app::run;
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

type LoginResultSlot = Arc<Mutex<Option<Result<(String, bool, String, String), String>>>>;
type RaPendingSlot = Arc<Mutex<Option<(String, Option<String>)>>>;

/// Filter applied to the library list.
pub struct NanoShell {
    theme_engine: ThemeEngine,
    theme: NanoTheme,
    config: Arc<Mutex<NanoConfig>>,
    db: Arc<Mutex<rusqlite::Connection>>,
    data_dir: PathBuf,
    focus: FocusHandle,
    /// Full unfiltered library loaded from SQLite once per DB mutation.
    all_games: Vec<Game>,
    /// Incremented whenever `all_games` changes so cached filter/sort indices invalidate cleanly.
    library_generation: u64,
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
    login_result: LoginResultSlot,
    /// Scroll position of the game grid.
    grid_scroll: ScrollHandle,
    /// Result message of a finished import / export, waiting to be shown.
    job_result: Arc<Mutex<Option<String>>>,
    /// Message from a finished cloud sync, picked up by `poll_background`.
    sync_result: Arc<Mutex<Option<String>>>,
    /// Save conflicts reported by the background sync worker, waiting for the UI thread.
    sync_conflicts: Arc<Mutex<Vec<crate::sync::cloud::SaveConflict>>>,
    /// Save conflicts currently waiting for the user to pick Local, Cloud, or Later.
    active_conflicts: Vec<crate::sync::cloud::SaveConflict>,
    /// Focused button inside the conflict modal (0 = Later, 1 = Use Cloud, 2 = Use Local).
    conflict_focus: usize,
    syncing: Arc<std::sync::atomic::AtomicBool>,
    /// Unix timestamp of the most recent completed cloud sync.
    last_sync_at: Option<i64>,
    /// Set to false to stop the save-file watcher of the running game.
    watch_flag: Option<Arc<std::sync::atomic::AtomicBool>>,
    presence: crate::discord::Presence,
    /// Bounded cache of decoded pictures (covers, art).
    images: Entity<components::image_lru::LruImageCache>,
    /// Installed font family the whole UI is drawn with.
    ui_font: SharedString,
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
    ra_username_draft: String,
    ra_key_draft: String,
    /// Cached RetroAchievements summary labels keyed by `game.id`.
    ra_progress: std::collections::HashMap<String, Option<String>>,
    /// Cached RetroAchievements game lists keyed by console ID (fetched once per session).
    ra_lists: Arc<Mutex<std::collections::HashMap<u32, Vec<crate::retroachievements::RaGameEntry>>>>,
    /// Latest background RetroAchievements fetch result: `(game_id, label)`.
    ra_pending: RaPendingSlot,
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
    /// Set right after spawning an emulator until it stays alive past the startup check.
    launch_verifying: Option<std::time::Instant>,
    /// Wall-clock instant the running game was started, for play time accounting.
    play_started_at: Option<std::time::Instant>,
    /// The game currently shown in the Game Hub view.
    current_game: Option<Game>,
    /// Controller last drawn in the button hints: a change repaints the glyphs.
    pad_seen: (bool, String, Option<u16>),
    /// The next background check and when it is due. See `schedule_tick`.
    tick_task: Option<(std::time::Instant, gpui_kit::Task<()>)>,
    /// True if the last check had something timed on screen (busy bar, toast), so the
    /// repaint that removes it is not missed.
    was_active: bool,
    /// Newest scan of the save folders; a newer one replaces (and cancels) it.
    saves_scan: Option<gpui_kit::Task<()>>,
    /// True while save files are being copied to the backups folder.
    saves_job: bool,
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
    /// Cached formatted clock string updated only when `clock_minute` changes.
    clock_label: String,
    /// When the boot splash started (anim ms), or None once dismissed.
    boot_started: Option<u128>,
    /// Currently displayed Home hero backdrop art (debounced so rapid navigation skips decoding).
    hero_art: Option<std::path::PathBuf>,
    /// Game ID corresponding to `hero_art`.
    hero_art_game_id: Option<String>,
    /// Previous backdrop art during a hero cross-fade, for the fade-out layer.
    hero_prev_art: Option<std::path::PathBuf>,
    /// When focus last moved to a different game, awaiting the hero debounce window.
    hero_pending_since: Option<u128>,
    /// When the hero cross-fade started (anim ms), or None when idle.
    hero_fade_start: Option<u128>,
    /// Currently displayed Library background art (debounced to prevent flickering).
    library_art: Option<std::path::PathBuf>,
    /// Game ID corresponding to `library_art`.
    library_art_game_id: Option<String>,
    /// Target game ID waiting for the Library backdrop debounce window.
    library_pending_game_id: Option<String>,
    /// When Library focus last changed, awaiting the backdrop debounce window.
    library_pending_since: Option<u128>,
    /// Gaming RSS headlines fetched once at startup for the home screen.
    news_items: Vec<shell_news::NewsItem>,
    /// Slot populated by the one-shot startup RSS fetch thread.
    news_pending: Arc<Mutex<Option<Vec<shell_news::NewsItem>>>>,
    /// Set by the background art thumb backfill thread; checked on the idle tick so
    /// the Home shelf switches from cover copies to the new small banner copies.
    art_backfill_pending: Option<Arc<std::sync::atomic::AtomicBool>>,
    #[allow(dead_code)]
    subscription: Subscription,
}

impl Focusable for NanoShell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}


#[allow(dead_code)]
type _ShellEntity = Entity<NanoShell>;

/// Debounce delay before swapping the Home hero backdrop so rapid Left/Right navigation
/// never decodes skipped games' backdrops.
pub(crate) const HERO_DEBOUNCE_MS: u128 = 120;
/// Duration of the debounced Home hero backdrop cross-fade.
pub(crate) const HERO_FADE_MS: u128 = 160;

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
