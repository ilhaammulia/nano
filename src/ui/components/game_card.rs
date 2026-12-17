//! A fixed-size cover card for the home grid. The focused card gets an accent ring and
//! shadow; every card shows its title over the cover.
//! Clicking an unfocused card focuses it; clicking the focused card launches the game.

use crate::core::models::Game;
use crate::ui::components::buttons::hex;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, Context, FontWeight, MouseButton, MouseDownEvent, ObjectFit, SharedString};

pub struct GameCardProps {
    pub game: Game,
    pub focused: bool,
    pub index: usize,
    pub scale: f32,
}

/// "God of War II" -> "GW", "Tekken" -> "TE".
fn monogram(title: &str) -> String {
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

pub fn game_card(
    props: GameCardProps,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let index = props.index;
    let focused = props.focused;
    let game = props.game;
    let scale = props.scale;
    let spx = |v: f32| px(v * scale);
    let (w, h) = (180. * scale, 270. * scale);

    // Only the focused card decodes its cover, so at most one cover bitmap lives in memory
    // at a time. Every other card shows its monogram until it gains focus.
    let cover = if focused {
        game.cover_path
            .as_ref()
            .filter(|p| std::path::Path::new(p).exists())
            .map(|p| crate::rom::thumbs::card_image(p))
    } else {
        None
    };
    let has_cover = cover.is_some();

    let face = match cover {
        Some(path) => div()
            .size_full()
            .child(img(path).size_full().object_fit(ObjectFit::Cover))
            .into_any_element(),
        None => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(hex(&c.bg_surface))
            .child(
                div()
                    .text_color(hex(&with_alpha(&c.accent_secondary, "88")))
                    .text_size(gpui_kit::rems(72. * scale / 16.))
                    .font_weight(FontWeight::BOLD)
                    .child(SharedString::from(monogram(&game.title))),
            )
            .into_any_element(),
    };

    // Platform badge, top left.
    let badge = div()
        .absolute()
        .top(spx(2.))
        .left(spx(2.))
        .px(spx(2.))
        .py(spx(0.5))
        .rounded(spx(9999.))
        .bg(hex(&with_alpha(&c.bg_base, "E6")))
        .border_1()
        .border_color(hex(&c.line()))
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(&c.text_secondary))
        .child(SharedString::from(game.platform.clone()));

    // Title strip along the bottom: always for covers without text, full size when focused.
    let title_strip = div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .px(spx(3.))
        .py(spx(2.))
        .bg(hex(&with_alpha(&c.bg_base, if focused { "F2" } else { "D9" })))
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_size(gpui_kit::rems(14. * scale / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .overflow_hidden()
                .max_h(spx(40.))
                .child(SharedString::from(game.title.clone())),
        )
        .when(focused, |d| {
            d.child(
                div()
                    .text_xs()
                    .text_color(hex(&c.text_secondary))
                    .child(SharedString::from(if game.playtime_seconds > 0 {
                        format!("{} min played", game.playtime_seconds / 60)
                    } else {
                        "Press A to play".to_string()
                    })),
            )
        });

    let mut card = div()
        .relative()
        .size_full()
        .child(face)
        .child(badge)
        .child(title_strip);
    if game.is_favorite {
        card = card.child(
            div()
                .absolute()
                .top(spx(2.))
                .right(spx(2.))
                .text_color(hex(&c.accent_secondary))
                .child("★"),
        );
    }
    let _ = has_cover;

    div()
        .id(("tile", index))
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(spx(12.))
        .overflow_hidden()
        .cursor_pointer()
        .bg(hex(&c.bg_surface))
        // Flat: a 1px border normally, a 2px bright violet ring when focused. No shadows.
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&c.line()) })
        .when(focused, |d| d.border_2())
        .when(!focused, |d| d.border_1())
        .child(card)
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                this.open_card_menu(index, ev.position, cx);
            }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.tile_clicked(index, cx);
        }))
}
