//! Launch veil shown while an emulator starts, with a button to stop it.

use crate::ui::components::buttons::{hex, nano_button};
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
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_overlay))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .text_color(hex(&c.text_primary))
        .child(div().text_2xl().font_weight(FontWeight::BOLD).child("Launching"))
        .child(div().text_lg().child(SharedString::from(title.to_string())))
        .child(
            div()
                .text_color(hex(&c.text_secondary))
                .text_sm()
                .child("Stop the emulator and return to Nano, or use Guide + Start (or L3 + R3)"),
        )
        .child(
            nano_button("veil-stop", "Stop emulator", true, c, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.stop_emulator();
                    cx.notify();
                },
            )),
        )
}
