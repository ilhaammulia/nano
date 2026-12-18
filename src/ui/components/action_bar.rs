//! Bottom bar, console style: a soft Menu pill and Library shortcut on the left, controller
//! hints on the right. It is transparent (no band, no border), floating over the backdrop.
//! Hints are passed in per-screen so they always match the current view. Everything the old
//! button row offered (add games, emulators, ROM manager, settings) lives in the Quick Menu.

use crate::ui::components::buttons::{alpha, hex};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, FontWeight, SharedString};

fn pill_shell(id: gpui_kit::ElementId, c: &crate::ui::theme::SemanticColorTokens) -> gpui_kit::Stateful<gpui_kit::Div> {
    let hover_bg = crate::ui::mix(&c.bg_elevated, &c.text_primary, 0.10);
    let hover_border = c.accent_secondary.clone();
    div()
        .id(id)
        .h(px(40.))
        .pl_2()
        .pr_4()
        .rounded(px(20.))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(hex(&alpha(&c.bg_elevated, "d9")))
        .border_1()
        .border_color(hex(&alpha(&c.line(), "cc")))
        .text_color(hex(&c.text_primary))
        .text_size(gpui_kit::rems(15. / 16.))
        .font_weight(FontWeight::BOLD)
        .hover(move |s| s.bg(hex(&hover_bg)).border_color(hex(&hover_border)))
}

fn key_cap(glyph: &str, c: &crate::ui::theme::SemanticColorTokens) -> gpui_kit::Div {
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
        .child(SharedString::from(glyph.to_string()))
}

pub fn action_bar(
    hints: &[(&str, &str)],
    compact: bool,
    show_library: bool,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let menu = pill_shell("act-menu".into(), c)
        .child(key_cap("≡", c))
        .child("MENU")
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_quick_menu(cx);
            cx.notify();
        }));
    let pad_type = crate::ui::components::glyphs::detect_controller_type(
        &cx.global::<crate::input::gamepad::Gamepad>().state().controller_name,
    );
    let lib_glyph = crate::ui::components::glyphs::hint_key_glyph("X", pad_type);
    let library = pill_shell("act-library".into(), c)
        .child(key_cap(&lib_glyph, c))
        .child("LIBRARY")
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_library(cx);
        }));
    let mut left = div().flex().items_center().gap_3().px_5().child(menu);
    if show_library {
        left = left.child(library);
    }
    div()
        .id("action-bar")
        .w_full()
        .h(px(58.))
        .px_2()
        .flex()
        .items_center()
        .justify_between()
        .child(left)
        .child(if compact {
            crate::ui::components::steam::hint_row_tight(hints, c).into_any_element()
        } else {
            crate::ui::components::steam::hint_row(hints, c).into_any_element()
        })
}
