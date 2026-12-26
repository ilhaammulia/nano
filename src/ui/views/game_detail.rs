//! Game Details, two-column console layout: the game art on the left with the action
//! buttons (Play first) directly under it, and the game information on the right:
//! title, platform, play stats, facts and summary. Only the theme colors differ.

use crate::core::models::Game;
use crate::ui::components::buttons::{alpha, hex, pill_button};
use crate::ui::components::icons::{icon, Icon};
use crate::ui::theme::SemanticColorTokens;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, Context, Div, FontWeight, ObjectFit, SharedString, Stateful};

/// Number of rows in the action list: Play, Favorite, Saves & Cloud, Game Options.
pub const HUB_ACTIONS: usize = 4;

/// Menu items shown when opening the Game Options submenu under Saves & Cloud.
pub const HUB_CONTEXT_ITEMS: [&str; 5] = [
    "Update info & cover",
    "Choose metadata",
    "Show in folder",
    "Add to Favorites",
    "Remove game (keeps saves)",
];

/// Props for the game detail view.
pub struct GameDetailProps {
    pub game: Game,
    /// Focused action row (0 = Play).
    pub focused: usize,
    /// Optional RetroAchievements progress label (e.g. `"12 / 40 (30%)"`).
    pub achievements: Option<String>,
    /// Window size, used to fit the art and buttons without scrolling.
    pub win_w: f32,
    pub win_h: f32,
}

/// "Yesterday", "3 days ago" or a date; "Never" when the game was not played yet.
fn last_played_text(ts: Option<i64>) -> String {
    let Some(ts) = ts else { return "Never".into() };
    let Some(when) = chrono::DateTime::from_timestamp(ts, 0) else { return "Never".into() };
    let when = when.with_timezone(&chrono::Local);
    let days = (chrono::Local::now().date_naive() - when.date_naive()).num_days();
    match days {
        i64::MIN..=0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=13 => format!("{days} days ago"),
        _ => when.format("%b %-d, %Y").to_string(),
    }
}

/// "72 minutes", "3.5 hours", or "Not played yet".
fn playtime_text(secs: u64) -> String {
    match secs {
        0..=59 => "Not played yet".into(),
        60..=5999 => format!("{} minutes", secs / 60),
        _ => format!("{:.1} hours", secs as f32 / 3600.0),
    }
}

/// "4.2 GB", "512 MB", "300 KB" or "800 B".
fn size_text(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Render the game detail view as a fullscreen panel.
pub fn game_detail_view(
    props: &GameDetailProps,
    c: &SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let game = &props.game;
    let left = detail_left_column(game, props, c, cx);
    let info = detail_info_column(game, props.achievements.clone(), c);
    let backdrop = detail_backdrop(game, props.win_h, c);

    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .bg(hex(&c.bg_base))
        .child(backdrop)
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .child(left)
                .child(info),
        )
}

