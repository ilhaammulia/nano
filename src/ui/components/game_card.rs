//! Cover tiles for the Home shelf and side cards and the Library grid.

use crate::core::models::Game;
use crate::ui::components::buttons::hex;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, FontWeight, ObjectFit, SharedString};

/// "God of War II" -> "GW", "Tekken" -> "TE".
pub(crate) fn monogram(title: &str) -> String {
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let s: String = match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect(),
        [a, b, ..] => format!(
            "{}{}",
            a.chars().next().unwrap_or(' '),
            b.chars().next().unwrap_or(' ')
        ),
    };
    s.to_uppercase()
}

/// Same color with an alpha channel, e.g. ("#0B0E14", "CC").
fn with_alpha(color: &str, alpha: &str) -> String {
    if color.len() == 7 {
        format!("{color}{alpha}")
    } else {
        color.to_string()
    }
}

/// Compact cover thumbnail used on save cards. No title overlay when cover art is present.
/// A game without a cover shows its monogram and title. The focused tile gets the 3px focus ring;
/// the border is always 3px so nothing shifts. `new_badge` adds a "NEW TO LIBRARY" label.
pub fn cover_tile(
    scope: &'static str,
    index: usize,
    id: impl Into<gpui_kit::ElementId>,
    game: &Game,
    w: f32,
    h: f32,
    focused: bool,
    new_badge: bool,
    c: &crate::ui::theme::SemanticColorTokens,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    // When focus lands on this tile it lifts a few pixels and settles back (a quick pop).
    let lift = if focused {
        let pop = crate::ui::components::motion::focus_pop(scope, index, 170);
        24.0 * (1.0 - pop) * pop
    } else {
        0.0
    };
    let cover = game
        .cover_path
        .as_ref()
        .filter(|p| crate::rom::thumbs::media_exists(p))
        .map(|p| crate::rom::thumbs::card_image(p));
    let face = match cover {
        Some(path) => img(path)
            .size_full()
            .rounded(px(5.))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .size_full()
            .rounded(px(5.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .px_3()
            .bg(hex(&c.bg_elevated))
            .child(
                div()
                    .text_color(hex(&with_alpha(&c.accent_secondary, "99")))
                    .text_size(gpui_kit::rems(56. / 16.))
                    .font_weight(FontWeight::BOLD)
                    .child(SharedString::from(monogram(&game.title))),
            )
            .child(
                div()
                    .text_size(gpui_kit::rems(18. / 16.))
                    .text_color(hex(&c.text_primary))
                    .child(SharedString::from(game.title.clone())),
            )
            .into_any_element(),
    };
    div()
        .id(id)
        .relative()
        .top(px(-lift))
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(8.))
        .overflow_hidden()
        .cursor_pointer()
        .bg(hex(&c.bg_surface))
        .border_3()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&with_alpha(&c.line(), "66")) })
        .when(focused, |d| d.shadow_lg())
        .when(!focused, |d| {
            let ring = with_alpha(&c.focus_ring, "99");
            d.hover(move |st| st.border_color(hex(&ring)))
        })
        .child(face)
        .when(new_badge, |d| {
            d.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(36.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hex(&c.accent_primary))
                    .text_color(hex(&c.on_fill(&c.accent_primary)))
                    .text_size(gpui_kit::rems(1.))
                    .font_weight(FontWeight::BOLD)
                    .child("NEW TO LIBRARY"),
            )
        })
}
