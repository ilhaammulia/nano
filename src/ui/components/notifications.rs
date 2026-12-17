//! Notification stack: a vertical stack of short-lived messages rendered in the
//! corner of the screen. Each notification auto-expires after a TTL.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, FontWeight, SharedString};

use crate::ui::components::buttons::hex;
use crate::ui::theme::SemanticColorTokens;

type Colors = SemanticColorTokens;

/// One notification in the stack.
#[derive(Clone, Debug)]
pub struct Notification {
    pub id: u64,
    pub title: String,
    pub body: Option<String>,
    pub kind: NotificationKind,
    pub expires_at: std::time::Instant,
}

/// Severity of a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Info,
    Success,
    Warning,
    Error,
}

/// A stack of notifications rendered in a screen corner.
pub fn notification_stack(
    notifications: &[Notification],
    c: &Colors,
) -> impl IntoElement {
    let mut stack = div()
        .absolute()
        .top(px(48.))
        .right(px(20.))
        .flex()
        .flex_col()
        .gap_3();

    for n in notifications.iter().rev() {
        stack = stack.child(
            div()
                .w(px(340.))
                .px_4()
                .py_3()
                .rounded(px(8.))
                .bg(hex(&c.bg_surface))
                .border_1()
                .border_color(hex(&c.line()))
                .text_color(hex(&c.text_primary))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(SharedString::from(n.title.clone())),
                )
                .child(
                    div()
                        .mt_1()
                        .text_sm()
                        .child(SharedString::from(
                            n.body.as_deref().unwrap_or(""),
                        )),
                ),
        );
    }

    stack
}
