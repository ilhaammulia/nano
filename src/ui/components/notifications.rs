//! corner of the screen. Each notification auto-expires after a TTL.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, FontWeight, SharedString};

use crate::ui::components::buttons::{alpha, hex};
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

/// Modern rounded notification card styled with Nano's palette and a unique ID.
pub fn toast(
    id: u64,
    kind: NotificationKind,
    title: &str,
    body: Option<&str>,
    c: &Colors,
) -> impl IntoElement {
    toast_inner(id, kind, title, body, c)
}

fn toast_inner<Id: Into<gpui_kit::ElementId>>(
    id: Id,
    kind: NotificationKind,
    title: &str,
    body: Option<&str>,
    c: &Colors,
) -> impl IntoElement {
    let accent = match kind {
        NotificationKind::Info => c.accent_secondary.as_str(),
        NotificationKind::Success => c.accent_primary.as_str(),
        NotificationKind::Warning => "#E5A93C",
        NotificationKind::Error => "#E81123",
    };
    let badge = match kind {
        NotificationKind::Info => "INFO",
        NotificationKind::Success => "OK",
        NotificationKind::Warning => "WARN",
        NotificationKind::Error => "ERR",
    };
    let message = body.filter(|b| !b.is_empty()).unwrap_or(title).to_string();
    let heading = if body.is_some_and(|b| !b.is_empty()) {
        Some(title.to_string())
    } else {
        None
    };

    div()
        .id(id)
        .w(px(400.))
        .px_4()
        .py_3()
        .rounded(px(8.))
        .border_1()
        .border_color(hex(&alpha(accent, "66")))
        .bg(hex(&crate::ui::mix(&c.bg_base, "#1a1f2e", 0.72)))
        .shadow_lg()
        .flex()
        .items_start()
        .gap_3()
        .child(
            div()
                .flex_none()
                .px_2()
                .py_0p5()
                .rounded(px(10.))
                .bg(hex(&alpha(accent, "26")))
                .text_color(hex(accent))
                .text_size(gpui_kit::rems(12. / 16.))
                .font_weight(FontWeight::BOLD)
                .child(SharedString::from(badge)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .when_some(heading, |d, h| {
                    d.child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_color(hex(&c.text_primary))
                            .text_size(gpui_kit::rems(16. / 16.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(SharedString::from(h)),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(hex(&c.text_secondary))
                        .text_size(gpui_kit::rems(15. / 16.))
                        .child(SharedString::from(message)),
                ),
        )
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

    for (idx, n) in notifications.iter().enumerate() {
        let unique_id = ("notif-toast", idx as u64);
        stack = stack.child(toast_inner(unique_id, n.kind, &n.title, n.body.as_deref(), c));
    }
    if !notice.is_empty() {
        let kind = infer_kind(notice);
        stack = stack.child(toast_inner("notif-notice", kind, notice, None, c));
    }
    stack
}
