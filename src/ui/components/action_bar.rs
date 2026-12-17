//! Bottom bar: controller hints on the left, clickable shell actions on the right.
//! Hints are passed in per-screen so they always match the current view.

use crate::ui::components::buttons::{hex, pill_button};
use crate::ui::components::steam::hint_row;
use crate::ui::{NanoShell, View};
use gpui_kit::prelude::*;
use gpui_kit::{div, Context};

pub fn action_bar(
    hints: &[(&str, &str)],
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    div()
        .id("action-bar")
        .w_full()
        .px_8()
        .py_3()
        .flex()
        .items_center()
        .justify_between()
        .bg(hex(&c.bg_surface))
        .border_t_1()
        .border_color(hex(&c.line()))
        .child(hint_row(hints, c))
        .child(
            div()
                .flex()
                .gap_3()
                .child(pill_button("act-quick", "Quick Access", false, c, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.nav.push(View::QuickMenu);
                        cx.notify();
                    }),
                ))
                .child(pill_button("act-add", "Add Games", false, c, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.pick_games(false);
                        cx.notify();
                    }),
                ))
                .child(pill_button("act-emus", "Emulators", false, c, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.nav.push(View::Emulators);
                        cx.notify();
                    }),
                ))
                .child(pill_button("act-roms", "ROM Manager", false, c, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.nav.push(View::RomManager);
                        cx.notify();
                    }),
                ))
                .child(pill_button("act-settings", "Settings", false, c, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.nav.push(View::Settings);
                        cx.notify();
                    }),
                )),
        )
}
