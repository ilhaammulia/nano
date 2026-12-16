//! A fixed-size cover card for the home grid. The focused card gets an accent ring and
//! shadow; every card shows its title over the cover.
//! Clicking an unfocused card focuses it; clicking the focused card launches the game.

use crate::core::models::Game;
use crate::ui::components::buttons::hex;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, hsla, img, linear_color_stop, linear_gradient, point, px, BoxShadow, Context, FontWeight, ObjectFit, SharedString};
use std::path::PathBuf;

pub struct GameCardProps {
    pub game: Game,
    pub focused: bool,
    pub index: usize,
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

/// A theme color as a translucent glow color.
fn glow(color: &str, alpha: f32) -> gpui_kit::Hsla {
    let mut h: gpui_kit::Hsla = hex(color).into();
    h.a = alpha;
    h
}

pub fn game_card(
    props: GameCardProps,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let index = props.index;
    let focused = props.focused;
    let game = props.game;
    let (w, h) = (180., 270.);

    let cover = game
        .cover_path
        .as_ref()
        .filter(|p| std::path::Path::new(p).exists())
        .map(|p| PathBuf::from(p.clone()));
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
            .bg(linear_gradient(
                160.,
                linear_color_stop(hex(&c.bg_elevated), 0.),
                linear_color_stop(hex(&c.bg_surface), 1.),
            ))
            .child(
                div()
                    .text_color(hex(&with_alpha(&c.accent_primary, "88")))
                    .text_size(px(72.))
                    .font_weight(FontWeight::BOLD)
                    .child(SharedString::from(monogram(&game.title))),
            )
            .into_any_element(),
    };

    // Platform badge, top left.
    let badge = div()
        .absolute()
        .top_2()
        .left_2()
        .px_2()
        .py_0p5()
        .rounded(px(6.))
        .bg(hex(&with_alpha(&c.bg_base, "D9")))
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(hex(&c.accent_primary))
        .child(SharedString::from(game.platform.clone()));

    // Title strip along the bottom: always for covers without text, full size when focused.
    let title_strip = div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .px_3()
        .py_2()
        .pt_6()
        .bg(linear_gradient(
            180.,
            linear_color_stop(hex(&with_alpha(&c.bg_base, "00")), 0.),
            linear_color_stop(hex(&with_alpha(&c.bg_base, if focused { "F5" } else { "E0" })), 0.55),
        ))
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .overflow_hidden()
                .max_h(px(40.))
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
                .top_2()
                .right_2()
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
        .rounded(px(14.))
        .overflow_hidden()
        .cursor_pointer()
        .border_2()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&with_alpha(&c.text_primary, "14")) })
        // Soft shadow for depth on every card; focused cards glow violet and pink.
        .shadow(if focused {
            vec![
                BoxShadow { color: glow(&c.accent_primary, 0.55), offset: point(px(0.), px(0.)), blur_radius: px(30.), spread_radius: px(2.), inset: false },
                BoxShadow { color: glow(&c.accent_secondary, 0.35), offset: point(px(0.), px(10.)), blur_radius: px(34.), spread_radius: px(0.), inset: false },
            ]
        } else {
            vec![BoxShadow { color: hsla(0., 0., 0., 0.45), offset: point(px(0.), px(6.)), blur_radius: px(14.), spread_radius: px(0.), inset: false }]
        })
        .child(card)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.tile_clicked(index, cx);
        }))
}
