//! Phase 1 component: conflict modal shown when local and cloud saves diverge.
//! Presents a side-by-side Local vs Cloud comparison with a resolution choice.

use crate::core::models::SyncStatus;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgba, Div, FontWeight, Rgba, SharedString};

fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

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
pub fn conflict_modal(props: &ConflictModalProps, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    let radius = px(12.);

    let local_label = format!("Local — {:?}", props.local_status);
    let cloud_label = format!("Cloud — {:?}", props.cloud_status);

    let local_time = props
        .local_updated
        .map(|t| format_time(t))
        .unwrap_or_else(|| "—".to_string());
    let cloud_time = props
        .cloud_updated
        .map(|t| format_time(t))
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
                .rounded(radius)
                .border_2()
                .border_color(hex(&c.focus_ring))
                .flex()
                .flex_col()
                .gap_4()
                .p_6()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child("Save conflict detected"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(hex(&c.text_secondary))
                        .child(SharedString::from(format!("Game: {}", props.game_id))),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(side_panel("Local", &local_label, &local_time, c, true))
                        .child(side_panel("Cloud", &cloud_label, &cloud_time, c, false)),
                )
                .child(
                    div()
                        .flex()
                        .gap_3()
                        .justify_end()
                        .child(btn("Cancel", hex(&c.text_secondary), hex(&c.bg_surface)))
                        .child(btn("Use Cloud", hex(&c.accent_primary), hex(&c.bg_elevated)))
                        .child(btn("Use Local", hex(&c.status_success), hex(&c.bg_elevated))),
                ),
        )
}

/// One side of the comparison panel.
fn side_panel(
    title: &str,
    status: &str,
    updated: &str,
    c: &crate::ui::theme::SemanticColorTokens,
    is_local: bool,
) -> Div {
    let accent = if is_local {
        hex(&c.status_success)
    } else {
        hex(&c.accent_secondary)
    };
    div()
        .flex()
        .flex_col()
        .gap_2()
        .flex_1()
        .bg(hex(&c.bg_surface))
        .rounded(px(8.))
        .p_4()
        .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(accent).child(SharedString::from(title)))
        .child(div().text_xs().text_color(hex(&c.text_muted)).child(SharedString::from(status)))
        .child(
            div()
                .text_xs()
                .text_color(hex(&c.text_muted))
                .child(SharedString::from(format!("Updated: {}", updated))),
        )
}

/// A modal action button.
fn btn(label: &str, text_color: Rgba, bg: Rgba) -> Div {
    div()
        .px_3()
        .py_1_5()
        .rounded(px(6.))
        .bg(bg)
        .text_color(text_color)
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(SharedString::from(label))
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
