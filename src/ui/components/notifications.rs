//! corner of the screen. Each notification auto-expires after a TTL.

use gpui_kit::prelude::*;
use gpui_kit::{div, px, Context, Div, FontWeight, SharedString, Stateful};

use crate::ui::NanoShell;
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

/// How long a notification card stays on screen before closing by itself.
/// Errors and warnings get a little longer so there is time to read them.
pub fn ttl(kind: NotificationKind) -> std::time::Duration {
    match kind {
        NotificationKind::Error | NotificationKind::Warning => std::time::Duration::from_secs(8),
        NotificationKind::Info | NotificationKind::Success => std::time::Duration::from_secs(4),
    }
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
    } else if s.contains("warn") || s.contains("missing") || s.contains("not found") || s.contains("conflict") || s.contains("two devices") {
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
) -> Stateful<Div> {
    toast_inner(id, kind, title, body, c)
}

pub fn toast_inner<Id: Into<gpui_kit::ElementId>>(
    id: Id,
    kind: NotificationKind,
    title: &str,
    body: Option<&str>,
    c: &Colors,
) -> Stateful<Div> {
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
        .cursor_pointer()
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
                            .text_size(gpui_kit::rems(1.0))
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
/// Clicking any card closes it right away; cards also close by themselves after their TTL.
pub fn notification_stack(
    notifications: &[Notification],
    notice: &str,
    c: &Colors,
    cx: &mut Context<NanoShell>,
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
        let notif_id = n.id;
        let card = toast_inner(unique_id, n.kind, &n.title, n.body.as_deref(), c)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.dismiss_notification(notif_id);
                cx.notify();
            }));
        stack = stack.child(card);
    }
    if !notice.is_empty() {
        let kind = infer_kind(notice);
        let card = toast_inner("notif-notice", kind, notice, None, c)
            .on_click(cx.listener(|this, _, _, cx| {
                this.dismiss_notice();
                cx.notify();
            }));
        stack = stack.child(card);
    }
    stack
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_notification_kind_auto_closes_soon() {
        for kind in [
            NotificationKind::Info,
            NotificationKind::Success,
            NotificationKind::Warning,
            NotificationKind::Error,
        ] {
            let wait = ttl(kind);
            assert!(wait >= std::time::Duration::from_secs(3));
            assert!(wait <= std::time::Duration::from_secs(10));
        }
    }
}
