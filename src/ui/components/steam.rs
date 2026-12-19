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
                |this, _, _, cx| this.go_back(cx),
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

/// Compact modern alert pill for inline feedback (empty text keeps height so layout never jumps).
pub fn status_line(text: &str, c: &Colors) -> impl IntoElement {
    if text.trim().is_empty() {
        return div().h(px(28.));
    }
    let msg = crate::ui::components::busy::dots(text);
    let kind = crate::ui::components::notifications::infer_kind(&msg);
    let (glyph, tone) = match kind {
        crate::ui::components::notifications::NotificationKind::Info => ("i", &c.accent_primary),
        crate::ui::components::notifications::NotificationKind::Success => ("✓", &c.status_success),
        crate::ui::components::notifications::NotificationKind::Warning => ("!", &c.status_warning),
        crate::ui::components::notifications::NotificationKind::Error => ("×", &c.status_danger),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_3()
        .py(px(5.))
        .rounded(px(8.))
        .bg(hex(&crate::ui::components::buttons::alpha(tone, "1f")))
        .border_1()
        .border_color(hex(&crate::ui::components::buttons::alpha(tone, "4d")))
        .child(
            div()
                .size(px(18.))
                .flex_none()
                .rounded(px(9.))
                .bg(hex(&crate::ui::components::buttons::alpha(tone, "33")))
                .flex()
                .items_center()
                .justify_center()
                .text_size(gpui_kit::rems(11. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(tone))
                .child(glyph),
        )
        .child(
            div()
                .min_w_0()
                .text_size(gpui_kit::rems(13. / 16.))
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(msg)),
        )
}

/// A controller glyph in a solid circle plus its meaning in capitals, e.g. (A) SELECT.
pub fn hint(glyph: &str, text: &str, c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .min_w(px(28.))
                .h(px(28.))
                .px_1p5()
                .rounded(px(14.))
                .bg(hex(&c.text_primary))
                .text_color(hex(&c.on_fill(&c.text_primary)))
                .text_size(gpui_kit::rems(13. / 16.))
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(SharedString::from(glyph.to_string())),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(13. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(text.to_uppercase())),
        )
}

/// Compact hint for narrow windows: smaller glyph and label, tighter spacing.
pub fn hint_compact(glyph: &str, text: &str, c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1p5()
        .child(
            div()
                .min_w(px(24.))
                .h(px(24.))
                .px_1p5()
                .rounded(px(12.))
                .bg(hex(&c.text_primary))
                .text_color(hex(&c.on_fill(&c.text_primary)))
                .text_size(gpui_kit::rems(12. / 16.))
                .font_weight(FontWeight::BOLD)
                .flex()
                .items_center()
                .justify_center()
                .child(SharedString::from(glyph.to_string())),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(12. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(text.to_uppercase())),
        )
}

/// Compact hint row used on narrow windows and denser footers.
pub fn hint_row_tight(hints: &[(&str, &str)], c: &Colors) -> impl IntoElement {
    let mut row = div().flex().items_center().gap_3();
    for (glyph, text) in hints {
        row = row.child(hint_compact(glyph, text, c));
    }
    row
}

/// Row of controller hints for the bottom of a screen.
pub fn hint_row(hints: &[(&str, &str)], c: &Colors) -> impl IntoElement {
    let mut row = div().flex().items_center().gap_5().pr_4();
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
/// a lighter band with the big title (and a Back button for the mouse), then the dark body.
/// Status messages float as a modern notification badge in the bottom right.
pub fn page(
    title: &str,
    status: &str,
    body: impl IntoElement,
    c: &Colors,
    cx: &mut Context<NanoShell>,
) -> Div {
    let mut root = div()
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(hex(&c.bg_base))
        .child(
            div()
                .w_full()
                .flex_none()
                .px_8()
                .pt_6()
                .pb_3()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(crate::ui::components::console::eyebrow("NANO · SYSTEM", c))
                        .child(
                            div()
                                .text_size(gpui_kit::rems(38. / 16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&c.text_primary))
                                .child(SharedString::from(title.to_string())),
                        ),
                )
                .children((!matches!(title, "Settings" | "Emulators" | "Saves")).then(|| {
                    pill_button("page-back", "←  Back", false, c, cx)
                        .on_click(cx.listener(|this, _, _, cx| this.go_back(cx)))
                })),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .px_8()
                .pt_3()
                .pb_4()
                .flex()
                .flex_col()
                .child(div().flex_1().min_h_0().flex().flex_col().child(body)),
        );

    if !status.trim().is_empty() {
        let msg = crate::ui::components::busy::dots(status);
        let kind = crate::ui::components::notifications::infer_kind(&msg);
        root = root.child(
            div()
                .absolute()
                .bottom(px(18.))
                .right(px(24.))
                .child(
                    crate::ui::components::notifications::toast(
                        0x57EA_0001,
                        kind,
                        &msg,
                        None,
                        c,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.dismiss_page_status();
                        cx.notify();
                    })),
                ),
        );
    }

    root
}
