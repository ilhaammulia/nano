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
    show_library: bool,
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
    let pad_type = crate::ui::components::glyphs::detect_controller_type(
        &cx.global::<crate::input::gamepad::Gamepad>().state().controller_name,
    );
    let lib_glyph = crate::ui::components::glyphs::hint_key_glyph("X", pad_type);
    let library = div()
        .id("act-library")
        .h(px(40.))
        .pl_2()
        .pr_4()
        .rounded(px(20.))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(hex(&crate::ui::components::buttons::alpha(&c.text_primary, "1a")))
        .border_1()
        .border_color(hex(&c.line()))
        .text_color(hex(&c.text_primary))
        .text_size(gpui_kit::rems(16. / 16.))
        .font_weight(FontWeight::BOLD)
        .hover({
            let bg = c.accent_primary.clone();
            let fg = c.on_fill(&c.accent_primary);
            move |s| s.bg(hex(&bg)).border_color(hex(&bg)).text_color(hex(&fg))
        })
        .child(
            div()
                .min_w(px(26.))
                .h(px(26.))
                .px_1p5()
                .rounded(px(13.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&c.text_primary))
                .text_color(hex(&c.on_fill(&c.text_primary)))
                .text_size(gpui_kit::rems(13. / 16.))
                .font_weight(FontWeight::BOLD)
                .child(lib_glyph),
        )
        .child("LIBRARY")
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_library(cx);
        }));
    let mut left = div().flex().items_center().gap_4().child(menu);
    if show_library {
        left = left.child(library);
    }
    div()
        .id("action-bar")
        .w_full()
        .h(px(64.))
        .px_6()
        .flex()
        .items_center()
        .justify_between()
        .border_t_1()
        .border_color(hex(&crate::ui::components::buttons::alpha(&c.line(), "99")))
        .bg(hex(&crate::ui::components::buttons::alpha(&bar_bg(c), "f2")))
        .child(left)
        .child(if compact {
            crate::ui::components::steam::hint_row_tight(hints, c).into_any_element()
        } else {
            crate::ui::components::steam::hint_row(hints, c).into_any_element()
        })
}
