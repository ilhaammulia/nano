//! Bottom action bar: clickable buttons for the main shell actions.

use crate::ui::components::buttons::{hex, nano_button};
use crate::ui::{NanoShell, View};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context};

pub fn action_bar(
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    div()
        .id("action-bar")
        .mt_auto()
        .flex()
        .gap_3()
        .p_2()
        .rounded(px(10.))
        .bg(hex(&c.bg_surface))
        .child(
            nano_button("act-play", "Play", false, c, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.launch_focused();
                    cx.notify();
                },
            )),
        )
        .child(
            nano_button("act-quick", "Quick Access", false, c, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.view = View::QuickMenu;
                    cx.notify();
                },
            )),
        )
        .child(
            nano_button("act-roms", "ROM Manager", false, c, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.view = View::RomManager;
                    cx.notify();
                },
            )),
        )
        .child(
            nano_button("act-settings", "Settings", false, c, cx).on_click(cx.listener(
                |this, _, _, cx| {
                    this.view = View::Settings;
                    cx.notify();
                },
            )),
        )
}
