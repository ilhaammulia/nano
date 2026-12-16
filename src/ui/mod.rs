pub mod theme;
pub mod views;
pub mod components;

use crate::core::config::NanoConfig;
use crate::core::database;
use crate::core::models::Game;
use crate::emulator::{registry, runner};
use crate::input::gamepad::{Button, Gamepad};
use crate::input::audio::AudioPlayer;
use crate::ui::views::quick_menu::{QuickAction, QuickMenuState, quick_menu_view};
use crate::rom::igdb::IgdbClient;
use crate::ui::views::rom_manager::{RomManagerState, fix_match, rom_manager_view};
use crate::ui::views::settings::{SettingsAction, SettingsState, settings_view};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use std::fs;
use gpui_kit::component::{label::Label, tab::{Tab, TabBar}};
use gpui_kit::{
    AnyElement, div, prelude::*, px, rgba, App, AsyncApp, Bounds, Context, Entity, FocusHandle, Focusable,
    KeyDownEvent, Rgba, Subscription, Window, WindowBounds, WindowOptions, size,
};
use theme::{NanoTheme, ThemeEngine};

/// Parse "#RRGGBB" or "#RRGGBBAA" into a GPUI color. Falls back to magenta when invalid.
fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

/// Platform ribbons switched with LB / RB (keyboard left / right for now).
const RIBBONS: [&str; 5] = ["All Games", "Recently Played", "PS2", "PSP", "Favorites"];
const STICK_DEADZONE: f32 = 0.25;

#[derive(Clone, Copy, PartialEq, Eq)]
enum StickDir {
    Up,
    Down,
    Left,
    Right,
}

/// Which top-level view is currently shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum View {
    Home,
    Settings,
    QuickMenu,
    RomManager,
}

/// Root view of the console shell.
pub struct NanoShell {
    theme: NanoTheme,
    config: Arc<Mutex<NanoConfig>>,
    db: Arc<Mutex<rusqlite::Connection>>,
    focus: FocusHandle,
    games: Vec<Game>,
    focused: usize,
    ribbon: usize,
    view: View,
    settings_state: SettingsState,
    quick_menu_state: QuickMenuState,
    rom_manager_state: RomManagerState,
    launching: Option<Game>,
    launch_handle: Option<runner::LaunchHandle>,
    stick_dir: Option<StickDir>,
    subscription: Subscription,
}

