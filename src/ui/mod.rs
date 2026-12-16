pub mod theme;
pub mod views;
pub mod components;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::core::database;
use crate::core::models::Game;
use crate::emulator::{registry, runner};
use crate::input::gamepad::{Button, Gamepad};
use std::thread;
use gpui::{
    div, prelude::*, px, rgba, App, AsyncApp, Bounds, Context, Div, Entity, FocusHandle, Focusable,
    KeyDownEvent, Rgba, SharedString, Subscription, Window, WindowBounds, WindowOptions, size,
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

/// Root view of the console shell.
pub struct NanoShell {
    theme: NanoTheme,
    db: Arc<Mutex<rusqlite::Connection>>,
    focus: FocusHandle,
    games: Vec<Game>,
    focused: usize,
    ribbon: usize,
    launching: Option<Game>,
    launch_handle: Option<runner::LaunchHandle>,
    stick_dir: Option<StickDir>,
    subscription: Subscription,
}

impl NanoShell {
    fn new(theme: NanoTheme, db: Arc<Mutex<rusqlite::Connection>>, cx: &mut Context<Self>) -> Self {
        let platform = platform_for_ribbon(0);
        let games = Self::load_games(&db, platform);

        // Subscribe once to gamepad updates so controller input drives navigation.
        let subscription = cx.observe_global::<Gamepad>(|this, cx| {
            let (just_pressed, exit_requested, left_stick) = {
                let gp = cx.global::<Gamepad>();
                let s = gp.state();
                (s.just_pressed.clone(), s.exit_requested, s.left_stick)
            };
            let n = this.games.len();
            if n > 0 {
                for btn in &just_pressed {
                    match btn {
                        Button::DPadUp | Button::DPadLeft => {
                            this.focused = this.focused.saturating_sub(1);
                        }
                        Button::DPadDown | Button::DPadRight => {
                            this.focused = (this.focused + 1) % n;
                        }
                        Button::South | Button::Start => {
                            this.launch_focused();
                        }
                        Button::East | Button::Select => {
                            this.launching = None;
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
            db,
            focus: cx.focus_handle(),
            games,
            focused: 0,
            ribbon: 0,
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

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match ev.keystroke.key.as_str() {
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
        cx.notify();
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
        let c = &self.theme.colors;
        let style = &self.theme.style;
        let radius = px(style.card_radius_px);

        let ribbons = RIBBONS.iter().enumerate().map(|(i, label)| {
            let active = i == self.ribbon;
            div()
                .px_4()
                .py_2()
                .rounded(radius)
                .text_color(hex(&c.text_primary))
                .bg(if active { hex(&c.accent_primary) } else { hex(&c.bg_surface) })
                .child(SharedString::from(*label))
        });

        let cards: Vec<Div> = if self.games.is_empty() {
            vec![div()
                .w(px(170.))
                .h(px(260.))
                .rounded(radius)
                .bg(hex(&c.bg_elevated))
                .flex()
                .items_center()
                .justify_center()
                .text_color(hex(&c.text_muted))
                .text_sm()
                .child("Import a ROM to add games")]
        } else {
            self.games
                .iter()
                .enumerate()
                .map(|(i, game)| {
                    components::game_card(
                        components::GameCardProps {
                            game: game.clone(),
                            focused: i == self.focused,
                            index: i,
                        },
                        c,
                    )
                })
                .collect()
        };

        let hint = if self.games.is_empty() {
            "No games in library — import a ROM or scan a folder".to_string()
        } else {
            format!(
                "{} games · {} · arrows/d-pad: move, A/cross: play, B/circle: back",
                self.games.len(),
                RIBBONS[self.ribbon]
            )
        };

        let shell = div()
            .id("nano-shell")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .gap_6()
            .p_8()
            .bg(hex(&c.bg_base))
            .text_color(hex(&c.text_primary))
            .child(div().text_xl().font_weight(gpui::FontWeight::BOLD).child("Nano"))
            .child(div().flex().gap_3().children(ribbons))
            .child(div().flex().gap_4().flex_wrap().children(cards))
            .child(
                div()
                    .mt_auto()
                    .text_color(hex(&c.text_secondary))
                    .child(SharedString::from(hint)),
            )
            .child(components::action_bar(c));

        // Launch veil covers the shell while an emulator starts.
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(hex(&c.bg_base))
            .child(shell);
        if let Some(ref game) = self.launching {
            root = root.child(components::launch_veil(&game.title, c));
        }
        root
    }
}

/// Start the console shell: a fullscreen window styled by the active theme.
pub fn run() {
    let engine = ThemeEngine::load_builtin();
    let theme = engine.active().cloned().expect("no built-in theme loaded");

    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
    let db_path = exe_dir.join("data").join("nano.db");
    let conn = database::open(db_path.to_str().unwrap_or("data/nano.db"))
        .expect("failed to open nano.db");
    let db = Arc::new(Mutex::new(conn));

    gpui_platform::application().run(move |cx: &mut App| {
        cx.set_global(Gamepad::new());
        cx.spawn(|cx: &mut AsyncApp| {
            let app = (&*cx).clone();
            async move {
                let mut gilrs = gilrs::Gilrs::new().ok();
                loop {
                    app.update_global::<Gamepad, ()>(|gp, _app| gp.tick(&mut gilrs));
                    tokio::time::sleep(Duration::from_millis(16)).await;
                }
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1280.), px(720.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Fullscreen(bounds)),
            ..Default::default()
        };
        let _ = cx.open_window(options, move |_, cx| {
            let theme = theme.clone();
            let db = db.clone();
            cx.new(|cx| NanoShell::new(theme, db, cx))
        });
        cx.activate(true);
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
