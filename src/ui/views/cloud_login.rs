//! Sign in to your Nano save server: address, username and password.
//! A new username is created on the server automatically.

use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::{footer, screen_header, status_line};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context};

pub const FIELDS: usize = 3;
/// Focus order: 0 server, 1 username, 2 password, 3 connect, 4 back.
pub const ITEMS: usize = 5;

#[derive(Debug, Clone, Default)]
pub struct CloudLoginState {
    pub server: String,
    pub username: String,
    pub password: String,
    pub focused: usize,
    pub status: String,
    pub busy: bool,
}

impl CloudLoginState {
    pub fn move_focus(&mut self, delta: isize) {
        self.focused = (self.focused as isize + delta).rem_euclid(ITEMS as isize) as usize;
    }

    fn field_mut(&mut self) -> Option<&mut String> {
        match self.focused {
            0 => Some(&mut self.server),
            1 => Some(&mut self.username),
            2 => Some(&mut self.password),
            _ => None,
        }
    }

    /// Type into a specific field by index (0=server, 1=username, 2=password).
    pub fn type_into_field(&mut self, field: usize, text: &str) {
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        match field {
            0 => self.server.push_str(&clean),
            1 => self.username.push_str(&clean),
            2 => self.password.push_str(&clean),
            _ => {}
        }
    }

    /// Backspace into a specific field by index.
    pub fn backspace_field(&mut self, field: usize) {
        match field {
            0 => { self.server.pop(); }
            1 => { self.username.pop(); }
            2 => { self.password.pop(); }
            _ => {}
        }
    }

    pub fn type_text(&mut self, text: &str) {
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        if let Some(f) = self.field_mut() {
            f.push_str(&clean);
        }
    }

    pub fn backspace(&mut self) {
        if let Some(f) = self.field_mut() {
            f.pop();
        }
    }
}

pub fn cloud_login_view(
    state: &CloudLoginState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let fields = [
        ("Server address", state.server.clone(), false, "http://homelab:8787"),
        ("Username", state.username.clone(), false, "new names are created for you"),
        ("Password", "•".repeat(state.password.chars().count()), true, "at least 8 characters"),
    ];
    let mut rows = Vec::new();
    for (i, (label, value, _secret, hint)) in fields.into_iter().enumerate() {
        let focused = i == state.focused;
        let shown = if value.is_empty() && !focused { hint.to_string() } else if focused { format!("{value}▏") } else { value };
        let empty = shown == hint;
        rows.push(
            div()
                .id(("login-field", i))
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
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cloud_login_state.focused = i;
                    cx.notify();
                }))
                .child(div().text_sm().text_color(hex(&c.text_muted)).child(label))
                .child(
                    div()
                        .text_color(hex(&if empty { c.text_muted.clone() } else { c.text_primary.clone() }))
                        .child(shown),
                ),
        );
    }
    let connect_detail = if state.busy { "Connecting...".to_string() } else { "Sign in, or create the account if the name is new".to_string() };
    let connect = row_button("login-connect", "Connect", connect_detail, state.focused == 3, c, cx)
        .on_click(cx.listener(|this, _, _, cx| {
            this.cloud_login_state.focused = 3;
            this.submit_cloud_login(cx);
        }));
    let back = row_button("login-back", "Back", "", state.focused == 4, c, cx)
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_saves();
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
                .child(screen_header("Cloud saves", c, cx))
                .child(
                    div()
                        .pb_3()
                        .text_color(hex(&c.text_secondary))
                        .child("Type to fill a field. Ctrl+V pastes. Your password is sent once and never stored on this device."),
                )
                .child(div().w(px(760.)).flex().flex_col().gap_2().children(rows).child(connect).child(back))
                .child(status_line(&state.status, c)),
        )
        .child(footer(&[("Enter", "Next / connect"), ("Esc", "Back"), ("↑↓", "Move")], c))
}
