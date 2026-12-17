//! Bottom bar, console style: a NANO MENU pill on the left, controller hints on the right.
//! Hints are passed in per-screen so they always match the current view. Everything the old
//! button row offered (add games, emulators, ROM manager, settings) lives in the Quick Menu.

use crate::ui::components::buttons::{bar_bg, hex};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, FontWeight};

pub fn action_bar(
    hints: &[(&str, &str)],
    compact: bool,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let menu = div()
        .id("act-menu")
        .flex()
        .items_center()
        .gap_3()
        .cursor_pointer()
        .child(
            div()
                .h(px(40.))
                .px_5()
                .rounded(px(20.))
                .flex()
                .items_center()
                .bg(hex(&c.text_primary))
                .text_color(hex(&c.on_fill(&c.text_primary)))
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::BOLD)
                .child("NANO"),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .child("MENU"),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_quick_menu(cx);
            cx.notify();
        }));
    div()
        .id("action-bar")
        .w_full()
        .h(px(60.))
        .px_6()
        .flex()
        .items_center()
        .justify_between()
        .bg(hex(&bar_bg(c)))
        .child(menu)
        .child(if compact {
            crate::ui::components::steam::hint_row_tight(hints, c).into_any_element()
        } else {
            crate::ui::components::steam::hint_row(hints, c).into_any_element()
        })
}
