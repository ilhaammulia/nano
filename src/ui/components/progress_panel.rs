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
    let percent = ((job.done as f32 / job.total.max(1) as f32) * 100.).clamp(0., 100.);
    let count = if known {
        format!("{} of {}", job.done.min(job.total), job.total)
    } else {
        crate::ui::components::busy::dots("Working...")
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
                .rounded(px(10.))
                .bg(hex(&c.bg_surface))
                .border_1()
                .border_color(hex(&c.line()))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&c.text_primary))
                                .child(SharedString::from(crate::ui::components::busy::dots(&job.title))),
                        )
                        .child(
                            div()
                                .text_color(hex(&c.accent_secondary))
                                .child(SharedString::from(count)),
                        ),
                )
                .child(if known {
                    let fill = hex(&c.accent_secondary);
                    div()
                        .relative()
                        .w(px(BAR_WIDTH))
                        .h(px(8.))
                        .child(div().absolute().size_full().rounded(px(4.)).bg(fill).opacity(0.2))
                        .child(div().absolute().h_full().w(px(BAR_WIDTH * percent / 100.)).rounded(px(4.)).bg(fill))
                        .into_any_element()
                } else {
                    crate::ui::components::busy::sliding_bar(BAR_WIDTH, 8., c).into_any_element()
                })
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
                .rounded(px(10.))
                .bg(hex(&c.bg_surface))
                .border_1()
                .border_color(hex(&c.line()))
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(crate::ui::components::busy::dots(text))),
        )
}
