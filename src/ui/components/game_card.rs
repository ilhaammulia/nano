//! A game tile rendered as a clickable GPUI Kit button.

use crate::core::models::Game;
use crate::ui::components::buttons::nano_button;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{px, Context};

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
    let cover = if props.game.cover_path.is_some() { "cover" } else { "no cover" };
    let label = format!("{}  ·  {}  ·  {}", props.game.title, props.game.platform, cover);

    nano_button(("game", index), label, props.focused, c, cx)
        .w(px(360.))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.focused = index;
            cx.notify();
        }))
}