fn detail_left_column(
    game: &Game,
    props: &GameDetailProps,
    c: &SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> Div {
    let avail_h = (props.win_h - 103.0).max(360.0);
    let col_pad = 28.0;
    let back_h = 40.0;
    let gaps = 12.0 + 16.0;
    let rows_h = 50.0 * HUB_ACTIONS as f32 + 8.0 * (HUB_ACTIONS as f32 - 1.0);
    let max_col_w = (props.win_w * 0.34).clamp(280.0, 520.0);
    let art_h = (avail_h - 2.0 * col_pad - back_h - gaps - rows_h)
        .max(120.0)
        .min(max_col_w * 1.5);
    let art_w = art_h * 2.0 / 3.0;
    let col_w = art_w.max(280.0).min(max_col_w.max(280.0));

    let exists = |p: &&String| crate::rom::thumbs::media_exists(p);
    let art_path = game
        .cover_path
        .as_ref()
        .filter(exists)
        .map(std::path::PathBuf::from)
        .or_else(|| {
            game.backdrop_path
                .as_ref()
                .filter(exists)
                .map(|p| crate::rom::thumbs::hero_image(p))
        });

    let mut art = div()
        .id("hub-art")
        .relative()
        .w(px(art_w))
        .h(px(art_h))
        .flex_none()
        .overflow_hidden()
        .rounded(px(14.))
        .bg(hex(&c.bg_elevated));
    match art_path {
        Some(path) => {
            art = art.child(
                img(path)
                    .size_full()
                    .rounded(px(14.))
                    .object_fit(ObjectFit::Cover),
            );
        }
        None => {
            art = art.child(
                div()
                    .size_full()
                    .rounded(px(14.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(gpui_kit::rems(16. / 16.))
                    .text_color(hex(&c.text_muted))
                    .child("No cover art yet"),
            );
        }
    }
    let back = pill_button("hub-back", "←  Back", false, c, cx).on_click(cx.listener(
        |this, _, _, cx| {
            if this.nav.current() == Some(&crate::ui::View::GameHub) {
                this.nav.pop();
            }
            this.current_game = None;
            cx.notify();
        },
    ));

    let fav_label = if game.is_favorite { "Remove favorite" } else { "Add to favorites" };
    let fav_icon = if game.is_favorite { Icon::Star } else { Icon::StarOutline };
    let rows: [(Icon, &str); HUB_ACTIONS] = [
        (Icon::Play, "Play"),
        (fav_icon, fav_label),
        (Icon::Cloud, "Saves & cloud"),
        (Icon::Gear, "Game options"),
    ];
    let mut buttons = div().w(px(col_w)).flex().flex_col().gap_2();
    for (i, (glyph, label)) in rows.into_iter().enumerate() {
        let focused = i == props.focused;
        let pop = if focused {
            crate::ui::components::motion::focus_pop("game-detail", i, 150)
        } else {
            1.0
        };
        // Play always carries the accent; the ring shows where focus is.
        let fill = match (i, focused) {
            (0, _) => c.accent_primary.clone(),
            (_, true) => c.focus_fill(),
            _ => c.soft(),
        };
        let fg = if i == 0 { c.on_fill(&fill) } else { c.text_primary.clone() };
        let ring = match (i, focused) {
            (0, true) => c.text_primary.clone(),
            (_, true) => c.focus_ring.clone(),
            _ => alpha(&c.bg_base, "00"),
        };
        let hover = crate::ui::mix(&fill, &c.text_primary, 0.08);
        let row_label = if i == 3 { format!("{label}  ›") } else { label.to_string() };
        buttons = buttons.child(
            div()
                .id(("hub-action", i))
                .relative()
                .left(px(if focused { (1.0 - pop) * 10.0 } else { 0.0 }))
                .h(px(50.))
                .w_full()
                .px_4()
                .gap_3()
                .flex()
                .items_center()
                .rounded(px(10.))
                .cursor_pointer()
                .border_2()
                .border_color(hex(&ring))
                .bg(hex(&fill))
                .text_color(hex(&fg))
                .hover(move |st| st.bg(hex(&hover)))
                .text_size(gpui_kit::rems(16. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .child(icon(glyph, 19., &fg))
                .child(SharedString::from(row_label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hub_focus = i;
                    this.hub_activate(i, cx);
                })),
        );
    }

    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_4()
        .p(px(col_pad))
        .child(div().h(px(back_h)).flex().items_center().child(back))
        .child(div().w(px(col_w)).flex().justify_center().child(art))
        .child(buttons)
}

fn detail_info_column(
    game: &Game,
    achievements: Option<String>,
    c: &SemanticColorTokens,
) -> Stateful<Div> {
    let stat = |glyph: Icon, label: &'static str, value: String| {
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .size(px(40.))
                    .flex_none()
                    .rounded(px(10.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hex(&c.soft()))
                    .child(icon(glyph, 19., &c.accent_secondary)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(gpui_kit::rems(13. / 16.))
                            .text_color(hex(&c.text_muted))
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(gpui_kit::rems(16. / 16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(hex(&c.text_primary))
                            .child(SharedString::from(value)),
                    ),
            )
    };

    let game_size = cached_rom_size(&game.rom_path)
        .map(size_text)
        .unwrap_or_else(|| "Unknown".into());

    let mut facts: Vec<String> = Vec::new();
    if let Some(year) = game.release_year {
        facts.push(year.to_string());
    }
    if let Some(rating) = game.rating {
        facts.push(format!("{rating:.1} / 10"));
    }
    if !game.genres.is_empty() {
        facts.push(game.genres.join(", "));
    }
    if !game.id.is_empty() && game.id.len() <= 16 {
        facts.push(game.id.clone());
    }

    let panel = || div().p_5().rounded(px(14.)).bg(hex(&c.bg_surface)).flex().flex_col().gap_4();
    div()
        .id("hub-info")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .pr(px(28.))
        // Lines the title up with the top of the cover, under the Back button.
        .pt(px(28. + 40. + 16.))
        .pb(px(28.))
        .flex()
        .flex_col()
        .gap_4()
        .child(
            panel()
                .child(
                    div()
                        .text_size(gpui_kit::rems(30. / 16.))
                        .line_height(gpui_kit::rems(38. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.clone())),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(crate::ui::components::icons::emulator_logo(&game.platform, 22.))
                        .child(crate::ui::components::console::platform_chip(&game.platform, c))
                        .children(
                            facts.into_iter().map(|fact| crate::ui::components::console::meta_chip(fact, c)),
                        )
                        .when(game.is_favorite, |d| {
                            d.child(crate::ui::components::console::fact(Icon::Star, "Favorite", c))
                        }),
                )
                .child(
                    div()
                        .pt_1()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x_8()
                        .gap_y_4()
                        .child(stat(Icon::Calendar, "Last played", last_played_text(game.last_played_at)))
                        .child(stat(Icon::Clock, "Play time", playtime_text(game.playtime_seconds)))
                        .child(stat(Icon::Disc, "Game size", game_size))
                        .when_some(achievements, |d, label| {
                            d.child(stat(Icon::Trophy, "Achievements", label))
                        }),
                ),
        )
        .child(
            panel()
                .gap_2()
                .child(
                    div()
                        .text_size(gpui_kit::rems(16. / 16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(&c.text_primary))
                        .child("About"),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(15. / 16.))
                        .line_height(gpui_kit::rems(23. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child(SharedString::from(
                            game.summary.clone().unwrap_or_else(|| "No description for this game yet.".into()),
                        )),
                ),
        )
}

/// The game's wide picture as a band across the top that fades into the page.
fn detail_backdrop(game: &Game, win_h: f32, c: &SemanticColorTokens) -> Div {
    let banner_source = game
        .backdrop_path
        .as_ref()
        .filter(|p| crate::rom::thumbs::media_exists(p))
        .or_else(|| {
            game.cover_path
                .as_ref()
                .filter(|p| crate::rom::thumbs::media_exists(p))
        })
        .cloned();

    div()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(win_h * 0.46))
        .overflow_hidden()
        .when_some(banner_source, |d, path| {
            let hero_path = crate::rom::thumbs::hero_image(&path);
            d.child(
                img(hero_path)
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .object_fit(ObjectFit::Cover),
            )
        })
        .child(div().absolute().top_0().left_0().size_full().bg(gpui_kit::linear_gradient(
            180.,
            gpui_kit::linear_color_stop(hex(&alpha(&c.bg_base, "66")), 0.0),
            gpui_kit::linear_color_stop(hex(&alpha(&c.bg_base, "ff")), 1.0),
        )))
}

/// Cached ROM size lookup so `game_detail_view` avoids walking the filesystem every frame.
fn cached_rom_size(rom_path: &str) -> Option<u64> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<u64>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Ok(map) = cache.lock() {
        if let Some(&val) = map.get(rom_path) {
            return val;
        }
    }
    let val = crate::rom::library::rom_size_bytes(rom_path);
    if let Ok(mut map) = cache.lock() {
        map.insert(rom_path.to_string(), val);
    }
    val
}
