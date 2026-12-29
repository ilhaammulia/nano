//! Shared visual pieces: game cards, cover tiles, tinted platform chips and small icon + text
//! facts. See `docs/UI_REDESIGN.md`.

use crate::core::models::Game;
use crate::ui::components::buttons::{alpha, hex};
use crate::ui::components::icons::{icon, Icon};
use crate::ui::theme::SemanticColorTokens as Colors;
use gpui_kit::prelude::*;
use gpui_kit::{
    div, img, px, AnyElement, Div, FontWeight, ObjectFit,
    SharedString, Stateful,
};
use std::path::PathBuf;

/// The art a game should show: backdrop (16:9) when present, otherwise its cover.
pub fn game_art(game: &Game) -> Option<PathBuf> {
    game.backdrop_path
        .as_ref()
        .filter(|p| crate::rom::thumbs::media_exists(p))
        .or_else(|| game.cover_path.as_ref().filter(|p| crate::rom::thumbs::media_exists(p)))
        .map(|p| crate::rom::thumbs::hero_image(p))
}

/// Tint for a platform's chip, taken from the active theme's own hues.
fn platform_tint<'a>(platform: &str, c: &'a Colors) -> &'a str {
    match platform.to_uppercase().as_str() {
        "PS2" => &c.tag_blue,
        "PS1" | "PSX" => &c.tag_orange,
        "PSP" => &c.tag_teal,
        "GC" | "GAMECUBE" => &c.tag_purple,
        "3DS" => &c.tag_red,
        "ANDROID" => &c.status_success,
        _ => &c.text_secondary,
    }
}

/// Small softly tinted platform label.
pub fn platform_chip(platform: &str, c: &Colors) -> Div {
    let tint = platform_tint(platform, c);
    div()
        .h(px(22.))
        .px_2()
        .flex_none()
        .rounded(px(7.))
        .flex()
        .items_center()
        .bg(hex(&alpha(tint, "24")))
        .text_size(gpui_kit::rems(12. / 16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(tint))
        .child(SharedString::from(crate::emulator::registry::short_name(platform).to_uppercase()))
}

/// One small fact: a quiet icon and its text ("3.5 h played").
pub fn fact(glyph: Icon, text: impl Into<SharedString>, c: &Colors) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .text_size(gpui_kit::rems(13. / 16.))
        .text_color(hex(&c.text_secondary))
        .child(icon(glyph, 15., &c.text_muted))
        .child(text.into())
}

/// Rounded quiet label, e.g. a year or genre.
pub fn meta_chip(text: impl Into<SharedString>, c: &Colors) -> Div {
    div()
        .h(px(28.))
        .px_3()
        .rounded(px(8.))
        .flex()
        .items_center()
        .bg(hex(&c.soft()))
        .text_size(gpui_kit::rems(13. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(hex(&c.text_secondary))
        .child(text.into())
}

/// Round star badge in the corner of a favourite's art.
fn favorite_badge(c: &Colors) -> Div {
    div()
        .absolute()
        .top(px(8.))
        .right(px(8.))
        .size(px(26.))
        .rounded(px(13.))
        .flex()
        .items_center()
        .justify_center()
        .bg(hex(&alpha(&c.bg_base, "b8")))
        .child(icon(Icon::Star, 14., &c.accent_secondary))
}

/// Panel shared by every shelf card. The 2 px ring is always there so focus moves nothing.
fn card_shell(id: impl Into<gpui_kit::ElementId>, w: f32, h: f32, focused: bool, c: &Colors) -> Stateful<Div> {
    let hover = c.bg_elevated.clone();
    div()
        .id(id)
        .w(px(w))
        .h(px(h))
        .flex_none()
        .flex()
        .flex_col()
        .rounded(px(CARD_RADIUS))
        .overflow_hidden()
        .cursor_pointer()
        .border_2()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&alpha(&c.bg_base, "00")) })
        .bg(hex(&if focused { c.focus_fill() } else { c.bg_surface.clone() }))
        .when(!focused, |d| d.hover(move |s| s.bg(hex(&hover))))
}

const CARD_RADIUS: f32 = 14.0;

