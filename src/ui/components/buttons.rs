//! Nano's flat button primitives built on `Stateful<Div>` to avoid the double-hover
//! panic in `gpui-base 1.0.0` + `gpui-component 1.0.0` (`hover style already set`).

use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgba, App, Div, FontWeight, Rgba, SharedString, Stateful};

type Colors = crate::ui::theme::SemanticColorTokens;

/// Parse "#RRGGBB" or "#RRGGBBAA" into a color. Falls back to magenta when invalid.
pub fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

/// Same color with a hex alpha suffix, e.g. ("#FFFFFF", "26").
pub fn alpha(color: &str, a: &str) -> String {
    format!("{}{}", &color[..color.len().min(7)], a)
}

/// Solid accent fill with a faint light border (the main call to action).
fn solid(id: impl Into<gpui_kit::ElementId>, c: &Colors) -> Stateful<Div> {
    let hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.12);
    let fg = c.on_fill(&c.accent_primary);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .bg(hex(&c.accent_primary))
        .border_1()
        .border_color(hex(&alpha(&c.text_primary, "26")))
        .text_color(hex(&fg))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(hex(&hover)).text_color(hex(&fg)))
}

/// The big call-to-action button (Play), accent colored.
pub fn primary_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    c: &Colors,
    _cx: &App,
) -> Stateful<Div> {
    let fg = c.on_fill(&c.accent_primary);
    solid(id, c)
        .h(px(48.))
        .px_6()
        .child(
            div()
                .text_size(gpui_kit::rems(20. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hex(&fg))
                .child(label.into()),
        )
}

/// Outlined secondary button; `selected` fills it with the accent.
pub fn pill_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    c: &Colors,
    _cx: &App,
) -> Stateful<Div> {
    if selected {
        let fg = c.on_fill(&c.accent_primary);
        return solid(id, c)
            .h(px(40.))
            .px_4()
            .child(
                div()
                    .text_size(gpui_kit::rems(18. / 16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(&fg))
                    .child(label.into()),
            );
    }
    let transparent = alpha(&c.bg_base, "00");
    let hover_bg = c.bg_elevated.clone();
    let fg = c.text_primary.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(40.))
        .px_4()
        .rounded(px(10.))
        .bg(hex(&transparent))
        .border_1()
        .border_color(hex(&c.line()))
        .text_color(hex(&fg))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(hex(&hover_bg)).text_color(hex(&fg)))
        .child(
            div()
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .child(label.into()),
        )
}

/// Tab: muted text, the active tab is bright with a 2px accent underline.
pub fn tab_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    c: &Colors,
    _cx: &App,
) -> Stateful<Div> {
    let transparent = alpha(&c.bg_base, "00");
    let fg = if active { &c.text_primary } else { &c.text_muted };
    let hover_fg = c.text_primary.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(40.))
        .px_3()
        .bg(hex(&transparent))
        .border_b_2()
        .border_color(if active { hex(&c.accent_secondary) } else { hex(&transparent) })
        .text_color(hex(fg))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.text_color(hex(&hover_fg)))
        .child(
            div()
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .child(label.into()),
        )
}

/// A themed button. `active` marks the focused or selected item.
#[allow(dead_code)]
pub fn nano_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    c: &Colors,
    cx: &App,
) -> Stateful<Div> {
    pill_button(id, label, active, c, cx)
}

/// Trim the middle of a long string (such as a file path) so both the start and
/// the end (e.g. drive/folder and executable name) remain visible.
pub fn shorten_middle(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars || max_chars <= 5 {
        return text.to_string();
    }
    let keep = max_chars - 3;
    let head_len = (keep * 2) / 5;
    let tail_len = keep - head_len;
    let head: String = text.chars().take(head_len).collect();
    let tail: String = text.chars().skip(total - tail_len).collect();
    format!("{head}...{tail}")
}

