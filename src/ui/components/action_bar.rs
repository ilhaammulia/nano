//! Bottom bar, console style: a quiet Menu button and Library shortcut on the left, controller
//! hints on the right. It is transparent (no band, no border), floating over the backdrop.
//! Hints are passed in per-screen so they always match the current view. Everything the old
//! button row offered (add games, emulators, ROM manager, settings) lives in the Quick Menu.

use crate::ui::components::buttons::hex;
use crate::ui::components::steam::key_cap;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, FontWeight};

fn quiet_button(id: &'static str, c: &crate::ui::theme::SemanticColorTokens) -> gpui_kit::Stateful<gpui_kit::Div> {
    let hover = c.soft();
    div()
        .id(id)
        .h(px(36.))
        .px_2()
        .rounded(px(10.))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .text_color(hex(&c.text_secondary))
        .text_size(gpui_kit::rems(13. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .hover(move |s| s.bg(hex(&hover)))
}

pub fn action_bar(
    hints: &[(&str, &str)],
    compact: bool,
    show_library: bool,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let menu = quiet_button("act-menu", c)
        .child(key_cap("≡", c))
        .child("Menu")
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_quick_menu(cx);
            cx.notify();
        }));
    let pad_type = crate::ui::components::glyphs::current_type(
        cx.global::<crate::input::gamepad::Gamepad>().state(),
    );
    let lib_glyph = crate::ui::components::glyphs::hint_key_glyph("X", pad_type);
    let library = quiet_button("act-library", c)
        .child(key_cap(&lib_glyph, c))
        .child("Library")
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_library(cx);
        }));
    let mut left = div().flex().items_center().gap_1().px_4().child(menu);
    if show_library {
        left = left.child(library);
    }
    div()
        .id("action-bar")
        .w_full()
        .h(px(48.))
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
