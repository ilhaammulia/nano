//! Shared GPUI Kit button helpers that take their colors from the Nano theme.

use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_kit::{App, Rgba, rgba};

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

/// A themed button. `active` marks the focused or selected item.
pub fn nano_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    active: bool,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &App,
) -> Button {
    let bg = if active { hex(&c.focus_ring) } else { hex(&c.bg_elevated) };
    let style = ButtonCustomVariant::new(cx)
        .color(bg.into())
        .foreground(hex(&c.text_primary).into())
        .hover(hex(&c.accent_primary).into())
        .active(hex(&c.accent_secondary).into());
    Button::new(id).label(label).custom(style)
}
