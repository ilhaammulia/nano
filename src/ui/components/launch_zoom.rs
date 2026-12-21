//! Launch zoom: a brief fullscreen transition that scales into the selected
//! game's cover art before the launch veil, giving a console-style "now
//! launching" feel.

use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, ObjectFit, SharedString};

use crate::ui::components::buttons::hex;
use crate::ui::theme::SemanticColorTokens;

type Colors = SemanticColorTokens;

/// Fullscreen launch zoom overlay shown for a few hundred ms when a game boots.
/// `title` is the game name; `started` is the animation start time (ms).
pub fn launch_zoom(
    title: &str,
    started: u128,
    cover: Option<std::path::PathBuf>,
    c: &Colors,
) -> impl IntoElement {
    let now = crate::ui::components::busy::anim_ms();
    let elapsed = now.saturating_sub(started);
    // Zoom lasts 600ms; scale the cover from 0.55 to 1.0 while fading alpha 0->1.
    let progress = (elapsed as f32 / 600.0).clamp(0.0, 1.0);
    let scale = 1.0 - 0.45 * (1.0 - progress);

    let bg_color = hex(&c.bg_base);

    div()
        .id("launch-zoom")
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(bg_color)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(320. * scale))
                        .h(px(450. * scale))
                        .rounded(px(16.))
                        .overflow_hidden()
                        .border_1()
                        .border_color(hex(&c.line()))
                        .child(match cover {
                            Some(path) => img(path)
                                .size_full()
                                .rounded(px(15.))
                                .object_fit(ObjectFit::Cover)
                                .into_any_element(),
                            None => div()
                                .size_full()
                                .rounded(px(15.))
                                .bg(hex(&c.bg_surface))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(hex(&c.text_secondary))
                                .text_sm()
                                .child(SharedString::from(title.to_string()))
                                .into_any_element(),
                        }),
                ),
        )
        .child(
            div()
                .absolute()
                .bottom(px(120.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .text_color(hex(&c.text_primary))
                        .font_weight(FontWeight::BOLD)
                        .text_size(gpui_kit::rems(24. / 16.))
                        .child(SharedString::from(format!("Launching {title}"))),
                ),
        )
}

use gpui_kit::FontWeight;
