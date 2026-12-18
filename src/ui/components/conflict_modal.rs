//! Conflict modal shown when local and cloud saves diverge.
//! Presents a side-by-side Local vs Cloud comparison with a resolution choice.

use crate::core::models::SyncStatus;
use crate::ui::components::buttons::{hex, nano_button};
use gpui_kit::component::dialog::{DialogDescription, DialogFooter, DialogHeader, DialogTitle};
use gpui_kit::component::label::Label;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, App, SharedString};

/// Outcome of the conflict modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictResolution {
    UseLocal,
    UseCloud,
    Cancel,
}

/// Props for the conflict modal.
pub struct ConflictModalProps {
    pub game_id: String,
    pub local_status: SyncStatus,
    pub cloud_status: SyncStatus,
    pub local_updated: Option<i64>,
    pub cloud_updated: Option<i64>,
}

/// Render the conflict modal as a centered overlay panel.
pub fn conflict_modal(
    props: &ConflictModalProps,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &App,
) -> impl IntoElement {
    let local_label = format!("Local — {:?}", props.local_status);
    let cloud_label = format!("Cloud — {:?}", props.cloud_status);

    let local_time = props
        .local_updated
        .map(format_time)
        .unwrap_or_else(|| "—".to_string());
    let cloud_time = props
        .cloud_updated
        .map(format_time)
        .unwrap_or_else(|| "—".to_string());

    div()
        .id("conflict-modal")
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_overlay))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(420.))
                .bg(hex(&c.bg_elevated))
                .rounded(px(10.))
                .border_2()
                .border_color(hex(&c.focus_ring))
                .flex()
                .flex_col()
                .gap_4()
                .p_6()
                .child(
                    DialogHeader::new()
                        .child(
                            DialogTitle::new()
                                .text_xl()
                                .text_color(hex(&c.text_primary))
                                .child("Save conflict detected"),
                        )
                        .child(DialogDescription::new().child(format!("Game: {}", props.game_id))),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(side_panel("Local", &local_label, &local_time, c))
                        .child(side_panel("Cloud", &cloud_label, &cloud_time, c)),
                )
                .child(
                    DialogFooter::new()
                        .gap_3()
                        .child(nano_button("conflict-cancel", "Cancel", false, c, cx))
                        .child(nano_button("conflict-cloud", "Use Cloud", false, c, cx))
                        .child(nano_button("conflict-local", "Use Local", true, c, cx)),
                ),
        )
}

/// One side of the comparison panel.
fn side_panel(
    title: &str,
    status: &str,
    updated: &str,
    c: &crate::ui::theme::SemanticColorTokens,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .flex_1()
        .bg(hex(&c.bg_surface))
        .rounded(px(10.))
        .p_4()
        .child(Label::new(SharedString::from(title.to_string())))
        .child(Label::new(status.to_string()))
        .child(Label::new(format!("Updated: {}", updated)))
}

/// Format a Unix timestamp into a short relative string.
fn format_time(ts: i64) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let diff = now.saturating_sub(ts);
    if diff < 60 {
        "just now".into()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86400)
    }
}
