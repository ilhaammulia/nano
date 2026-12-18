//! Discord status setup: paste the Application ID of your Discord application.

use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context};

/// Focus order: 0 the field, 1 save, 2 back.
#[derive(Debug, Clone, Default)]
pub struct DiscordState {
    pub id: String,
    pub focused: usize,
    pub status: String,
}

impl DiscordState {
    /// Type into the Discord ID field.
    pub fn type_text(&mut self, text: &str) {
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        self.id.push_str(&clean);
    }

    pub fn backspace(&mut self) {
        self.id.pop();
    }
}

pub fn discord_view(
    state: &DiscordState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let focused = state.focused == 0;
    let shown = if state.id.is_empty() && !focused {
        "paste the Application ID (leave empty to turn off)".to_string()
    } else if focused {
        format!("{}▏", state.id)
    } else {
        state.id.clone()
    };
    let placeholder = state.id.is_empty() && !focused;
    let field = div()
        .id("discord-field")
        .w_full()
        .flex()
        .flex_col()
        .gap_1()
        .px_4()
        .py_2()
        .rounded(px(10.))
        .bg(hex(&if focused { c.bg_elevated.clone() } else { c.bg_surface.clone() }))
        .border_color(hex(&if focused { c.focus_ring.clone() } else { c.line() }))
        .border_3()
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.discord_state_focus(0);
            cx.notify();
        }))
        .child(div().text_sm().text_color(hex(&c.text_muted)).child("Discord Application ID"))
        .child(div().text_color(hex(&if placeholder { c.text_muted.clone() } else { c.text_primary.clone() })).child(shown));
    let save = row_button("discord", 1, "discord-save", "Save", "Show what you are playing on Discord", state.focused == 1, c, cx)
        .on_click(cx.listener(|this, _, _, cx| this.discord_save_click(cx)));
    let back = row_button("discord", 2, "discord-back", "Back", "", state.focused == 2, c, cx)
        .on_click(cx.listener(|this, _, _, cx| {
            this.discord_back();
            cx.notify();
        }));

    let step = |n: &str, text: &str| {
        div()
            .flex()
            .items_start()
            .gap_3()
            .child(
                div()
                    .w(px(24.))
                    .h(px(24.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(999.))
                    .bg(hex(&c.bg_elevated))
                    .text_xs()
                    .font_weight(gpui_kit::FontWeight::BOLD)
                    .text_color(hex(&c.accent_primary))
                    .child(n.to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(hex(&c.text_secondary))
                    .child(text.to_string()),
            )
    };

    page(
        "Discord status",
        &state.status,
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(560.))
                    .p_6()
                    .rounded(px(12.))
                    .bg(hex(&c.bg_surface))
                    .border_2()
                    .border_color(hex(&c.line()))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .text_size(gpui_kit::rems(20. / 16.))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(hex(&c.text_primary))
                            .child("Discord Rich Presence"),
                    )
                    .child(step("1", "Create an app at discord.com/developers/applications — its name appears after \"Playing\"."))
                    .child(step("2", "Copy its Application ID and paste below (Ctrl+V). Optional: upload a Rich Presence asset named \"nano\"."))
                    .child(div().flex().flex_col().gap_2().child(field).child(save).child(back)),
            ),
        c,
        cx,
    )
}
