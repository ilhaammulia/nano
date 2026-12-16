pub mod theme;
pub mod views;
pub mod components;

use gpui::{
    div, prelude::*, px, rgba, App, Bounds, Context, Entity, FocusHandle, Focusable,
    KeyDownEvent, Rgba, SharedString, Window, WindowBounds, WindowOptions, size,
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

/// Root view of the console shell.
pub struct NanoShell {
    theme: NanoTheme,
    focus: FocusHandle,
    ribbon: usize,
    card: usize,
}

impl NanoShell {
    fn new(theme: NanoTheme, cx: &mut Context<Self>) -> Self {
        Self { theme, focus: cx.focus_handle(), ribbon: 0, card: 0 }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match ev.keystroke.key.as_str() {
            "right" => self.card = (self.card + 1) % 12,
            "left" => self.card = self.card.saturating_sub(1),
            "down" => self.ribbon = (self.ribbon + 1) % RIBBONS.len(),
            "up" => self.ribbon = (self.ribbon + RIBBONS.len() - 1) % RIBBONS.len(),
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

        let cards = (0..12).map(|i| {
            let focused = i == self.card;
            div()
                .w(px(160.))
                .h(px(240.))
                .rounded(radius)
                .bg(hex(&c.bg_elevated))
                .border_2()
                .border_color(if focused { hex(&c.focus_ring) } else { hex(&c.bg_elevated) })
                .flex()
                .items_center()
                .justify_center()
                .text_color(hex(&c.text_muted))
                .child(format!("Game {}", i + 1))
        });

        div()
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
            .child(div().text_xl().child("Nano"))
            .child(div().flex().gap_3().children(ribbons))
            .child(div().flex().gap_4().flex_wrap().children(cards))
            .child(
                div()
                    .mt_auto()
                    .text_color(hex(&c.text_secondary))
                    .child("Arrows: move   Up/Down: platform ribbons"),
            )
    }
}

/// Start the console shell: a fullscreen window styled by the active theme.
pub fn run() {
    let engine = ThemeEngine::load_builtin();
    let theme = engine.active().cloned().expect("no built-in theme loaded");

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(720.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Fullscreen(bounds)),
            ..Default::default()
        };
        let _ = cx.open_window(options, move |_, cx| {
            let theme = theme.clone();
            cx.new(|cx| NanoShell::new(theme, cx))
        });
        cx.activate(true);
    });
}

#[allow(dead_code)]
type _ShellEntity = Entity<NanoShell>;