/// Shelf card: 16:9 art on top, then the title, a platform chip and the time played.
pub fn shelf_card(
    id: impl Into<gpui_kit::ElementId>,
    game: &Game,
    w: f32,
    h: f32,
    focused: bool,
    c: &Colors,
) -> Stateful<Div> {
    let backdrop = game
        .backdrop_path
        .as_ref()
        .filter(|p| crate::rom::thumbs::media_exists(p));
    let cover = game
        .cover_path
        .as_ref()
        .filter(|p| crate::rom::thumbs::media_exists(p));
    let art = backdrop
        .and_then(|p| crate::rom::thumbs::shelf_thumb(p))
        .or_else(|| cover.map(|p| crate::rom::thumbs::card_image(p)))
        .or_else(|| backdrop.map(PathBuf::from));
    let inner_r = CARD_RADIUS - 2.0;
    let art_h = ((w - 4.0) * 9.0 / 16.0).round();
    let face = div()
        .relative()
        .w_full()
        .h(px(art_h))
        .flex_none()
        .rounded_t(px(inner_r))
        .overflow_hidden()
        .bg(hex(&c.soft()));
    let face = match art {
        Some(path) => face.child(img(path).size_full().rounded_t(px(inner_r)).object_fit(ObjectFit::Cover)),
        None => face.flex().items_center().justify_center().child(
            div()
                .text_size(gpui_kit::rems(34. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_muted))
                .child(SharedString::from(crate::ui::components::game_card::monogram(&game.title))),
        ),
    };
    let played = short_playtime(game.playtime_seconds);
    card_shell(id, w, h, focused, c)
        .child(face.when(game.is_favorite, |d| d.child(favorite_badge(c))))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .px_3()
                .flex()
                .flex_col()
                .justify_center()
                .gap_1p5()
                .child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(gpui_kit::rems(15. / 16.))
                        .line_height(gpui_kit::rems(19. / 16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.clone())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(platform_chip(&game.platform, c))
                        .when(!played.is_empty(), |d| d.child(fact(Icon::Clock, played, c))),
                ),
        )
}

/// "45 min" or "3.5 h"; empty when the game was hardly played.
pub fn short_playtime(secs: u64) -> String {
    match secs {
        0..=59 => String::new(),
        60..=5999 => format!("{} min", secs / 60),
        _ => format!("{:.1} h", secs as f32 / 3600.0),
    }
}

/// End-of-shelf tile (Library, Add games): an icon in a soft circle with a label.
pub fn utility_card(
    id: impl Into<gpui_kit::ElementId>,
    glyph: Icon,
    title: &str,
    subtitle: &str,
    focused: bool,
    w: f32,
    h: f32,
    c: &Colors,
) -> Stateful<Div> {
    let tint = if focused { &c.accent_secondary } else { &c.text_secondary };
    card_shell(id, w, h, focused, c)
        .items_center()
        .justify_center()
        .gap_1()
        .child(
            div()
                .size(px(52.))
                .mb_2()
                .rounded(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&c.soft()))
                .child(icon(glyph, 24., tint)),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(15. / 16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(13. / 16.))
                .text_color(hex(&c.text_muted))
                .child(SharedString::from(subtitle.to_string())),
        )
}

/// Library grid tile: a 2:3 cover with the game title and platform underneath.
/// The focused tile lifts a few pixels, gets the focus ring and a brighter caption.
pub fn library_tile(
    id: impl Into<gpui_kit::ElementId>,
    game: &Game,
    w: f32,
    tile_h: f32,
    focused: bool,
    c: &Colors,
) -> Stateful<Div> {
    let cover = game
        .cover_path
        .as_ref()
        .filter(|p| crate::rom::thumbs::media_exists(p))
        .map(|p| crate::rom::thumbs::card_image(p));
    let face: AnyElement = match cover {
        Some(path) => img(path)
            .size_full()
            .rounded(px(10.))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .size_full()
            .rounded(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .bg(hex(&c.bg_elevated))
            .text_size(gpui_kit::rems(52. / 16.))
            .font_weight(FontWeight::BOLD)
            .text_color(hex(&c.text_muted))
            .child(SharedString::from(crate::ui::components::game_card::monogram(&game.title)))
            .into_any_element(),
    };
    let title_color = if focused { c.text_primary.clone() } else { c.text_secondary.clone() };
    div()
        .id(id)
        .w(px(w))
        .flex_none()
        .flex()
        .flex_col()
        .gap_2()
        .cursor_pointer()
        .child(
            div()
                .relative()
                .w(px(w))
                .h(px(tile_h))
                .rounded(px(12.))
                .overflow_hidden()
                .bg(hex(&c.bg_surface))
                .border_2()
                .border_color(if focused { hex(&c.focus_ring) } else { hex(&alpha(&c.bg_base, "00")) })
                .when(!focused, |d| {
                    let ring = alpha(&c.focus_ring, "b0");
                    d.hover(move |s| s.border_color(hex(&ring)))
                })
                .child(face)
                .when(game.is_favorite, |d| d.child(favorite_badge(c))),
        )
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(gpui_kit::rems(15. / 16.))
                .font_weight(if focused { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                .text_color(hex(&title_color))
                .child(SharedString::from(game.title.clone())),
        )
        .child(div().flex().child(platform_chip(&game.platform, c)))
}
