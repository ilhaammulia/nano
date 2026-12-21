//! Console design system: full-bleed backdrop with scrims, 16:9 shelf cards,
//! utility tiles and small labelled chips. See `docs/UI_REDESIGN.md`.

use crate::core::models::Game;
use crate::ui::components::buttons::{alpha, hex};
use crate::ui::components::icons::{icon, Icon};
use crate::ui::theme::SemanticColorTokens as Colors;
use gpui_kit::prelude::*;
use gpui_kit::{
    div, img, linear_color_stop, linear_gradient, px, AnyElement, Background, Div, FontWeight, ObjectFit,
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

/// Vertical gradient from `top_alpha` to `bottom_alpha` of the base colour.
fn fade_v(c: &Colors, top_alpha: &str, bottom_alpha: &str) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(hex(&alpha(&c.bg_base, top_alpha)), 0.0),
        linear_color_stop(hex(&alpha(&c.bg_base, bottom_alpha)), 1.0),
    )
}

/// Full-bleed backdrop: the game's art, washed with the base colour and faded into
/// the base at the top, left and bottom so the chrome and text stay readable.
/// `dim` (0..=1) darkens the whole picture further (Library uses a calmer backdrop).
pub fn backdrop(art: Option<PathBuf>, dim: f32, c: &Colors) -> Div {
    let mut root = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .overflow_hidden()
        .bg(hex(&c.bg_base));
    if let Some(path) = art {
        root = root.child(
            img(path)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .object_fit(ObjectFit::Cover),
        );
    }
    // Merge the overall wash (0.30) and optional `dim` into a single full-screen pass
    // instead of stacking two overlapping translucent layers over the whole viewport.
    let dim_alpha = dim.clamp(0.0, 1.0);
    let combined = 1.0 - (1.0 - 0.30f32) * (1.0 - dim_alpha);
    let wash = format!("{:02X}", (combined * 255.0).round() as u8);
    root = root.child(div().absolute().top_0().left_0().size_full().bg(hex(&alpha(&c.bg_base, &wash))));
    // Top scrim: solid under the system bar, clearing into the art.
    root
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(200.))
                .bg(fade_v(c, "e6", "00")),
        )
        // Left wash: gives the hero title a dark ground to sit on.
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(hex(&alpha(&c.bg_base, "c8")), 0.0),
                    linear_color_stop(hex(&alpha(&c.bg_base, "00")), 0.58),
                )),
        )
        // Bottom fade: art sinks into the base colour behind the title and shelf.
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(440.))
                .bg(fade_v(c, "00", "fa")),
        )
}

/// Small uppercase tracked label (section eyebrow, platform, meta).
pub fn eyebrow(text: impl Into<SharedString>, c: &Colors) -> Div {
    div()
        .text_size(gpui_kit::rems(13. / 16.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(&c.text_secondary))
        .child(text.into())
}

/// Rounded badge, e.g. platform or sync state.
pub fn meta_chip(text: impl Into<SharedString>, c: &Colors) -> Div {
    div()
        .h(px(30.))
        .px_3()
        .rounded(px(15.))
        .flex()
        .items_center()
        .bg(hex(&alpha(&c.text_primary, "1a")))
        .text_size(gpui_kit::rems(13. / 16.))
        .font_weight(FontWeight::BOLD)
        .text_color(hex(&c.text_primary))
        .child(text.into())
}

/// A 16:9 shelf card. The focused card grows inside its slot, lifts, gets the 3 px
/// focus ring and a soft shadow, and shows its title larger over a bottom scrim.
/// The slot width is always the grown size, so neighbours slide instead of jumping.
pub fn shelf_card(
    scope: &'static str,
    index: usize,
    id: impl Into<gpui_kit::ElementId>,
    game: &Game,
    base_w: f32,
    base_h: f32,
    focused: bool,
    c: &Colors,
) -> Stateful<Div> {
    let grow = 26.0;
    let pop = if focused { crate::ui::components::motion::focus_pop(scope, index, 170) } else { 1.0 };
    let w = if focused { base_w + grow * pop } else { base_w };
    let h = if focused { base_h + grow * 9.0 / 16.0 * pop } else { base_h };
    let lift = if focused { 6.0 * pop } else { 0.0 };
    let radius = 14.0;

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

    let mut card = div()
        .id(id)
        .relative()
        .top(px(-lift))
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(radius))
        .overflow_hidden()
        .cursor_pointer()
        .bg(hex(&c.bg_elevated))
        .border_3()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&alpha(&c.line(), "55")) })
        .when(focused && !crate::ui::components::busy::reduce_motion(), |d| d.shadow_lg())
        .when(!focused, |d| {
            let ring = alpha(&c.focus_ring, "b0");
            d.hover(move |s| s.border_color(hex(&ring)))
        });

    let inner_r = (radius - 3.0).max(0.0);
    card = match art {
        Some(path) => card.child(
            img(path)
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(px(inner_r))
                .object_fit(ObjectFit::Cover),
        ),
        None => card.child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .rounded(px(inner_r))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&c.bg_surface))
                .text_size(gpui_kit::rems(44. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&alpha(&c.accent_secondary, "aa")))
                .child(SharedString::from(crate::ui::components::game_card::monogram(&game.title))),
        ),
    };

    // Bottom scrim + title. Focused cards get a stronger scrim and a larger title.
    let scrim = if focused { "e6" } else { "a8" };
    let title_px = if focused { 22.0 } else { 17.0 };
    card
        .when(game.is_favorite, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(10.))
                    .right(px(10.))
                    .size(px(26.))
                    .rounded(px(13.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hex(&alpha(&c.bg_base, "b8")))
                    .child(icon(Icon::Star, 14., &c.accent_secondary)),
            )
        })
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(h * 0.58))
                .rounded_b(px(inner_r))
                .bg(fade_v(c, "00", scrim)),
        )
        .child(
            div()
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .px(px(if focused { 16. } else { 12. }))
                .pb(px(if focused { 14. } else { 10. }))
                .flex()
                .flex_col()
                .gap_0p5()
                .when(focused, |d| {
                    d.child(
                        div()
                            .text_size(gpui_kit::rems(12. / 16.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(&c.accent_secondary))
                            .child(SharedString::from(game.platform.to_uppercase())),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(gpui_kit::rems(title_px / 16.))
                        .font_weight(if focused { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.clone())),
                ),
        )
}

/// End-of-shelf utility tile (Library, Add games): no art, icon + label on a soft glass
/// surface. The focused tile grows inside its slot like a game card.
pub fn utility_card(
    index: usize,
    id: impl Into<gpui_kit::ElementId>,
    glyph: Icon,
    title: &str,
    subtitle: &str,
    focused: bool,
    base_w: f32,
    base_h: f32,
    c: &Colors,
) -> Stateful<Div> {
    let pop = if focused { crate::ui::components::motion::focus_pop("home-util", index, 170) } else { 1.0 };
    let w = if focused { base_w + 26.0 * pop } else { base_w };
    let h = if focused { base_h + 26.0 * 9.0 / 16.0 * pop } else { base_h };
    let lift = if focused { 6.0 * pop } else { 0.0 };
    let icon_color = if focused { c.accent_secondary.clone() } else { c.text_secondary.clone() };
    div()
        .id(id)
        .relative()
        .top(px(-lift))
        .w(px(w))
        .h(px(h))
        .flex_none()
        .rounded(px(14.))
        .overflow_hidden()
        .cursor_pointer()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .bg(hex(&alpha(&c.bg_elevated, if focused { "f0" } else { "b8" })))
        .border_3()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&alpha(&c.line(), "88")) })
        .when(focused && !crate::ui::components::busy::reduce_motion(), |d| d.shadow_lg())
        .when(!focused, |d| {
            let ring = alpha(&c.focus_ring, "b0");
            d.hover(move |s| s.border_color(hex(&ring)))
        })
        .child(icon(glyph, if focused { 46. } else { 38. }, &icon_color))
        .child(
            div()
                .text_size(gpui_kit::rems(if focused { 22. } else { 19. } / 16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(title.to_string())),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(13. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_muted))
                .child(SharedString::from(subtitle.to_uppercase())),
        )
}

