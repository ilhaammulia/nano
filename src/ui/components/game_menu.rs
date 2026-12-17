//! In-game Guide menu: shown over Nano while an emulator runs. Offers
//! Resume, Sync now and Quit game. The focused row is highlighted.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, FontWeight, SharedString};

use crate::ui::components::buttons::hex;
use crate::ui::theme::SemanticColorTokens;

type Colors = SemanticColorTokens;

/// Labels for each row, in order. The index is what `handle_key` uses.
pub const ROWS: [&str; 3] = ["Resume", "Sync now", "Quit game"];

/// Fullscreen in-game menu. `focused` is the highlighted row index.
pub fn in_game_menu(focused: usize, title: &str, status: &str, c: &Colors) -> impl IntoElement {
    let rows: Vec<_> = ROWS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let is_focused = i == focused;
            div()
                .w_full()
                .h(px(48.))
                .px_4()
                .rounded(px(10.))
                .flex()
                .items_center()
                .bg(if is_focused { hex(&c.accent_primary) } else { hex(&c.bg_elevated) })
                .text_color(hex(&c.text_primary))
                .font_weight(FontWeight::BOLD)
                .text_size(gpui_kit::rems(18. / 16.))
                .child(SharedString::from(label.to_string()))
        })
        .collect();

    div()
        .id("in-game-menu")
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_base))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(420.))
                .p_6()
                .rounded(px(16.))
                .bg(hex(&c.bg_surface))
                .border_1()
                .border_color(hex(&c.line()))
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_color(hex(&c.text_secondary))
                        .text_sm()
                        .child(SharedString::from(format!("Playing {title}"))),
                )
                .children(rows)
                .child(
                    div()
                        .mt_2()
                        .text_xs()
                        .text_color(hex(&c.text_secondary))
                        .child(SharedString::from(status.to_string())),
                ),
        )
}
