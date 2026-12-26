//! Launch veil shown while an emulator runs, with a button to stop it.

use crate::ui::components::buttons::{hex, primary_button};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, Context, FontWeight, SharedString};

pub fn launch_veil(
    title: &str,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    div()
        .id("launch-veil")
        .occlude()
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .text_color(hex(&c.text_primary))
        .child(
            div()
                .text_color(hex(&c.accent_secondary))
                .font_weight(FontWeight::BOLD)
                .child("Now launching"),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(34. / 16.))
                .font_weight(FontWeight::BOLD)
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .text_color(hex(&c.text_secondary))
                .text_sm()
                .child("Return to Nano with Guide + Start (or L3 + R3), or use the button"),
        )
        .child(
            primary_button("veil-stop", "Stop emulator", c, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.stop_emulator();
                    cx.notify();
                },
            )),
        )
}
