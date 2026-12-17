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

/// One boxy toast: square corners, a thick colour bar on the left, kind label and text.
fn toast(kind: NotificationKind, title: &str, body: Option<&str>, c: &Colors) -> gpui_kit::Div {
    let (label, tone) = match kind {
        NotificationKind::Info => ("INFO", c.accent_primary.clone()),
        NotificationKind::Success => ("DONE", c.status_success.clone()),
        NotificationKind::Warning => ("HEADS UP", c.status_warning.clone()),
        NotificationKind::Error => ("PROBLEM", c.status_danger.clone()),
    };
    div()
        .w(px(380.))
        .flex()
        .bg(hex(&crate::ui::mix(&c.bg_base, "#000000", 0.35)))
        .border_1()
        .border_color(hex(&c.line()))
        .text_color(hex(&c.text_primary))
        .child(div().w(px(6.)).flex_none().bg(hex(&tone)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px_4()
                .py_3()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(gpui_kit::rems(12. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&tone))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(16. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .child(SharedString::from(title.to_string())),
                )
                .when_some(body.filter(|b| !b.is_empty()), |d, b| {
                    d.child(
                        div()
                            .text_size(gpui_kit::rems(14. / 16.))
                            .text_color(hex(&c.text_secondary))
                            .child(SharedString::from(b.to_string())),
                    )
                }),
        )
}

/// Boxy toasts stacked in the bottom right, just above the action bar. `notice` is the
/// current status line (shown as an info toast on top when not empty).
pub fn notification_stack(
    notifications: &[Notification],
    notice: &str,
    c: &Colors,
) -> impl IntoElement {
    let mut stack = div()
        .absolute()
        .bottom(px(76.))
        .right(px(24.))
        .flex()
        .flex_col()
        .gap_3();

    for n in notifications.iter() {
        stack = stack.child(toast(n.kind, &n.title, n.body.as_deref(), c));
    }
    if !notice.is_empty() {
        stack = stack.child(toast(NotificationKind::Info, notice, None, c));
    }
    stack
}