/// Library grid tile: a 2:3 cover with the game title and platform underneath.
/// The focused tile lifts a few pixels, gets the 3 px focus ring and a brighter caption.
pub fn library_tile(
    scope: &'static str,
    index: usize,
    id: impl Into<gpui_kit::ElementId>,
    game: &Game,
    w: f32,
    tile_h: f32,
    focused: bool,
    c: &Colors,
) -> Stateful<Div> {
    let pop = if focused { crate::ui::components::motion::focus_pop(scope, index, 170) } else { 1.0 };
    let lift = if focused { 4.0 * pop } else { 0.0 };
    let cover = game
        .cover_path
        .as_ref()
        .filter(|p| crate::rom::thumbs::media_exists(p))
        .map(|p| crate::rom::thumbs::card_image(p));
    let face: AnyElement = match cover {
        Some(path) => img(path)
            .size_full()
            .rounded(px(9.))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .size_full()
            .rounded(px(9.))
            .flex()
            .items_center()
            .justify_center()
            .bg(hex(&c.bg_elevated))
            .text_size(gpui_kit::rems(52. / 16.))
            .font_weight(FontWeight::BOLD)
            .text_color(hex(&alpha(&c.accent_secondary, "99")))
            .child(SharedString::from(crate::ui::components::game_card::monogram(&game.title)))
            .into_any_element(),
    };
    let title_color = if focused { c.text_primary.clone() } else { c.text_secondary.clone() };
    let plat_color = if focused { c.accent_secondary.clone() } else { c.text_muted.clone() };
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
                .top(px(-lift))
                .w(px(w))
                .h(px(tile_h))
                .rounded(px(12.))
                .overflow_hidden()
                .bg(hex(&c.bg_surface))
                .border_3()
                .border_color(if focused { hex(&c.focus_ring) } else { hex(&alpha(&c.line(), "66")) })
                .when(focused && !crate::ui::components::busy::reduce_motion(), |d| d.shadow_lg())
                .when(!focused, |d| {
                    let ring = alpha(&c.focus_ring, "b0");
                    d.hover(move |s| s.border_color(hex(&ring)))
                })
                .child(face)
                .when(game.is_favorite, |d| {
                    d.child(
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
                            .child(icon(Icon::Star, 14., &c.accent_secondary)),
                    )
                }),
        )
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(gpui_kit::rems(17. / 16.))
                .font_weight(if focused { FontWeight::BOLD } else { FontWeight::SEMIBOLD })
                .text_color(hex(&title_color))
                .child(SharedString::from(game.title.clone())),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .child(crate::ui::components::icons::emulator_logo(&game.platform, 14.))
                .child(
                    div()
                        .text_size(gpui_kit::rems(12. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&plat_color))
                        .child(SharedString::from(game.platform.to_uppercase())),
                ),
        )
}

/// Translucent glass panel for content floating over art.
pub fn glass(c: &Colors) -> Div {
    div()
        .rounded(px(14.))
        .bg(hex(&alpha(&c.bg_surface, "d9")))
        .border_1()
        .border_color(hex(&alpha(&c.line(), "80")))
}
