//! Shared button helpers that take their colors from the Nano theme.
//! Flat design: surfaces and 1px borders instead of shadows. The primary action is a
//! solid accent fill, secondary actions are outlined, and the focused item gets a bright
//! 3px focus ring. Corners are a boxy 4px.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgba, App, FontWeight, Rgba, SharedString, Stateful, Div};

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
fn solid(c: &Colors) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(hex(&c.accent_primary))
        .border_1()
        .border_color(hex(&alpha(&c.text_primary, "26")))
        .text_color(hex(&c.on_fill(&c.accent_primary)))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
}

/// The big call-to-action button (Play), accent colored.
pub fn primary_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    c: &Colors,
    _cx: &App,
) -> Stateful<Div> {
    let hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.12);
    solid(c)
        .id(id)
        .h(px(48.))
        .px_6()
        .text_size(gpui_kit::rems(20. / 16.))
        .hover(move |s| s.bg(hex(&hover)))
        .child(label.into())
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
        let hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.12);
        return solid(c)
            .id(id)
            .h(px(40.))
            .px_4()
            .text_size(gpui_kit::rems(18. / 16.))
            .hover(move |s| s.bg(hex(&hover)))
            .child(label.into());
    }
    let hover_bg = c.bg_elevated.clone();
    let hover_fg = c.text_primary.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(40.))
        .px_4()
        .rounded(px(4.))
        .border_1()
        .border_color(hex(&c.line()))
        .text_color(hex(&c.text_primary))
        .text_size(gpui_kit::rems(18. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.bg(hex(&hover_bg)).text_color(hex(&hover_fg)))
        .child(label.into())
}

/// Tab: muted text, the active tab is bright with a 2px accent underline.
pub fn tab_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    c: &Colors,
    _cx: &App,
) -> Stateful<Div> {
    let hover = c.text_primary.clone();
    div()
        .id(id)
        .h(px(40.))
        .px_3()
        .flex()
        .items_center()
        .border_b_2()
        .border_color(if active { hex(&c.accent_secondary) } else { hex(&alpha(&c.bg_base, "00")) })
        .text_color(if active { hex(&c.text_primary) } else { hex(&c.text_muted) })
        .text_size(gpui_kit::rems(18. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |s| s.text_color(hex(&hover)))
        .child(label.into())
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
    let hover_bg = c.bg_elevated.clone();
    let pop = if focused { crate::ui::components::motion::focus_pop(scope, index, 150) } else { 1.0 };
    let focused_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.18 + 0.22 * (1.0 - pop));
    div()
        .id(id)
        .relative()
        .left(px(if focused { (1.0 - pop) * 10.0 } else { 0.0 }))
        .w_full()
        .h(px(64.))
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .rounded(px(4.))
        .bg(if focused { hex(&focused_bg) } else { hex(&c.bg_surface) })
        .border_3()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&alpha(&c.bg_base, "00")) })
        .when(focused, |d| d.shadow_md())
        .text_color(hex(&c.text_primary))
        .cursor_pointer()
        .when(!focused, move |d| d.hover(move |s| s.bg(hex(&hover_bg))))
        .child(
            div()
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
                .child(SharedString::from(crate::ui::components::busy::dots(&detail.into().to_string()))),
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
    let (bg, fg) = if active && solid {
        (hex(&c.text_primary), hex(&c.on_fill(&c.text_primary)))
    } else if active {
        (hex(&c.bg_elevated), hex(&c.text_primary))
    } else {
        (hex(&alpha(&c.bg_base, "00")), hex(&c.text_secondary))
    };
    let hover = c.text_primary.clone();
    div()
        .id(id)
        .h(px(48.))
        .px_5()
        .gap_3()
        .flex()
        .items_center()
        .rounded(px(24.))
        .bg(bg)
        .text_color(fg)
        .text_size(gpui_kit::rems(20. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .when(!active, move |d| d.hover(move |s| s.text_color(hex(&hover))))
        .child(SharedString::from(label.to_uppercase()))
        .when_some(count, |d, n| {
            if solid {
                d.child(div().text_color(if active { fg } else { hex(&c.text_muted) }).child(SharedString::from(n.to_string())))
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
        })
}
