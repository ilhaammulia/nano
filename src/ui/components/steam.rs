//! SteamOS-style building blocks shared by every screen: header with a Back
//! button, status line, and the controller hint row.

use crate::ui::components::buttons::{hex, pill_button, zone_top};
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

/// A controller glyph in a solid circle plus its meaning in capitals, e.g. (A) SELECT.
pub fn hint(glyph: &str, text: &str, c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .min_w(px(36.))
                .h(px(36.))
                .px_2()
                .rounded(px(18.))
                .bg(hex(&c.text_primary))
                .text_color(hex(&c.on_fill(&c.text_primary)))
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(SharedString::from(glyph.to_string())),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(text.to_uppercase())),
        )
}

/// Compact hint for narrow windows: smaller glyph and label, tighter spacing.
pub fn hint_compact(glyph: &str, text: &str, c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .min_w(px(30.))
                .h(px(30.))
                .px_2()
                .rounded(px(15.))
                .bg(hex(&c.text_primary))
                .text_color(hex(&c.on_fill(&c.text_primary)))
                .text_size(gpui_kit::rems(16. / 16.))
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(SharedString::from(glyph.to_string())),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(16. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(text.to_uppercase())),
        )
}

/// Compact hint row used on narrow windows and denser footers.
pub fn hint_row_tight(hints: &[(&str, &str)], c: &Colors) -> impl IntoElement {
    let mut row = div().flex().items_center().gap_4();
    for (glyph, text) in hints {
        row = row.child(hint_compact(glyph, text, c));
    }
    row
}

/// Row of controller hints for the bottom of a screen.
pub fn hint_row(hints: &[(&str, &str)], c: &Colors) -> impl IntoElement {
    let mut row = div().flex().items_center().gap_8();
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
        .bg(hex(&crate::ui::components::buttons::bar_bg(c)))
        .child(hint_row(hints, c))
}

/// Console page frame shared by Settings, Emulators, Saves and the other full screens:
/// a lighter band with the big title (and a Back button for the mouse), then the dark body
/// with the content and one status line. Controller hints live in the global bottom bar.
pub fn page(
    title: &str,
    status: &str,
    body: impl IntoElement,
    c: &Colors,
    cx: &mut Context<NanoShell>,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(hex(&c.bg_base))
        .child(
            div()
                .w_full()
                .flex_none()
                .px_8()
                .pb_5()
                .flex()
                .items_center()
                .justify_between()
                .bg(hex(&zone_top(c)))
                .child(
                    div()
                        .text_size(gpui_kit::rems(40. / 16.))
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(title.to_string())),
                )
                .child(pill_button("page-back", "Back", false, c, cx).on_click(cx.listener(
                    |this, _, _, cx| this.go_home(cx),
                ))),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .px_8()
                .pt_5()
                .flex()
                .flex_col()
                .child(div().flex_1().min_h_0().flex().flex_col().child(body))
                .child(status_line(status, c)),
        )
}