impl NanoShell {
    fn new(theme: NanoTheme, config: Arc<Mutex<NanoConfig>>, db: Arc<Mutex<rusqlite::Connection>>, cx: &mut Context<Self>) -> Self {
        let platform = platform_for_ribbon(0);
        let games = Self::load_games(&db, platform);
        let config_ref = {
            let lock = config.lock().ok();
            lock.as_deref().unwrap_or(&NanoConfig::default()).clone()
        };
        let settings_state = SettingsState::new(&config_ref);
        let quick_menu_state = QuickMenuState::new(&config_ref);
        let rom_manager_state = RomManagerState::new(&db.lock().unwrap());

        // Subscribe once to gamepad updates so controller input drives navigation.
        let subscription = cx.observe_global::<Gamepad>(|this, cx| {
            let (just_pressed, exit_requested, left_stick) = {
                let gp = cx.global::<Gamepad>();
                let s = gp.state();
                (s.just_pressed.clone(), s.exit_requested, s.left_stick)
            };
            let audio = cx.global::<AudioPlayer>();

            match this.view {
                View::Home => {
                    let n = this.games.len();
                    if n > 0 {
                        for btn in &just_pressed {
                            match btn {
                                Button::DPadUp | Button::DPadLeft => {
                                    audio.play_navigate();
                                    this.focused = this.focused.saturating_sub(1);
                                }
                                Button::DPadDown | Button::DPadRight => {
                                    audio.play_navigate();
                                    this.focused = (this.focused + 1) % n;
                                }
                                Button::South | Button::Start => {
                                    audio.play_select();
                                    this.launch_focused();
                                }
                                Button::East | Button::Select => {
                                    audio.play_back();
                                    this.launching = None;
                                }
                                Button::Mode => {
                                    audio.play_back();
                                    this.view = View::QuickMenu;
                                }
                                _ => {}
                            }
                        }
                        let stick_dir = if left_stick.1 < -STICK_DEADZONE {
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
                        if let Some(dir) = stick_dir {
                            if this.stick_dir != Some(dir) {
                                audio.play_navigate();
                                match dir {
                                    StickDir::Up => this.focused = this.focused.saturating_sub(1),
                                    StickDir::Down => this.focused = (this.focused + 1) % n,
                                    StickDir::Left => this.focused = this.focused.saturating_sub(1),
                                    StickDir::Right => this.focused = (this.focused + 1) % n,
                                }
                            }
                        }
                        this.stick_dir = stick_dir;
                    }
                }
                View::QuickMenu => {
                    for btn in &just_pressed {
                        match btn {
                            Button::DPadUp | Button::DPadLeft => {
                                audio.play_navigate();
                                this.quick_menu_state.move_focus(-1);
                            }
                            Button::DPadDown | Button::DPadRight => {
                                audio.play_navigate();
                                this.quick_menu_state.move_focus(1);
                            }
                            Button::South | Button::Start => {
                                audio.play_select();
                                if let Some(action) = this.quick_menu_state.activate() {
                                    match action {
                                        QuickAction::Close => {
                                            this.view = View::Home;
                                        }
                                        QuickAction::ToggleSounds => {
                                            this.quick_menu_state.config.ui_sounds =
                                                !this.quick_menu_state.config.ui_sounds;
                                            this.quick_menu_state =
                                                QuickMenuState::new(&this.quick_menu_state.config);
                                        }
                                        QuickAction::ThemeNanoDark => {
                                            this.quick_menu_state.config.theme = "Nano Dark".into();
                                            this.quick_menu_state =
                                                QuickMenuState::new(&this.quick_menu_state.config);
                                        }
                                        QuickAction::ThemeDracula => {
                                            this.quick_menu_state.config.theme = "Dracula".into();
                                            this.quick_menu_state =
                                                QuickMenuState::new(&this.quick_menu_state.config);
                                        }
                                        QuickAction::ThemeCatppuccin => {
                                            this.quick_menu_state.config.theme = "Catppuccin Mocha".into();
                                            this.quick_menu_state =
                                                QuickMenuState::new(&this.quick_menu_state.config);
                                        }
                                        QuickAction::ThemeNord => {
                                            this.quick_menu_state.config.theme = "Nord".into();
                                            this.quick_menu_state =
                                                QuickMenuState::new(&this.quick_menu_state.config);
                                        }
                                        QuickAction::ThemeTokyoNight => {
                                            this.quick_menu_state.config.theme = "Tokyo Night".into();
                                            this.quick_menu_state =
                                                QuickMenuState::new(&this.quick_menu_state.config);
                                        }
                                        QuickAction::ThemeGruvbox => {
                                            this.quick_menu_state.config.theme = "Gruvbox Dark".into();
                                            this.quick_menu_state =
                                                QuickMenuState::new(&this.quick_menu_state.config);
                                        }
                                        QuickAction::CloudStatus => {
                                            this.quick_menu_state.cloud_status = "Checking...".into();
                                        }
                                        QuickAction::ScanLibrary => {
                                            this.quick_menu_state.cloud_status =
                                                "Scanning IGDB...".into();
                                            let db = this.db.clone();
                                            let igdb = cx.global::<IgdbClient>().clone();
                                            cx.spawn(move |_, cx: &mut AsyncApp| {
                                                let _app = (&*cx).clone();
                                                async move {
                                                    let mut igdb = igdb;
                                                    let conn = match db.lock() {
                                                        Ok(c) => c,
                                                        Err(_) => return,
                                                    };
                                                    let games = match database::load_games(&conn, None) {
                                                        Ok(g) => g,
                                                        Err(_) => return,
                                                    };
                                                    drop(conn);

                                                    for game in games {
                                                        let platform_id = match game.platform.as_str() {
                                                            "PS2" => Some(8),
                                                            "PSP" => Some(38),
                                                            _ => None,
                                                        };
                                                        match igdb
                                                            .search_games(&game.id, platform_id)
                                                            .await
                                                        {
                                                            Ok(results) => {
                                                                if let Some(best) =
                                                                    results.into_iter().next()
                                                                {
                                                                     let cover_path =
                                                                         if let Some(cover) = &best.cover
                                                                         {
                                                                             match crate::rom::igdb::
                                                                                 download_cover_art(
                                                                                     cover,
                                                                                     &game.id,
                                                                                     &std::path::Path::
                                                                                         new("data"),
                                                                                 )
                                                                                 .await
                                                                             {
                                                                                 Ok(p) => {
                                                                                     Some(
                                                                                         p
                                                                                             .to_string_lossy()
                                                                                             .to_string(),
                                                                                     )
                                                                                 }
                                                                                 Err(_) => None,
                                                                             }
                                                                         } else {
                                                                             None
                                                                         };
                                                                     let conn =
                                                                         match db.lock() {
                                                                             Ok(c) => c,
                                                                             Err(_) => continue,
                                                                         };
                                                                     let _ = conn.execute(
                                                                         "UPDATE games SET igdb_id = ?1, title = ?2, summary = ?3, rating = ?4, cover_path = ?5 WHERE id = ?6",
                                                                         rusqlite::params![
                                                                             best.id,
                                                                             best.title,
                                                                             best.summary,
                                                                             best.rating,
                                                                             cover_path,
                                                                             game.id
                                                                         ],
                                                                     );
                                                                     drop(conn);
                                                                }
                                                            }
                                                            Err(_) => continue,
                                                        }
                                                    }
                                                }
                                            })
                                            .detach();
                                        }
                                        QuickAction::RomManager => {
                                            this.view = View::RomManager;
                                        }
                                    }
                                }
                            }
                            Button::East | Button::Select => {
                                audio.play_back();
                                this.view = View::Home;
                            }
                            Button::Mode => {
                                audio.play_back();
                                this.view = View::Home;
                            }
                            _ => {}
                        }
                    }
                }
                View::Settings => {
                    for btn in &just_pressed {
                        match btn {
                            Button::DPadUp | Button::DPadLeft => {
                                audio.play_navigate();
                                this.settings_state.move_focus(-1);
                            }
                            Button::DPadDown | Button::DPadRight => {
                                audio.play_navigate();
                                this.settings_state.move_focus(1);
                            }
                            Button::South | Button::Start => {
                                audio.play_select();
                                if let Some(action) = this.settings_state.activate() {
                                    match action {
                                        SettingsAction::Back => {
                                            this.view = View::Home;
                                        }
                                        SettingsAction::SaveConfig => {
                                            if let Ok(lock) = this.config.lock() {
                                                let exe_dir = std::env::current_exe()
                                                    .ok()
                                                    .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                                                    .unwrap_or_default();
                                                let config_path = exe_dir.join("data").join("nano.toml");
                                                let _ = lock.save(&config_path);
                                                this.settings_state.status = "Config saved".into();
                                            }
                                        }
                                        SettingsAction::ToggleTheme => {
                                            let next = {
                                                let names = &this.settings_state.theme_names;
                                                let current = &this.settings_state.rows[0].value;
                                                let next_idx = names
                                                    .iter()
                                                    .position(|n| n == current)
                                                    .map(|i| (i + 1) % names.len())
                                                    .unwrap_or(0);
                                                names[next_idx].clone()
                                            };
                                            this.settings_state.set_theme(&next);
                                        }
                                        SettingsAction::CloudProvider => {
                                            this.settings_state.status =
                                                "Cloud provider picker not yet wired".into();
                                        }
                                        SettingsAction::EmulatorPath => {
                                            this.settings_state.status =
                                                "Emulator path picker not yet wired".into();
                                        }
                                        SettingsAction::ToggleSounds => {
                                            this.settings_state.ui_sounds =
                                                !this.settings_state.ui_sounds;
                                            audio.set_enabled(this.settings_state.ui_sounds);
                                            this.settings_state.rows[3].value = if this.settings_state.ui_sounds {
                                                "On".into()
                                            } else {
                                                "Off".into()
                                            };
                                            this.settings_state.status = format!(
                                                "UI sounds: {}",
                                                if this.settings_state.ui_sounds {
                                                    "On"
                                                } else {
                                                    "Off"
                                                }
                                            );
                                        }
                                    }
                                }
                            }
                            Button::East | Button::Select => {
                                audio.play_back();
                                this.view = View::Home;
                            }
                            Button::Mode => {
                                audio.play_back();
                                this.view = View::Home;
                            }
                            _ => {}
                        }
                    }
                }
                View::RomManager => {
                    for btn in &just_pressed {
                        match btn {
                            Button::DPadUp | Button::DPadLeft => {
                                audio.play_navigate();
                                this.rom_manager_state.move_focus(-1);
                            }
                            Button::DPadDown | Button::DPadRight => {
                                audio.play_navigate();
                                this.rom_manager_state.move_focus(1);
                            }
                            Button::South | Button::Start => {
                                audio.play_select();
                                let n_games = this.rom_manager_state.games.len();
                                if this.rom_manager_state.focused < n_games {
                                    // Focused on a game row - no-op for now
                                } else {
                                    match this.rom_manager_state.focused - n_games {
                                        0 => {
                                            this.rom_manager_state.status =
                                                "Import ROM not yet wired".into();
                                        }
                                        1 => {
                                            this.rom_manager_state.status =
                                                "Export .nanopack not yet wired".into();
                                        }
                                        2 => {
                                            if let Some(game) =
                                                this.rom_manager_state.focused_game().cloned()
                                            {
                                                let mut g = game;
                                                match fix_match(&mut g, &this.db.lock().unwrap()) {
                                                    Ok(serial) => {
                                                        this
                                                            .rom_manager_state
                                                            .status = format!("Fixed match: {}", serial);
                                                        this.rom_manager_state
                                                            .refresh_games(&this.db.lock().unwrap());
                                                        let db = this.db.clone();
                                                        let igdb = cx.global::<IgdbClient>().clone();
                                                        cx.spawn(move |_, cx: &mut AsyncApp| {
                                                            let _app = (&*cx).clone();
                                                            async move {
                                                                let mut igdb = igdb;
                                                                let _ =
                                                                    crate::rom::bundler::
                                                                        NanopackBundle::
                                                                            enrich_with_igdb(
                                                                                &serial,
                                                                                db,
                                                                                &mut igdb,
                                                                            )
                                                                        .await;
                                                            }
                                                        })
                                                        .detach();
                                                    }
                                                    Err(e) => {
                                                        this.rom_manager_state
                                                            .status = format!("Fix match failed: {}", e);
                                                    }
                                                }
                                            }
                                        }
                                        3 => {
                                            this.view = View::Home;
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            Button::East | Button::Select => {
                                audio.play_back();
                                this.view = View::Home;
                            }
                            Button::Mode => {
                                audio.play_back();
                                this.view = View::Home;
                            }
                            _ => {}
                        }
                    }
                }
            }

            if exit_requested {
                if this.launch_handle.is_some() {
                    // Exit chord during launch: kill the emulator and return to shell.
                    if let Some(mut handle) = this.launch_handle.take() {
                        handle.terminate();
                        thread::spawn(move || {
                            let _ = handle.wait();
                        });
                    }
                    this.launching = None;
                } else {
                    cx.quit();
                }
            }

            // Reap an emulator that exited on its own.
            if let Some(handle) = this.launch_handle.as_mut() {
                if handle.try_wait().is_some() {
                    this.launching = None;
                    this.launch_handle = None;
                }
            }
            cx.notify();
        });

        Self {
            theme,
            config,
            db,
            focus: cx.focus_handle(),
            games,
            focused: 0,
            ribbon: 0,
            view: View::Home,
            settings_state,
            quick_menu_state,
            rom_manager_state,
            launching: None,
            launch_handle: None,
            stick_dir: None,
            subscription,
        }
    }

    fn load_games(db: &Arc<Mutex<rusqlite::Connection>>, platform: Option<&str>) -> Vec<Game> {
        db.lock()
            .ok()
            .and_then(|conn| database::load_games(&conn, platform).ok())
            .unwrap_or_default()
    }

    fn set_ribbon(&mut self, index: usize) {
        self.ribbon = index % RIBBONS.len();
        self.focused = 0;
        self.games = Self::load_games(&self.db, platform_for_ribbon(self.ribbon));
    }

    fn launch_focused(&mut self) {
        if let Some(game) = self.games.get(self.focused).cloned() {
            let engine = registry::default_profiles()
                .iter()
                .find(|e| e.id == game.emulator_id)
                .cloned();
            if let Some(engine) = engine {
                match runner::launch(&engine, &game.rom_path) {
                    Ok(handle) => {
                        self.launch_handle = Some(handle);
                        self.launching = Some(game);
                    }
                    Err(err) => {
                        eprintln!("failed to launch {}: {}", game.title, err);
                    }
                }
            }
        }
    }

    fn handle_key(&mut self, key: &str, cx: &mut Context<Self>) {
        match self.view {
            View::Home => {
                match key {
                    "right" => {
                        if !self.games.is_empty() {
                            self.focused = (self.focused + 1) % self.games.len();
                        }
                    }
                    "left" => {
                        self.focused = self.focused.saturating_sub(1);
                    }
                    "down" => self.set_ribbon(self.ribbon + 1),
                    "up" => {
                        self.set_ribbon(self.ribbon.saturating_sub(1));
                    }
                    "enter" => self.launch_focused(),
                    "escape" => self.launching = None,
                    _ => return,
                }
            }
            View::QuickMenu => {
                match key {
                    "up" => self.quick_menu_state.move_focus(-1),
                    "down" => self.quick_menu_state.move_focus(1),
                    "enter" => {
                        if let Some(action) = self.quick_menu_state.activate() {
                            match action {
                                QuickAction::Close => self.view = View::Home,
                                QuickAction::ToggleSounds => {
                                    self.quick_menu_state.config.ui_sounds =
                                        !self.quick_menu_state.config.ui_sounds;
                                    self.quick_menu_state =
                                        QuickMenuState::new(&self.quick_menu_state.config);
                                }
                                QuickAction::ThemeNanoDark => {
                                    self.quick_menu_state.config.theme = "Nano Dark".into();
                                    self.quick_menu_state =
                                        QuickMenuState::new(&self.quick_menu_state.config);
                                }
                                QuickAction::ThemeDracula => {
                                    self.quick_menu_state.config.theme = "Dracula".into();
                                    self.quick_menu_state =
                                        QuickMenuState::new(&self.quick_menu_state.config);
                                }
                                QuickAction::ThemeCatppuccin => {
                                    self.quick_menu_state.config.theme = "Catppuccin Mocha".into();
                                    self.quick_menu_state =
                                        QuickMenuState::new(&self.quick_menu_state.config);
                                }
                                QuickAction::ThemeNord => {
                                    self.quick_menu_state.config.theme = "Nord".into();
                                    self.quick_menu_state =
                                        QuickMenuState::new(&self.quick_menu_state.config);
                                }
                                QuickAction::ThemeTokyoNight => {
                                    self.quick_menu_state.config.theme = "Tokyo Night".into();
                                    self.quick_menu_state =
                                        QuickMenuState::new(&self.quick_menu_state.config);
                                }
                                QuickAction::ThemeGruvbox => {
                                    self.quick_menu_state.config.theme = "Gruvbox Dark".into();
                                    self.quick_menu_state =
                                        QuickMenuState::new(&self.quick_menu_state.config);
                                }
                                QuickAction::CloudStatus => {
                                    self.quick_menu_state.cloud_status = "Checking...".into();
                                }
                                QuickAction::ScanLibrary => {
                                    self.quick_menu_state.cloud_status =
                                        "Scanning IGDB...".into();
                                    let db = self.db.clone();
                                    let igdb = cx.global::<IgdbClient>().clone();
                                    cx.spawn(move |_, cx: &mut AsyncApp| {
                                        let _app = (&*cx).clone();
                                        async move {
                                            let mut igdb = igdb;
                                            let conn = match db.lock() {
                                                Ok(c) => c,
                                                Err(_) => return,
                                            };
                                            let games =
                                                match database::load_games(&conn, None) {
                                                    Ok(g) => g,
                                                    Err(_) => return,
                                                };
                                            drop(conn);

                                            for game in games {
                                                let platform_id =
                                                    match game.platform.as_str() {
                                                        "PS2" => Some(8),
                                                        "PSP" => Some(38),
                                                        _ => None,
                                                    };
                                                match igdb
                                                    .search_games(&game.id, platform_id)
                                                    .await
                                                {
                                                    Ok(results) => {
                                                        if let Some(best) =
                                                            results.into_iter().next()
                                                        {
                                                            let cover_path =
                                                                if let Some(cover) = &best.cover
                                                                {
                                                                    match crate::rom::igdb::
                                                                        download_cover_art(
                                                                            cover,
                                                                            &game.id,
                                                                            &std::path::Path::
                                                                                new("data"),
                                                                        )
                                                                        .await
                                                                    {
                                                                        Ok(p) => {
                                                                            Some(
                                                                                p
                                                                                    .to_string_lossy()
                                                                                    .to_string(),
                                                                            )
                                                                        }
                                                                        Err(_) => None,
                                                                    }
                                                                } else {
                                                                    None
                                                                };
                                                            let conn =
                                                                match db.lock() {
                                                                    Ok(c) => c,
                                                                    Err(_) => continue,
                                                                };
                                                            let _ = conn.execute(
                                                                "UPDATE games SET igdb_id = ?1, title = ?2, summary = ?3, rating = ?4, cover_path = ?5 WHERE id = ?6",
                                                                rusqlite::params![
                                                                    best.id,
                                                                    best.title,
                                                                    best.summary,
                                                                    best.rating,
                                                                    cover_path,
                                                                    game.id
                                                                ],
                                                            );
                                                            drop(conn);
                                                        }
                                                    }
                                                    Err(_) => continue,
                                                }
                                            }
                                        }
                                    })
                                    .detach();
                                }
                                QuickAction::RomManager => {
                                    self.view = View::RomManager;
                                }
                            }
                        }
                    }
                    "escape" => self.view = View::Home,
                    _ => return,
                }
            }
            View::Settings => {
                match key {
                    "up" => self.settings_state.move_focus(-1),
                    "down" => self.settings_state.move_focus(1),
                    "enter" => {
                        if let Some(action) = self.settings_state.activate() {
                            match action {
                                SettingsAction::Back => self.view = View::Home,
                                SettingsAction::SaveConfig => {
                                    if let Ok(lock) = self.config.lock() {
                                        let exe_dir = std::env::current_exe()
                                            .ok()
                                            .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                                            .unwrap_or_default();
                                        let config_path = exe_dir.join("data").join("nano.toml");
                                        let _ = lock.save(&config_path);
                                        self.settings_state.status = "Config saved".into();
                                    }
                                }
                                SettingsAction::ToggleTheme => {
                                    let next = {
                                        let names = &self.settings_state.theme_names;
                                        let current = &self.settings_state.rows[0].value;
                                        let next_idx = names
                                            .iter()
                                            .position(|n| n == current)
                                            .map(|i| (i + 1) % names.len())
                                            .unwrap_or(0);
                                        names[next_idx].clone()
                                    };
                                    self.settings_state.set_theme(&next);
                                }
                                SettingsAction::CloudProvider => {
                                    self.settings_state.status =
                                        "Cloud provider picker not yet wired".into();
                                }
                                SettingsAction::EmulatorPath => {
                                    self.settings_state.status =
                                        "Emulator path picker not yet wired".into();
                                }
                                SettingsAction::ToggleSounds => {
                                    self.settings_state.ui_sounds =
                                        !self.settings_state.ui_sounds;
                                    self.settings_state.rows[3].value = if self.settings_state.ui_sounds {
                                        "On".into()
                                    } else {
                                        "Off".into()
                                    };
                                    self.settings_state.status = format!(
                                        "UI sounds: {}",
                                        if self.settings_state.ui_sounds { "On" } else { "Off" }
                                    );
                                }
                            }
                        }
                    }
                    "escape" => self.view = View::Home,
                    _ => return,
                }
            }
            View::RomManager => {
                match key {
                    "up" => self.rom_manager_state.move_focus(-1),
                    "down" => self.rom_manager_state.move_focus(1),
                    "enter" => {
                        let n_games = self.rom_manager_state.games.len();
                        if self.rom_manager_state.focused < n_games {
                            // Focused on a game row - no-op for now
                        } else {
                            match self.rom_manager_state.focused - n_games {
                                0 => {
                                    self.rom_manager_state.status =
                                        "Import ROM not yet wired".into();
                                }
                                1 => {
                                    self.rom_manager_state.status =
                                        "Export .nanopack not yet wired".into();
                                }
                                        2 => {
                                            if let Some(game) =
                                                self.rom_manager_state.focused_game().cloned()
                                            {
                                                let mut g = game;
                                                match fix_match(&mut g, &self.db.lock().unwrap()) {
                                                    Ok(serial) => {
                                                        self.rom_manager_state.status =
                                                            format!("Fixed match: {}", serial);
                                                        self
                                                            .rom_manager_state
                                                            .refresh_games(&self.db.lock().unwrap());
                                                        let db = self.db.clone();
                                                        let igdb =
                                                            cx.global::<IgdbClient>().clone();
                                                        cx.spawn(move |_, cx: &mut AsyncApp| {
                                                            let _app = (&*cx).clone();
                                                            async move {
                                                                let mut igdb = igdb;
                                                                let _ =
                                                                    crate::rom::bundler::
                                                                        NanopackBundle::
                                                                            enrich_with_igdb(
                                                                                &serial, db,
                                                                                &mut igdb,
                                                                            )
                                                                        .await;
                                                            }
                                                        })
                                                        .detach();
                                                    }
                                                    Err(e) => {
                                                        self.rom_manager_state
                                                            .status = format!("Fix match failed: {}", e);
                                                    }
                                                }
                                            }
                                        }
                                3 => {
                                    self.view = View::Home;
                                }
                                _ => {}
                            }
                        }
                    }
                    "escape" => self.view = View::Home,
                    _ => return,
                }
            }
        }
        cx.notify();
    }
}

impl NanoShell {
    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.handle_key(ev.keystroke.key.as_str(), cx);
    }

    /// Click on a quick menu item: focus it and run the same action as Enter.
    pub(crate) fn quick_menu_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.quick_menu_state.focused = index;
        self.handle_key("enter", cx);
    }

    /// Click on a settings row: focus it and run the same action as Enter.
    pub(crate) fn settings_click(&mut self, index: usize, cx: &mut Context<Self>) {
        self.settings_state.focused = index;
        self.handle_key("enter", cx);
    }

    /// Click on a ROM manager row or action: focus it and run the same action as Enter.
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

        let body: AnyElement = match self.view {
            View::Home | View::QuickMenu => self.render_home(cx, &c),
            View::Settings => settings_view(&self.settings_state, &c, cx).into_any_element(),
            View::RomManager => rom_manager_view(&self.rom_manager_state, &c, cx).into_any_element(),
        };

        let mut root = div()
            .id("nano-shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .relative()
            .bg(hex(&c.bg_base))
            .text_color(hex(&c.text_primary))
            .child(body);

        if self.view == View::QuickMenu {
            root = root.child(quick_menu_view(&self.quick_menu_state, &c, cx));
        }
        if let Some(title) = self.launching.as_ref().map(|g| g.title.clone()) {
            root = root.child(components::launch_veil(&title, &c, cx));
        }
        root
    }
}

impl NanoShell {
    fn render_home(
        &mut self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> AnyElement {
        let mut tabs = TabBar::new("ribbons").segmented().selected_index(self.ribbon);
        for (i, label) in RIBBONS.iter().enumerate() {
            tabs = tabs.child(Tab::new().label(*label).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.set_ribbon(i);
                    cx.notify();
                },
            )));
        }

        let mut games_list = div().flex().flex_col().gap_2();
        if self.games.is_empty() {
            games_list = games_list.child(Label::new(
                "No games in library. Import a ROM or scan a folder.",
            ));
        } else {
            for (i, game) in self.games.iter().enumerate() {
                games_list = games_list.child(components::game_card(
                    components::GameCardProps {
                        game: game.clone(),
                        focused: i == self.focused,
                        index: i,
                    },
                    c,
                    cx,
                ));
            }
        }

        let hint = if self.games.is_empty() {
            "Nothing to play yet".to_string()
        } else {
            format!("{} games · {}", self.games.len(), RIBBONS[self.ribbon])
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_8()
            .child(Label::new("Nano"))
            .child(tabs)
            .child(
                div()
                    .id("games-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .child(games_list),
            )
            .child(Label::new(hint))
            .child(components::action_bar(c, cx))
            .into_any_element()
    }
}

pub fn run() {
    let engine = ThemeEngine::load_builtin();
    let theme = engine.active().cloned().expect("no built-in theme loaded");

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
    let db = Arc::new(Mutex::new(conn));

    gpui_kit::application().run(move |cx: &mut App| {
        // Initialize the GPUI Kit layers (component library, theme) before any window.
        gpui_kit::init(cx);
        cx.set_global(Gamepad::new());
        cx.set_global(AudioPlayer::new());
        let twitch_cfg = {
            let lock = config.lock().ok();
            lock.as_deref()
                .unwrap_or(&NanoConfig::default())
                .twitch
                .clone()
        };
        cx.set_global(IgdbClient::new(twitch_cfg.client_id, twitch_cfg.client_secret));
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
            ..Default::default()
        };
        eprintln!("nano: opening window (1280x720)");
        let window_ctx = gpui_kit::open_window(options, cx, move |_, cx| {
            let theme = theme.clone();
            let config = config.clone();
            let db = db.clone();
            cx.new(|cx| NanoShell::new(theme, config, db, cx))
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

/// Map ribbon index to a platform filter for the database query.
fn platform_for_ribbon(index: usize) -> Option<&'static str> {
    match index {
        2 => Some("PS2"),
        3 => Some("PSP"),
        _ => None,
    }
}
