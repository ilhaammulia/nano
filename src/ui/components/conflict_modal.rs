//! Conflict modal shown when local and cloud saves diverge.
//! Presents a side-by-side Local vs Cloud comparison with a resolution choice.

use crate::core::models::SyncStatus;
use crate::ui::components::buttons::{hex, nano_button};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, relative, rems, Context, FontWeight, SharedString};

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
    pub cloud_device: Option<String>,
    /// Remaining conflict count (including this one).
    pub remaining: usize,
    /// Focused button: 0 = Later, 1 = Use Cloud, 2 = Use Local.
    pub focused: usize,
}

/// Render the conflict modal as a centered interactive overlay panel.
pub fn conflict_modal(
    props: &ConflictModalProps,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let local_label = format!("Local — {:?}", props.local_status);
    let cloud_label = match props.cloud_device.as_deref().filter(|d| !d.is_empty()) {
        Some(dev) => format!("Cloud ({dev}) — {:?}", props.cloud_status),
        None => format!("Cloud — {:?}", props.cloud_status),
    };

    let local_time = props
        .local_updated
        .map(format_time)
        .unwrap_or_else(|| "—".to_string());
    let cloud_time = props
        .cloud_updated
        .map(format_time)
        .unwrap_or_else(|| "—".to_string());
    let subtitle = if props.remaining > 1 {
        format!("Save: {} ({} remaining)", props.game_id, props.remaining)
    } else {
        format!("Save: {}", props.game_id)
    };

    div()
        .id("conflict-modal")
        .occlude()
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
                .w(px(520.))
                .bg(hex(&c.bg_elevated))
                .rounded(px(12.))
                .border_2()
                .border_color(hex("#E5A93C"))
                .flex()
                .flex_col()
                .gap_4()
                .p_6()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .line_height(relative(1.25))
                                .text_color(hex(&c.text_primary))
                                .child("Save conflict detected"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(hex(&c.text_muted))
                                .child(SharedString::from(subtitle)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(side_panel("Local", &local_label, &local_time, c))
                        .child(side_panel("Cloud", &cloud_label, &cloud_time, c)),
                )
                .child(
                    div()
                        .text_xs()
                        .line_height(rems(1.25))
                        .text_color(hex(&c.text_muted))
                        .child("Both copies changed since the last sync. Using Cloud backs up your local copy first."),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_end()
                        .line_height(relative(1.25))
                        .gap_3()
                        .child(
                            nano_button("conflict-cancel", "Later", props.focused == 0, c, cx)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.resolve_active_conflict(ConflictResolution::Cancel, cx);
                                })),
                        )
                        .child(
                            nano_button("conflict-cloud", "Use Cloud", props.focused == 1, c, cx)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.resolve_active_conflict(ConflictResolution::UseCloud, cx);
                                })),
                        )
                        .child(
                            nano_button("conflict-local", "Use Local", props.focused == 2, c, cx)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.resolve_active_conflict(ConflictResolution::UseLocal, cx);
                                })),
                        ),
                )
                .child({
                    let pad = crate::ui::components::glyphs::current_type(
                        cx.global::<crate::ui::Gamepad>().state(),
                    );
                    let a_glyph = crate::ui::components::glyphs::hint_key_glyph("A", pad);
                    let b_glyph = crate::ui::components::glyphs::hint_key_glyph("B", pad);
                    div()
                        .pt_1()
                        .flex()
                        .items_center()
                        .justify_end()
                        .child(crate::ui::components::steam::hint_row_tight(
                            &[("← →", "Move"), (&a_glyph, "Confirm"), (&b_glyph, "Later")],
                            c,
                        ))
                }),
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
        .line_height(rems(1.25))
        .text_color(hex(&c.text_primary))
        .child(SharedString::from(title.to_string()))
        .child(SharedString::from(status.to_string()))
        .child(SharedString::from(format!("Updated: {updated}")))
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
