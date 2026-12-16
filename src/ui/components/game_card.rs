//! Phase 1 component: a single game card rendered from a real `Game` model.

use crate::core::models::Game;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgba, ElementId, FontWeight, Rgba, SharedString};

fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

pub struct GameCardProps {
    pub game: Game,
    pub focused: bool,
    pub index: usize,
}

pub fn game_card(props: GameCardProps, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
    let radius = px(12.);
    let focused = props.focused;

    let cover_hint = if props.game.cover_path.is_some() {
        " [cover cached]"
    } else {
        " [no cover]"
    };

    div()
        .id(ElementId::named_usize("game-card", props.index))
        .w(px(170.))
        .h(px(260.))
        .rounded(radius)
        .bg(hex(&c.bg_elevated))
        .border_2()
        .border_color(if focused {
            hex(&c.focus_ring)
        } else {
            hex(&c.bg_elevated)
        })
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .child(
            div()
                .w(px(110.))
                .h(px(150.))
                .bg(hex(&c.bg_surface))
                .rounded(px(8.))
                .child(SharedString::from(
                    props.game.id.chars().take(4).collect::<String>(),
                ))
                .text_color(hex(&c.text_muted))
                .text_xs()
                .items_center()
                .justify_center(),
        )
        .child(
            div()
                .text_color(hex(&c.text_primary))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(props.game.title.clone())),
        )
        .child(
            div()
                .text_color(hex(&c.text_muted))
                .text_xs()
                .child(format!("{}{}", props.game.platform, cover_hint)),
        )
}