/// A full-width menu row: title on the left, value on the right. The focused row
/// gets a brighter surface and the focus ring, and eases in when focus arrives
/// (`scope` names the list, `index` is this row's position in it).
pub fn row_button(
    scope: &'static str,
    index: usize,
    id: impl Into<gpui_kit::ElementId>,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    focused: bool,
    c: &Colors,
    _cx: &App,
) -> Stateful<Div> {
    let pop = if focused { crate::ui::components::motion::focus_pop(scope, index, 150) } else { 1.0 };
    let focused_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.18 + 0.22 * (1.0 - pop));
    let bg = if focused { &focused_bg } else { &c.bg_surface };
    let hover_bg = if focused { focused_bg.clone() } else { c.bg_elevated.clone() };
    let fg = c.text_primary.clone();
    let raw_detail = crate::ui::components::busy::dots(&detail.into().to_string());
    let shown_detail = shorten_middle(&raw_detail, 48);
    let transparent = alpha(&c.bg_base, "00");
    div()
        .id(id)
        .relative()
        .left(px(if focused { (1.0 - pop) * 10.0 } else { 0.0 }))
        .w_full()
        .h(px(64.))
        .px_4()
        .flex()
        .items_center()
        .rounded(px(10.))
        .bg(hex(bg))
        .border_3()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&transparent) })
        .when(focused, |d| d.shadow_md())
        .text_color(hex(&fg))
        .cursor_pointer()
        .hover(move |s| s.bg(hex(&hover_bg)).text_color(hex(&fg)))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex_none()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(gpui_kit::rems(24. / 16.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.into()),
                )
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(gpui_kit::rems(20. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child(SharedString::from(shown_detail)),
                ),
        )
}

/// Lighter band behind the top bar and the Home hero (the dark shelf below uses bg_base).
pub fn zone_top(c: &Colors) -> String {
    crate::ui::mix(&c.bg_surface, &c.text_primary, 0.12)
}

/// Near-black strip for the bottom bar, tinted by the theme's base color.
pub fn bar_bg(c: &Colors) -> String {
    crate::ui::mix(&c.bg_base, "#000000", 0.55)
}

/// Pill tab with an optional count bubble, like WHAT'S NEW (3) / INSTALLED 10.
/// `solid` fills the active tab with the text color (Library); otherwise it gets a soft
/// elevated fill (Home).
pub fn chip_tab(
    id: impl Into<gpui_kit::ElementId>,
    label: &str,
    count: Option<usize>,
    active: bool,
    solid: bool,
    c: &Colors,
) -> Stateful<Div> {
    let transparent = alpha(&c.bg_base, "00");
    let (bg, fg) = if active && solid {
        (hex(&c.text_primary), hex(&c.on_fill(&c.text_primary)))
    } else if active {
        (hex(&c.bg_elevated), hex(&c.text_primary))
    } else {
        (hex(&transparent), hex(&c.text_secondary))
    };
    let hover = c.text_primary.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(48.))
        .px_5()
        .rounded(px(24.))
        .bg(bg)
        .text_color(fg)
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .text_size(gpui_kit::rems(20. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .child(SharedString::from(label.to_uppercase()))
                .when_some(count, |d, n| {
                    if solid {
                        d.child(
                            div()
                                .text_color(if active { fg } else { hex(&c.text_muted) })
                                .child(SharedString::from(n.to_string())),
                        )
                    } else {
                        d.child(
                            div()
                                .min_w(px(28.))
                                .h(px(28.))
                                .px_2()
                                .rounded(px(14.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(hex(&c.accent_primary))
                                .text_color(hex(&c.on_fill(&c.accent_primary)))
                                .text_size(gpui_kit::rems(18. / 16.))
                                .child(SharedString::from(n.to_string())),
                        )
                    }
                }),
        )
        .when(!active, move |d| {
            d.hover(move |s| s.text_color(hex(&hover)))
        })
}
