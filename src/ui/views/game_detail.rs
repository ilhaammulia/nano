//! Game detail view: hero art, Play CTA, engine switcher, save slots.
//! Shown when a game card is activated.

use crate::core::models::Game;
use crate::ui::components::buttons::{hex, nano_button};
use crate::ui::NanoShell;
use gpui_kit::component::label::Label;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, App, Context, FontWeight, SharedString};

/// Props for the game detail view.
pub struct GameDetailProps {
    pub game: Game,
}

/// Render the game detail view as a fullscreen panel.
pub fn game_detail_view(
    props: &GameDetailProps,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let game = props.game.clone();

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
                .child(SharedString::from(game.title.clone())),
        )
        .child(Label::new(format!("{} · {}", game.platform, game.id)))
        .child(
            div()
                .flex()
                .gap_4()
                .child(hero_panel(&game, c))
                .child(info_panel(&game, c)),
        )
        .child(
            div()
                .flex()
                .gap_4()
                .child(
                    nano_button("detail-play", "Play", true, c, cx).w(px(200.)).h(px(64.)).on_click(
                        cx.listener({
                            let game_click = game.clone();
                            move |this, _, _, cx| {
                                this.current_game = Some(game_click.clone());
                                this.launch_game_hub(game_click.clone(), cx);
                                cx.notify();
                            }
                        }),
                    ),
                )
                .child(engine_switcher(&game, c)),
        )
        .child(save_slots(c, cx))
        .child(Label::new("A/cross: play · B/circle: back · D-pad: navigate"))
}

/// Cover art placeholder panel.
fn hero_panel(game: &Game, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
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
        .child(Label::new(if has_cover { "Cover cached" } else { "No cover art" }))
}

/// Game metadata info panel.
fn info_panel(game: &Game, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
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
        .child(info_row("Release", &game.release_year.map(|y| y.to_string()).unwrap_or_else(|| "—".into())))
        .child(info_row("Rating", &game.rating.map(|r| format!("{:.1}", r)).unwrap_or_else(|| "—".into())))
        .child(info_row("Genres", &genres))
        .child(info_row("ROM", &game.rom_path))
        .child(info_row("Emulator", &game.emulator_id))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child("Summary"),
        )
        .child(Label::new(
            game.summary.clone().unwrap_or_else(|| "No summary available.".into()),
        ))
}

/// A single info row: label + value.
fn info_row(label: &str, value: &str) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .child(Label::new(label.to_string()))
        .child(Label::new(value.to_string()))
}

/// Emulator switcher panel.
fn engine_switcher(game: &Game, c: &crate::ui::theme::SemanticColorTokens) -> impl IntoElement {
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
        .child(Label::new("Engine"))
        .child(Label::new(game.emulator_id.clone()))
}

/// Save slots panel.
fn save_slots(c: &crate::ui::theme::SemanticColorTokens, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(Label::new("Save States"))
        .child(
            div()
                .flex()
                .gap_3()
                .child(save_slot("Slot 1", c, cx))
                .child(save_slot("Slot 2", c, cx))
                .child(save_slot("Slot 3", c, cx))
                .child(save_slot("Slot 4", c, cx)),
        )
}

/// A single save slot.
fn save_slot(label: &str, c: &crate::ui::theme::SemanticColorTokens, cx: &App) -> impl IntoElement {
    nano_button(SharedString::from(format!("slot-{}", label)), format!("{} · Empty", label), false, c, cx)
        .w(px(160.))
}
