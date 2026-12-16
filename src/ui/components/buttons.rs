//! Shared GPUI Kit button helpers that take their colors from the Nano theme.
//! The look follows SteamOS gaming mode: dark surfaces, a bright accent for the
//! focused item, big rounded targets.

use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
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

fn variant(cx: &App, bg: Rgba, fg: Rgba, hover: Rgba, active: Rgba) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(bg.into())
        .foreground(fg.into())
        .hover(hover.into())
        .active(active.into())
}

/// A themed button. `active` marks the focused or selected item.
pub fn nano_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    c: &Colors,
    cx: &App,
) -> Button {
    let (bg, fg) = if active {
        (hex(&c.accent_primary), hex(&c.bg_base))
    } else {
        (hex(&c.bg_elevated), hex(&c.text_primary))
    };
    Button::new(id)
        .label(label)
        .custom(variant(cx, bg, fg, hex(&c.accent_secondary), hex(&c.accent_primary)))
}

/// The big call-to-action button (Play), accent colored.
pub fn primary_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    c: &Colors,
    cx: &App,
) -> Button {
    Button::new(id)
        .custom(variant(
            cx,
            hex(&c.accent_primary),
            hex(&c.bg_base),
            hex(&c.accent_secondary),
            hex(&c.accent_secondary),
        ))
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
    let (bg, fg) = if selected {
        (hex(&c.accent_primary), hex(&c.bg_base))
    } else {
        (hex(&c.bg_surface), hex(&c.text_secondary))
    };
    Button::new(id)
        .custom(variant(cx, bg, fg, hex(&c.accent_secondary), hex(&c.accent_primary)))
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
    let (bg, fg) = if focused {
        (hex(&c.accent_primary), hex(&c.bg_base))
    } else {
        (hex(&c.bg_surface), hex(&c.text_primary))
    };
    Button::new(id)
        .custom(variant(cx, bg, fg, hex(&c.accent_secondary), hex(&c.accent_primary)))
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
