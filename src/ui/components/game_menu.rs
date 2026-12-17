//! In-game Guide menu: shown over Nano while an emulator runs. Offers
//! Resume, Sync now and Quit game. The focused row is highlighted and every row is
//! clickable, so the mouse works while a game runs.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, FontWeight, SharedString};

use crate::ui::components::buttons::hex;
use crate::ui::NanoShell;
use crate::ui::theme::SemanticColorTokens;

type Colors = SemanticColorTokens;

/// Labels for each row, in order. The index is what `handle_key` uses.
pub const ROWS: [&str; 3] = ["Resume", "Sync now", "Quit game"];

/// Fullscreen in-game menu. `focused` is the highlighted row index.
pub fn in_game_menu(
    focused: usize,
    title: &str,
    status: &str,
    c: &Colors,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let rows: Vec<_> = ROWS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let is_focused = i == focused;
            let hover_bg = crate::ui::mix(&c.bg_elevated, &c.text_primary, 0.10);
            let fg = if is_focused { c.on_fill(&c.accent_primary) } else { c.text_primary.clone() };
            let border = if is_focused { c.focus_ring.clone() } else { crate::ui::components::buttons::alpha(&c.bg_base, "00") };
            div()
                .id(("game-menu-row", i))
                .w_full()
                .h(px(64.))
                .px_5()
                .rounded(px(4.))
                .border_3()
                .border_color(hex(&border))
                .flex()
                .items_center()
                .bg(hex(if is_focused { &c.accent_primary } else { &c.bg_elevated }))
                .text_color(hex(&fg))
                .font_weight(FontWeight::MEDIUM)
                .text_size(gpui_kit::rems(22. / 16.))
                .cursor_pointer()
                .when(!is_focused, move |d| d.hover(move |s| s.bg(hex(&hover_bg))))
                .child(SharedString::from(label.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| this.game_menu_click(i, cx)))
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
                .w(px(460.))
                .p_6()
                .rounded(px(4.))
                .bg(hex(&c.bg_surface))
                .border_1()
                .border_color(hex(&c.line()))
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.accent_primary))
                        .child("GAME RUNNING"),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(24. / 16.))
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(format!("Playing {title}"))),
                )
                .children(rows)
                .child(
                    div()
                        .mt_2()
                        .text_size(gpui_kit::rems(16. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child(SharedString::from(status.to_string())),
                )
                .child(
                    div()
                        .pt_1()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .text_color(hex(&c.text_muted))
                        .child("A Select · B Resume game"),
                ),
        )
}
