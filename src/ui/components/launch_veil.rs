//! Phase 1 component: fullscreen launch veil shown while an emulator starts.

use gpui_kit::prelude::*;
use gpui_kit::{div, rgba, FontWeight, Rgba, SharedString};

fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

pub fn launch_veil(title: &str, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    div()
        .id("launch-veil")
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_overlay))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .text_color(hex(&c.text_primary))
        .child(div().text_2xl().font_weight(FontWeight::BOLD).child("Launching"))
        .child(div().mt_2().text_lg().child(SharedString::from(title)))
        .child(
            div()
                .mt_6()
                .text_color(hex(&c.text_secondary))
                .text_sm()
                .child("Press Guide + Start (or L3 + R3) to exit"),
        )
}
