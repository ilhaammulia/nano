//! Phase 1 component: bottom action bar with controller glyph hints.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgba, Rgba, SharedString};

fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

pub fn action_bar(c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    div()
        .id("action-bar")
        .mt_auto()
        .flex()
        .gap_4()
        .px_4()
        .py_2()
        .bg(hex(&c.bg_surface))
        .rounded(px(10.))
        .text_color(hex(&c.text_secondary))
        .text_sm()
        .child(hint("A / Cross", "Play", c))
        .child(hint("B / Circle", "Back", c))
        .child(hint("D-pad", "Move", c))
        .child(hint("Mode + Start", "Exit", c))
}

fn hint(button: &str, action: &str, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    div()
        .flex()
        .gap_1()
        .items_center()
        .child(div().bg(hex(&c.bg_elevated)).px_2().py_0p5().rounded(px(4.)).text_color(hex(&c.accent_primary)).text_xs().child(SharedString::from(button)))
        .child(SharedString::from(action))
}
