//! Notification stack: a vertical stack of short-lived messages rendered in the
//! corner of the screen. Each notification auto-expires after a TTL.

use gpui_kit::component::alert::Alert;
use gpui_kit::prelude::*;
use gpui_kit::{div, px};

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

/// Guess the severity of a plain status string so feedback badges match its tone.
pub fn infer_kind(text: &str) -> NotificationKind {
    let s = text.to_ascii_lowercase();
    if s.contains("fail")
        || s.contains("error")
        || s.contains("could not")
        || s.contains("can't")
        || s.contains("invalid")
        || s.contains("problem")
    {
        NotificationKind::Error
    } else if s.contains("warn") || s.contains("missing") || s.contains("not found") {
        NotificationKind::Warning
    } else if s.starts_with("opened ")
        || s.starts_with("backed up")
        || s.starts_with("saved")
        || s.starts_with("restored")
        || s.starts_with("copied")
        || s.starts_with("deleted")
        || s.starts_with("done")
        || s.starts_with("installed")
        || s.starts_with("added")
        || s.starts_with("updated")
        || s.starts_with("theme:")
    {
        NotificationKind::Success
    } else {
        NotificationKind::Info
    }
}

/// Modern rounded notification card backed by `gpui-kit`'s `Alert`.
pub fn toast(kind: NotificationKind, title: &str, body: Option<&str>, c: &Colors) -> Alert {
    let message = body.filter(|b| !b.is_empty()).unwrap_or(title).to_string();
    let id = match kind {
        NotificationKind::Info => "nano-toast-info",
        NotificationKind::Success => "nano-toast-success",
        NotificationKind::Warning => "nano-toast-warning",
        NotificationKind::Error => "nano-toast-error",
    };
    let mut alert = match kind {
        NotificationKind::Info => Alert::info(id, message),
        NotificationKind::Success => Alert::success(id, message),
        NotificationKind::Warning => Alert::warning(id, message),
        NotificationKind::Error => Alert::error(id, message),
    };
    if body.is_some_and(|b| !b.is_empty()) {
        alert = alert.title(title.to_string());
    }
    alert
        .w(px(400.))
        .bg(hex(&crate::ui::mix(&c.bg_base, "#1a1f2e", 0.72)))
        .shadow_lg()
}

/// Modern notification cards stacked in the bottom right, just above the action bar.
/// `notice` is the current status line (shown as a badged toast when not empty).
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
        .items_end()
        .gap_2();

    for n in notifications.iter() {
        stack = stack.child(toast(n.kind, &n.title, n.body.as_deref(), c));
    }
    if !notice.is_empty() {
        let kind = infer_kind(notice);
        stack = stack.child(toast(kind, notice, None, c));
    }
    stack
}
