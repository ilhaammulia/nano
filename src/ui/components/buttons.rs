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

/// Solid accent fill (the main call to action).
fn solid(id: impl Into<gpui_kit::ElementId>, c: &Colors) -> Stateful<Div> {
    let hover = crate::ui::mix(&c.accent_primary, &c.text_primary, 0.12);
    let fg = c.on_fill(&c.accent_primary);
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(10.))
        .bg(hex(&c.accent_primary))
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
        .h(px(44.))
        .px_5()
        .child(
            div()
                .text_size(gpui_kit::rems(16. / 16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&fg))
                .child(label.into()),
        )
}

/// Quiet secondary button on a soft fill; `selected` fills it with the accent.
pub fn pill_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    c: &Colors,
    _cx: &App,
) -> Stateful<Div> {
    let label = div()
        .text_size(gpui_kit::rems(15. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .child(label.into());
    if selected {
        return solid(id, c).h(px(40.)).px_4().child(label);
    }
    let hover_bg = c.soft_hover();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(40.))
        .px_4()
        .rounded(px(10.))
        .bg(hex(&c.soft()))
        .text_color(hex(&c.text_primary))
        .cursor_pointer()
        .hover(move |s| s.bg(hex(&hover_bg)))
        .child(label)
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
    let focused_bg = c.focus_fill();
    let bg = if focused { &focused_bg } else { &c.bg_surface };
    let hover_bg = if focused { focused_bg.clone() } else { c.bg_elevated.clone() };
    let fg = c.text_primary.clone();
    let raw_detail = crate::ui::components::busy::dots(&detail.into().to_string());
    let shown_detail = shorten_middle(&raw_detail, 48);
    // A short detail such as "PSP" stays whole and a long title gives way to it.
    let short_detail = shown_detail.chars().count() <= 20;
    let transparent = alpha(&c.bg_base, "00");
    div()
        .id(id)
        .relative()
        .left(px(if focused { (1.0 - pop) * 10.0 } else { 0.0 }))
        .w_full()
        .h(px(54.))
        .px_4()
        .flex()
        .items_center()
        .rounded(px(10.))
        .bg(hex(bg))
        .border_2()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&transparent) })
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
                        .when(!short_detail, |d| d.flex_none())
                        .min_w_0()
                        .truncate()
                        .text_size(gpui_kit::rems(16. / 16.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.into()),
                )
                .child(
                    div()
                        .when(short_detail, |d| d.flex_none())
                        .min_w_0()
                        .truncate()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child(SharedString::from(shown_detail)),
                ),
        )
}

/// Filter tab with an optional quiet count, e.g. "Favorites 3". The active tab gets a soft fill.
pub fn chip_tab(
    id: impl Into<gpui_kit::ElementId>,
    label: &str,
    count: Option<usize>,
    active: bool,
    c: &Colors,
) -> Stateful<Div> {
    let hover = c.text_primary.clone();
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(34.))
        .px_3()
        .rounded(px(9.))
        .text_size(gpui_kit::rems(14. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .when(active, |d| d.bg(hex(&c.soft_hover())).text_color(hex(&c.text_primary)))
        .when(!active, |d| {
            d.text_color(hex(&c.text_secondary)).hover(move |s| s.text_color(hex(&hover)))
        })
        .child(SharedString::from(label.to_string()))
        .when_some(count, |d, n| {
            let tone = if active { &c.text_secondary } else { &c.text_muted };
            d.child(div().text_color(hex(tone)).child(SharedString::from(n.to_string())))
        })
}

/// Square button holding one icon.
pub fn icon_button(
    id: impl Into<gpui_kit::ElementId>,
    glyph: crate::ui::components::icons::Icon,
    tint: &str,
    c: &Colors,
) -> Stateful<Div> {
    let hover = c.soft_hover();
    div()
        .id(id)
        .size(px(44.))
        .flex_none()
        .rounded(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .bg(hex(&c.soft()))
        .cursor_pointer()
        .hover(move |s| s.bg(hex(&hover)))
        .child(crate::ui::components::icons::icon(glyph, 19., tint))
}

/// Round on/off switch: accent track when on, quiet track when off.
pub fn toggle(on: bool, c: &Colors) -> Div {
    let (track, knob) = if on {
        (c.accent_primary.clone(), "#FFFFFF".to_string())
    } else {
        (crate::ui::mix(&c.bg_surface, &c.text_primary, 0.20), c.text_secondary.clone())
    };
    div()
        .w(px(42.))
        .h(px(24.))
        .p(px(3.))
        .flex_none()
        .rounded(px(12.))
        .bg(hex(&track))
        .flex()
        .when(on, |d| d.justify_end())
        .child(div().size(px(18.)).rounded(px(9.)).bg(hex(&knob)))
}
