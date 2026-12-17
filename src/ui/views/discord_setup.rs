//! Discord status setup: paste the Application ID of your Discord application.

use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::{footer, screen_header, status_line};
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
        .rounded(px(8.))
        .bg(hex(&if focused { c.bg_elevated.clone() } else { c.bg_surface.clone() }))
        .border_color(hex(&if focused { c.focus_ring.clone() } else { c.line() }))
        .border_2()
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.discord_state_focus(0);
            cx.notify();
        }))
        .child(div().text_sm().text_color(hex(&c.text_muted)).child("Discord Application ID"))
        .child(div().text_color(hex(&if placeholder { c.text_muted.clone() } else { c.text_primary.clone() })).child(shown));
    let save = row_button("discord-save", "Save", "Show what you are playing on Discord", state.focused == 1, c, cx)
        .on_click(cx.listener(|this, _, _, cx| this.discord_save_click(cx)));
    let back = row_button("discord-back", "Back", "", state.focused == 2, c, cx)
        .on_click(cx.listener(|this, _, _, cx| {
            this.discord_back();
            cx.notify();
        }));

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .px_8()
                .pt_6()
                .child(screen_header("Discord status", c, cx))
                .child(div().pb_3().text_color(hex(&c.text_secondary)).child(
                    "1. Open discord.com/developers/applications and create an application. Its name is what shows after \"Playing\" (for example Nano).",
                ))
                .child(div().pb_3().text_color(hex(&c.text_secondary)).child(
                    "2. Copy its Application ID and paste it here (Ctrl+V). Optional: under Rich Presence > Art Assets upload an image named \"nano\" for the big picture.",
                ))
                .child(div().w(px(760.)).flex().flex_col().gap_2().child(field).child(save).child(back))
                .child(status_line(&state.status, c)),
        )
        .child(footer(&[("Enter", "Save"), ("Esc", "Back"), ("↑↓", "Move")], c))
}
