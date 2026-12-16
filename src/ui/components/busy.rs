//! Motion helpers: everything is computed from the clock at render time (the shell
//! repaints every 16 ms), so any busy state can animate without extra plumbing.

use crate::ui::components::buttons::hex;
use gpui_kit::prelude::*;
use gpui_kit::px;
use gpui_kit::div;
use std::sync::OnceLock;
use std::time::Instant;

pub fn anim_ms() -> u128 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis()
}

/// "Working..." becomes ".", "..", "..." cycling. Text without a trailing "..." is unchanged.
pub fn dots(text: &str) -> String {
    match text.strip_suffix("...") {
        Some(base) => {
            let n = (anim_ms() / 400 % 3) as usize + 1;
            format!("{base}{}", ".".repeat(n))
        }
        None => text.to_string(),
    }
}

/// A sliding segment on a track, for work with no known length. `width` is in pixels.
pub fn sliding_bar(width: f32, height: f32, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    let seg = width * 0.3;
    let t = (anim_ms() % 1400) as f32 / 1400.0;
    let x = -seg + (width + seg) * t;
    div()
        .relative()
        .w(px(width))
        .h(px(height))
        .rounded(px(height / 2.))
        .overflow_hidden()
        .bg(hex(&c.bg_base))
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(x))
                .w(px(seg))
                .h_full()
                .rounded(px(height / 2.))
                .bg(hex(&c.accent_secondary)),
        )
}

/// Thin full-width bar under the title strip while anything is working.
pub fn global_busy_bar(width: f32, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    sliding_bar(width.max(200.), 3., c)
}
