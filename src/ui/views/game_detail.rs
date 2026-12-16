//! Game detail view: hero art, Play CTA, engine switcher, save slots.
//! Shown when a game card is activated.

use crate::core::models::Game;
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

/// Props for the game detail view.
pub struct GameDetailProps {
    pub game: Game,
}

/// Render the game detail view as a fullscreen panel.
pub fn game_detail_view(props: &GameDetailProps, c: &crate::ui::theme::SemanticColorTokens) -> Div {
    let game = &props.game;

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .p_8()
        .gap_6()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(&game.title)),
        )
        .child(
            div()
                .text_sm()
                .text_color(hex(&c.text_muted))
                .child(SharedString::from(format!("{} · {}", game.platform, game.id))),
        )
        .child(
            div()
                .flex()
                .gap_4()
                .child(hero_panel(game, c))
                .child(info_panel(game, c)),
        )
        .child(
            div()
                .flex()
                .gap_4()
                .child(play_cta(c))
                .child(engine_switcher(game, c)),
        )
        .child(save_slots(c))
        .child(
            div()
                .mt_auto()
                .text_xs()
                .text_color(hex(&c.text_muted))
                .child(SharedString::from(
                    "A/cross: play · B/circle: back · D-pad: navigate",
                )),
        )
}

/// Cover art placeholder panel.
fn hero_panel(game: &Game, c: &crate::ui::theme::SemanticColorTokens) -> Div {
    let has_cover = game.cover_path.is_some();
    div()
        .w(px(260.))
        .h(px(360.))
        .rounded(px(16.))
        .bg(if has_cover {
            hex(&c.bg_surface)
        } else {
            hex(&c.bg_elevated)
        })
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .text_color(if has_cover {
                    hex(&c.text_muted)
                } else {
                    hex(&c.text_secondary)
                })
                .text_sm()
                .child(if has_cover {
                    SharedString::from("Cover cached")
                } else {
                    SharedString::from("No cover art")
                }),
        )
}

/// Game metadata info panel.
fn info_panel(game: &Game, c: &crate::ui::theme::SemanticColorTokens) -> Div {
    let genres = if game.genres.is_empty() {
        "—".into()
    } else {
        game.genres.join(", ")
    };

    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap_2()
        .child(info_row("Release", &game.release_year.map(|y| y.to_string()).unwrap_or_else(|| "—".into()), c))
        .child(info_row("Rating", &game.rating.map(|r| format!("{:.1}", r)).unwrap_or_else(|| "—".into()), c))
        .child(info_row("Genres", &genres, c))
        .child(info_row("ROM", &game.rom_path, c))
        .child(info_row("Emulator", &game.emulator_id, c))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child("Summary"),
        )
        .child(
            div()
                .text_xs()
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(
                    game.summary.as_deref().unwrap_or("No summary available."),
                )),
        )
}

/// A single info row: label + value.
fn info_row(label: &str, value: &str, c: &crate::ui::theme::SemanticColorTokens) -> Div {
    div()
        .flex()
        .justify_between()
        .child(
            div()
                .text_xs()
                .text_color(hex(&c.text_muted))
                .child(SharedString::from(label)),
        )
        .child(
            div()
                .text_xs()
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(value)),
        )
}

/// Play CTA button.
fn play_cta(c: &crate::ui::theme::SemanticColorTokens) -> Div {
    div()
        .w(px(200.))
        .h(px(64.))
        .rounded(px(10.))
        .bg(hex(&c.accent_primary))
        .flex()
        .items_center()
        .justify_center()
        .text_color(hex(&c.bg_base))
        .font_weight(FontWeight::BOLD)
        .text_lg()
        .child("Play")
}

/// Emulator switcher panel.
fn engine_switcher(game: &Game, c: &crate::ui::theme::SemanticColorTokens) -> Div {
    div()
        .w(px(200.))
        .h(px(64.))
        .rounded(px(10.))
        .bg(hex(&c.bg_elevated))
        .flex()
        .items_center()
        .justify_center()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child("Engine"),
        )
        .child(
            div()
                .text_xs()
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(&game.emulator_id)),
        )
}

/// Save slots panel.
fn save_slots(c: &crate::ui::theme::SemanticColorTokens) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child("Save States"),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .child(save_slot("Slot 1", c))
                .child(save_slot("Slot 2", c))
                .child(save_slot("Slot 3", c))
                .child(save_slot("Slot 4", c)),
        )
}

/// A single save slot.
fn save_slot(label: &str, c: &crate::ui::theme::SemanticColorTokens) -> Div {
    div()
        .w(px(80.))
        .h(px(80.))
        .rounded(px(8.))
        .bg(hex(&c.bg_elevated))
        .flex()
        .items_center()
        .justify_center()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(label)),
        )
        .child(
            div()
                .text_xs()
                .text_color(hex(&c.text_muted))
                .child("Empty"),
        )
}
