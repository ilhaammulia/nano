//! Discord status setup: a switch, plus an optional custom Application ID.

use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context};

/// Focus order: 0 the switch, 1 the custom ID field, 2 save, 3 back.
#[derive(Debug, Clone, Default)]
pub struct DiscordState {
    /// Is Rich Presence switched on?
    pub enabled: bool,
    /// Optional custom Application ID (empty = Nano's own application).
    pub id: String,
    /// Does this build include Nano's own Discord application?
    pub builtin: bool,
    pub focused: usize,
    pub status: String,
}

impl DiscordState {
    /// Type into the custom ID field (spaces and control characters are dropped).
    pub fn type_text(&mut self, text: &str) {
        self.id.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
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
    let id_focused = state.focused == 1;
    let placeholder = state.id.is_empty() && !id_focused;
    let shown = if placeholder {
        if state.builtin { "Nano (built-in)".to_string() } else { "Paste an Application ID".to_string() }
    } else if id_focused {
        format!("{}▏", state.id)
    } else {
        state.id.clone()
    };

    let toggle = row_button(
        "discord",
        0,
        "discord-toggle",
        "Show what I'm playing",
        if state.enabled { "On" } else { "Off" },
        state.focused == 0,
        c,
        cx,
    )
    .flex_none()
    .when(state.focused != 0, |d| d.bg(hex(&c.soft())))
        .on_click(cx.listener(|this, _, _, cx| {
        this.discord_state_focus(0);
        this.discord_toggle();
        cx.notify();
    }));

    let field = div()
        .id("discord-field")
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .gap_1()
        .px_4()
        .py_2()
        .rounded(px(10.))
        .bg(hex(&c.bg_base))
        .border_color(hex(&if id_focused { c.focus_ring.clone() } else { c.bg_base.clone() }))
        .border_2()
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| this.discord_open_keyboard(cx)))
        .child(div().text_sm().text_color(hex(&c.text_muted)).child("Custom Application ID (optional)"))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(hex(&if placeholder { c.text_muted.clone() } else { c.text_primary.clone() }))
                .child(shown),
        );

    let save = row_button("discord", 2, "discord-save", "Save", "", state.focused == 2, c, cx)
        .flex_none()
        .when(state.focused != 2, |d| d.bg(hex(&c.soft())))
        .on_click(cx.listener(|this, _, _, cx| this.discord_save_click(cx)));
    let back = row_button("discord", 3, "discord-back", "Back", "", state.focused == 3, c, cx)
        .flex_none()
        .when(state.focused != 3, |d| d.bg(hex(&c.soft())))
        .on_click(cx.listener(|this, _, _, cx| {
            this.discord_back();
            cx.notify();
        }));

    let note = if state.builtin {
        "Nano uses its own Discord application, so there is nothing to set up. Add your own Application ID only if you want a different name after \"Playing\"."
    } else {
        "This build has no built-in Discord application. Create one for free at discord.com/developers/applications, then paste its Application ID above."
    };

    page(
        "Discord status",
        &state.status,
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_start()
            .justify_center()
            .child(
                div()
                    .id("discord-card")
                    .w_full()
                    .max_w(px(620.))
                    .max_h_full()
                    .overflow_y_scroll()
                    .p_5()
                    .rounded(px(16.))
                    .bg(hex(&c.bg_surface))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex_none()
                            .text_size(gpui_kit::rems(20. / 16.))
                            .font_weight(gpui_kit::FontWeight::BOLD)
                            .text_color(hex(&c.text_primary))
                            .child("Show your game on Discord"),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_sm()
                            .text_color(hex(&c.text_secondary))
                            .child("Shows \"Playing <game>\" with how long you have played on your Discord profile."),
                    )
                    .child(toggle)
                    .child(field)
                    .child(div().flex_none().text_sm().text_color(hex(&c.text_muted)).child(note))
                    .child(save)
                    .child(back),
            ),
        c,
        cx,
    )
}
