//! A cover tile for the home carousel. The focused tile is larger and gets an
//! accent ring, like the SteamOS library. Clicking an unfocused tile focuses it;
//! clicking the focused tile launches the game.

use crate::core::models::Game;
use crate::ui::components::buttons::hex;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, Context, FontWeight, ObjectFit, SharedString};
use std::path::PathBuf;

pub struct GameCardProps {
    pub game: Game,
    pub focused: bool,
    pub index: usize,
}

pub fn game_card(
    props: GameCardProps,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let index = props.index;
    let focused = props.focused;
    let (w, h) = if focused { (208., 312.) } else { (160., 240.) };

    let cover = props
        .game
        .cover_path
        .as_ref()
        .filter(|p| std::path::Path::new(p).exists())
        .map(|p| PathBuf::from(p.clone()));

    let face = match cover {
        Some(path) => div()
            .size_full()
            .child(img(path).size_full().object_fit(ObjectFit::Cover))
            .into_any_element(),
        None => div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .p_3()
            .bg(hex(&c.bg_elevated))
            .child(
                div()
                    .text_3xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(&c.accent_primary))
                    .child(SharedString::from(props.game.platform.clone())),
            )
            .child(
                div()
                    .text_center()
                    .text_sm()
                    .text_color(hex(&c.text_primary))
                    .child(SharedString::from(props.game.title.clone())),
            )
            .into_any_element(),
    };

    div()
        .id(("tile", index))
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(12.))
        .overflow_hidden()
        .cursor_pointer()
        .border_4()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&c.bg_base) })
        .child(face)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.tile_clicked(index, cx);
        }))
}
