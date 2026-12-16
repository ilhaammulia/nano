//! Shared GPUI Kit button helpers that take their colors from the Nano theme.
//! The look follows SteamOS gaming mode: dark surfaces, a bright accent for the
//! focused item, big rounded targets.

use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::component::Selectable;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, App, FontWeight, Rgba, SharedString, rgba};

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

/// Colors for one button state. GPUI Component paints a custom button's base color
/// at 20% opacity, so a resting button uses a light tint, while the selected
/// (focused) state is painted solid with the `active` color.
fn style(cx: &App, c: &Colors, selected: bool) -> ButtonCustomVariant {
    let base = if selected { hex(&c.accent_primary) } else { hex(&c.text_primary) };
    let fg = if selected { hex(&c.bg_base) } else { hex(&c.text_primary) };
    ButtonCustomVariant::new(cx)
        .color(base.into())
        .foreground(fg.into())
        .hover(hex(&c.accent_secondary).into())
        .hover_foreground(hex(&c.bg_base).into())
        .active(hex(&c.accent_primary).into())
}

/// A themed button. `active` marks the focused or selected item.
pub fn nano_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    c: &Colors,
    cx: &App,
) -> Button {
    Button::new(id)
        .label(label)
        .custom(style(cx, c, active))
        .selected(active)
}

/// The big call-to-action button (Play), accent colored.
pub fn primary_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    c: &Colors,
    cx: &App,
) -> Button {
    Button::new(id)
        .custom(style(cx, c, true))
        .selected(true)
        .h(px(52.))
        .px_8()
        .rounded(px(26.))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .child(label.into()),
        )
}

/// Rounded tab-style pill (library ribbons, back button).
pub fn pill_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    c: &Colors,
    cx: &App,
) -> Button {
    Button::new(id)
        .custom(style(cx, c, selected))
        .selected(selected)
        .h(px(40.))
        .px_5()
        .rounded(px(20.))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(label.into()))
}

/// A full-width menu row: title on the left, value on the right. The focused row
/// gets the bright accent fill like the SteamOS selection highlight.
pub fn row_button(
    id: impl Into<gpui_kit::ElementId>,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    focused: bool,
    c: &Colors,
    cx: &App,
) -> Button {
    Button::new(id)
        .custom(style(cx, c, focused))
        .selected(focused)
        .w_full()
        .h(px(56.))
        .rounded(px(10.))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .px_4()
                .child(div().text_lg().child(title.into()))
                .child(div().opacity(0.75).child(detail.into())),
        )
}
