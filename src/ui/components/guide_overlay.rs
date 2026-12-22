//! Guide overlay: fullscreen controller-hint legend shown when the Guide /
//! home button is pressed, mapping each physical button to its in-UI action.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, SharedString};

use crate::input::gamepad::Button;
use crate::ui::components::buttons::hex;
use crate::ui::components::glyphs::{glyph_for, ControllerType};
use crate::ui::theme::SemanticColorTokens;

type Colors = SemanticColorTokens;

/// Fullscreen guide overlay. `ty` is the detected controller type for glyphs.
pub fn guide_overlay(ty: ControllerType, c: &Colors) -> impl IntoElement {
    let hints = [
        (Button::South, "Confirm / select"),
        (Button::East, "Back / cancel"),
        (Button::West, "Search / library / OSK"),
        (Button::North, "Secondary action"),
        (Button::LeftTrigger, "Previous tab / page"),
        (Button::RightTrigger, "Next tab / page"),
        (Button::LeftTrigger2, "Left trigger"),
        (Button::RightTrigger2, "Right trigger"),
        (Button::Start, "Confirm / add selected"),
        (Button::Select, "Menu / options"),
        (Button::Mode, "Guide / home"),
        (Button::LeftThumb, "Left stick click"),
        (Button::RightThumb, "Right stick click"),
    ];

    let rows: Vec<_> = hints
        .into_iter()
        .map(|(btn, label)| {
            let glyph = glyph_for(btn, ty);
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_1()
                .child(
                    div()
                        .min_w(px(110.))
                        .h(px(32.))
                        .px_3()
                        .rounded(px(10.))
                        .bg(hex(&c.bg_surface))
                        .border_1()
                        .border_color(hex(&c.line()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(hex(&c.text_primary))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(SharedString::from(glyph)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(label)),
                )
        })
        .collect();

    let a_glyph = glyph_for(Button::South, ty);
    let b_glyph = glyph_for(Button::East, ty);

    div()
        .id("guide-overlay")
        .occlude()
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_overlay))
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .child(
            div()
                .w(px(560.))
                .max_w_full()
                .p_6()
                .rounded(px(12.))
                .bg(hex(&c.bg_elevated))
                .border_2()
                .border_color(hex(&c.line()))
                .child(
                    div()
                        .text_color(hex(&c.text_primary))
                        .font_weight(FontWeight::BOLD)
                        .text_size(gpui_kit::rems(28. / 16.))
                        .mb_4()
                        .child(SharedString::from("Controller guide")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(rows),
                )
                .child(
                    div()
                        .mt_5()
                        .flex()
                        .items_center()
                        .justify_end()
                        .child(crate::ui::components::steam::hint_row_tight(
                            &[(a_glyph, "Close"), (b_glyph, "Close"), ("Guide", "Toggle")],
                            c,
                        )),
                ),
        )
}

use gpui_kit::FontWeight;
