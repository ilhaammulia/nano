//! A new username is created on the server automatically.

use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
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
    pub reveal_password: bool,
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
    let password_display = if state.reveal_password {
        state.password.clone()
    } else {
        "•".repeat(state.password.chars().count())
    };
    let fields = [
        ("Server address", state.server.clone(), "http://homelab:8787"),
        ("Username", state.username.clone(), "new names are created for you"),
        ("Password", password_display, "at least 8 characters"),
    ];
    let mut rows = Vec::new();
    for (i, (label, value, hint)) in fields.into_iter().enumerate() {
        let focused = i == state.focused;
        let is_placeholder = value.is_empty() && !focused;
        let shown = if is_placeholder {
            hint.to_string()
        } else if focused {
            format!("{value}▏")
        } else {
            value
        };
        let is_password = i == 2;
        rows.push(
            div()
                .id(("login-field", i))
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py_3()
                .rounded(px(10.))
                .bg(hex(&if focused { c.bg_elevated.clone() } else { c.bg_surface.clone() }))
                .border_color(hex(&if focused { c.focus_ring.clone() } else { c.line() }))
                .border_3()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.cloud_login_state.focused = i;
                    cx.notify();
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(div().text_sm().text_color(hex(&c.text_muted)).child(label))
                                .when(focused, |d| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(hex(&c.accent_secondary))
                                            .child(if is_password {
                                                "Type · Ctrl+V · X Keyboard · Y Show/Hide"
                                            } else {
                                                "Type · Ctrl+V · X Keyboard"
                                            }),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .text_size(gpui_kit::rems(18. / 16.))
                                .text_color(hex(&if is_placeholder { c.text_muted.clone() } else { c.text_primary.clone() }))
                                .child(shown),
                        ),
                )
                .when(is_password, |d| {
                    let toggle_label = if state.reveal_password { "Hide" } else { "Show" };
                    d.child(
                        div()
                            .id("login-toggle-password")
                            .px_3()
                            .py_1()
                            .rounded(px(10.))
                            .bg(hex(&c.bg_surface))
                            .border_1()
                            .border_color(hex(&c.line()))
                            .text_xs()
                            .text_color(hex(&c.text_secondary))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cloud_login_state.focused = 2;
                                this.cloud_login_state.reveal_password =
                                    !this.cloud_login_state.reveal_password;
                                cx.notify();
                            }))
                            .child(toggle_label),
                    )
                }),
        );
    }
    let connect_detail = if state.busy {
        "Connecting to server...".to_string()
    } else {
        "Sign in, or create a new account automatically".to_string()
    };
    let connect = row_button(
        "cloud-login",
        3,
        "login-connect",
        "Connect",
        connect_detail,
        state.focused == 3,
        c,
        cx,
    )
    .on_click(cx.listener(|this, _, _, cx| {
        this.cloud_login_state.focused = 3;
        this.submit_cloud_login(cx);
    }));
    let back = row_button("cloud-login", 4, "login-back", "Back", "", state.focused == 4, c, cx)
        .on_click(cx.listener(|this, _, _, cx| {
            this.go_back(cx);
        }));

    let status_banner = if state.status.is_empty() {
        None
    } else {
        let is_err = state.status.to_ascii_lowercase().contains("fail")
            || state.status.to_ascii_lowercase().contains("error")
            || state.status.to_ascii_lowercase().contains("fill in");
        let border = if is_err { "#E81123" } else { c.accent_secondary.as_str() };
        let fg = if is_err { "#FF8A94" } else { c.text_primary.as_str() };
        Some(
            div()
                .w_full()
                .px_3()
                .py_2()
                .rounded(px(10.))
                .bg(hex(&c.bg_elevated))
                .border_1()
                .border_color(hex(border))
                .text_sm()
                .text_color(hex(fg))
                .child(state.status.clone()),
        )
    };

    page(
        "Cloud saves",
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
                    .max_w(px(580.))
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
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .text_size(gpui_kit::rems(20. / 16.))
                                    .font_weight(gpui_kit::FontWeight::BOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child("Sign in to Nano Server"),
                            )
                            .when(state.busy, |d| {
                                d.child(
                                    div()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(999.))
                                        .bg(hex(&c.bg_elevated))
                                        .text_xs()
                                        .text_color(hex(&c.text_secondary))
                                        .child("Connecting…"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(hex(&c.text_secondary))
                            .child("Type directly or paste (Ctrl+V). Press X for the on-screen keyboard. New usernames are created automatically; passwords are never stored."),
                    )
                    .when_some(status_banner, |d, b| d.child(b))
                    .child(div().flex().flex_col().gap_2().children(rows).child(connect).child(back)),
            ),
        c,
        cx,
    )
}
