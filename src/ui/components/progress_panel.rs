//! Floating progress card for long jobs: adding games, scanning folders, fetching covers.

use crate::rom::library::ProgressState;
use crate::ui::components::buttons::hex;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, FontWeight, SharedString};

const BAR_WIDTH: f32 = 488.;

pub fn progress_panel(
    job: &ProgressState,
    c: &crate::ui::theme::SemanticColorTokens,
) -> impl IntoElement {
    let known = job.total > 0;
    let fraction = if known {
        (job.done as f32 / job.total as f32).clamp(0., 1.)
    } else {
        0.3
    };
    let count = if known {
        format!("{} of {}", job.done.min(job.total), job.total)
    } else {
        "Working...".to_string()
    };

    div()
        .absolute()
        .bottom(px(80.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .w(px(520.))
                .p_4()
                .flex()
                .flex_col()
                .gap_2()
                .rounded(px(14.))
                .bg(hex(&c.bg_elevated))
                .border_2()
                .border_color(hex(&c.accent_primary))
                .shadow_lg()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&c.text_primary))
                                .child(SharedString::from(job.title.clone())),
                        )
                        .child(
                            div()
                                .text_color(hex(&c.accent_primary))
                                .child(SharedString::from(count)),
                        ),
                )
                .child(
                    div()
                        .w(px(BAR_WIDTH))
                        .h(px(8.))
                        .rounded(px(4.))
                        .bg(hex(&c.bg_surface))
                        .child(
                            div()
                                .h_full()
                                .w(px(BAR_WIDTH * fraction))
                                .rounded(px(4.))
                                .bg(hex(&c.accent_primary)),
                        ),
                )
                .child(
                    div()
                        .h(px(18.))
                        .overflow_hidden()
                        .text_sm()
                        .text_color(hex(&c.text_secondary))
                        .child(SharedString::from(job.detail.clone())),
                ),
        )
}

/// A short message bubble that fades out by itself (the shell removes it after a few seconds).
pub fn toast_panel(text: &str, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    div()
        .absolute()
        .bottom(px(80.))
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .max_w(px(760.))
                .px_5()
                .py_3()
                .rounded(px(12.))
                .bg(hex(&c.bg_elevated))
                .border_2()
                .border_color(hex(&c.accent_primary))
                .shadow_lg()
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(text.to_string())),
        )
}
