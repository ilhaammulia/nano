//! Notification stack: a vertical stack of short-lived messages rendered in the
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

/// Modern rounded notification card with a circular icon badge and severity pill.
pub fn toast(kind: NotificationKind, title: &str, body: Option<&str>, c: &Colors) -> gpui_kit::Div {
    let (label, glyph, tone) = match kind {
        NotificationKind::Info => ("INFO", "i", c.accent_primary.clone()),
        NotificationKind::Success => ("DONE", "✓", c.status_success.clone()),
        NotificationKind::Warning => ("HEADS UP", "!", c.status_warning.clone()),
        NotificationKind::Error => ("ERROR", "×", c.status_danger.clone()),
    };
    div()
        .w(px(400.))
        .flex()
        .items_start()
        .gap_3()
        .px_4()
        .py_3()
        .rounded(px(12.))
        .bg(hex(&crate::ui::mix(&c.bg_base, "#1a1f2e", 0.72)))
        .border_1()
        .border_color(hex(&alpha(&tone, "55")))
        .text_color(hex(&c.text_primary))
        .shadow_lg()
        .child(
            div()
                .mt(px(2.))
                .size(px(28.))
                .flex_none()
                .rounded(px(14.))
                .bg(hex(&alpha(&tone, "28")))
                .border_1()
                .border_color(hex(&alpha(&tone, "77")))
                .flex()
                .items_center()
                .justify_center()
                .text_size(gpui_kit::rems(14. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&tone))
                .child(glyph),
        )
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
                        .child(
                            div()
                                .px_2()
                                .py(px(1.))
                                .rounded(px(999.))
                                .bg(hex(&alpha(&tone, "24")))
                                .text_size(gpui_kit::rems(10. / 16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&tone))
                                .child(label),
                        ),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(title.to_string())),
                )
                .when_some(body.filter(|b| !b.is_empty()), |d, b| {
                    d.child(
                        div()
                            .text_size(gpui_kit::rems(13. / 16.))
                            .text_color(hex(&c.text_secondary))
                            .child(SharedString::from(b.to_string())),
                    )
                }),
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

    for n in notifications.iter() {
        stack = stack.child(toast(n.kind, &n.title, n.body.as_deref(), c));
    }
    if !notice.is_empty() {
        let kind = infer_kind(notice);
        stack = stack.child(toast(kind, notice, None, c));
    }
    stack
}
