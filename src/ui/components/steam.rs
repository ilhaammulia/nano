//! SteamOS-style building blocks shared by every screen: header with a Back
//! button, status line, and the controller hint row.

use crate::ui::components::buttons::{hex, pill_button};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, Div, FontWeight, SharedString};

type Colors = crate::ui::theme::SemanticColorTokens;

/// Screen title with a clickable Back button.
pub fn screen_header(title: &str, c: &Colors, cx: &mut Context<NanoShell>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_4()
        .pb_4()
        .child(
            pill_button("hdr-back", "←  Back", false, c, cx).on_click(cx.listener(
                |this, _, _, cx| this.go_home(cx),
            )),
        )
        .child(
            div()
                .font_family("Georgia")
                .text_size(gpui_kit::rems(36. / 16.))
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(title.to_string())),
        )
}

/// One line of feedback text (empty text keeps the height so layout never jumps).
pub fn status_line(text: &str, c: &Colors) -> impl IntoElement {
    div()
        .h(px(28.))
        .text_color(hex(&c.accent_secondary))
        .child(SharedString::from(crate::ui::components::busy::dots(text)))
}

/// A controller glyph chip plus its meaning, e.g. (A) Select.
pub fn hint(glyph: &str, text: &str, c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .min_w(px(28.))
                .h(px(28.))
                .px_2()
                .rounded(px(14.))
                .bg(hex(&c.bg_surface))
                .border_1()
                .border_color(hex(&c.line()))
                .text_color(hex(&c.text_primary))
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(SharedString::from(glyph.to_string())),
        )
        .child(
            div()
                .text_sm()
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(text.to_string())),
        )
}

/// Row of controller hints for the bottom of a screen.
pub fn hint_row(hints: &[(&str, &str)], c: &Colors) -> impl IntoElement {
    let mut row = div().flex().items_center().gap_5();
    for (glyph, text) in hints {
        row = row.child(hint(glyph, text, c));
    }
    row
}

/// Footer used by sub screens: hint row on a surface bar.
pub fn footer(hints: &[(&str, &str)], c: &Colors) -> impl IntoElement {
    div()
        .w_full()
        .px_8()
        .py_3()
        .bg(hex(&c.bg_surface))
        .border_t_1()
        .border_color(hex(&c.line()))
        .child(hint_row(hints, c))
}
