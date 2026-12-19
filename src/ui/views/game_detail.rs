//! Game Details, two-column console layout: the game art on the left with the action
//! buttons (Play first) directly under it, and the game information on the right:
//! title, platform, play stats, facts and summary. Only the theme colors differ.

use crate::core::models::Game;
use crate::ui::components::buttons::{hex, pill_button, zone_top};
use crate::ui::components::icons::{icon, Icon};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, Context, FontWeight, ObjectFit, SharedString};

/// Number of rows in the action list: Play, Favorite, Saves & Cloud, Game Options.
pub const HUB_ACTIONS: usize = 4;

/// Menu items shown when opening the Game Options submenu under Saves & Cloud.
pub const HUB_CONTEXT_ITEMS: [&str; 5] = [
    "Update info & cover",
    "Choose metadata from RAWG",
    "Find game in folder",
    "Favorite / unfavorite",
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
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let game = props.game.clone();

    // Left column sizing: a portrait 2:3 cover that shrinks so the cover plus the
    // action buttons always fit inside the window without scrolling. The buttons keep a
    // comfortable minimum width even when the cover gets narrow.
    let avail_h = (props.win_h - 127.0).max(360.0); // minus title bar and bottom bar
    let col_pad = 32.0;
    let back_h = 40.0;
    let gaps = 12.0 + 16.0; // back -> art, art -> buttons
    let rows_h = 64.0 * HUB_ACTIONS as f32 + 8.0 * (HUB_ACTIONS as f32 - 1.0);
    let max_col_w = (props.win_w * 0.34).clamp(280.0, 520.0);
    let art_h = (avail_h - 2.0 * col_pad - back_h - gaps - rows_h).max(120.0);
    let art_h = art_h.min(max_col_w * 1.5);
    let art_w = art_h * 2.0 / 3.0;
    let col_w = art_w.max(280.0).min(max_col_w.max(280.0));

    // Portrait cover first. Without one, fall back to the resized landscape banner, cropped to fit.
    let exists = |p: &&String| std::path::Path::new(p.as_str()).exists();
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
        .rounded(px(12.))
        .border_1()
        .border_color(hex(&c.line()))
        .bg(hex(&c.bg_elevated));
    match art_path {
        Some(path) => {
            art = art.child(img(path).size_full().object_fit(ObjectFit::Cover));
        }
        None => {
            art = art.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(gpui_kit::rems(24. / 16.))
                    .text_color(hex(&c.text_muted))
                    .child("No cover art yet"),
            );
        }
    }
    art = art.child(
        div()
            .absolute()
            .top(px(12.))
            .right(px(12.))
            .px_3()
            .py_1()
            .rounded(px(10.))
            .flex()
            .items_center()
            .gap_2()
            .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "99")))
            .text_size(gpui_kit::rems(1.))
            .text_color(hex(&c.text_primary))
            .child(crate::ui::components::icons::emulator_logo(&game.platform, 18.))
            .child(SharedString::from(game.platform.to_uppercase())),
    );

    // Mouse Back button above the art (the controller uses B / Escape).
    let back = pill_button("hub-back", "←  Back", false, c, cx).on_click(cx.listener(
        |this, _, _, cx| {
            if this.nav.current() == Some(&crate::ui::View::GameHub) {
                this.nav.pop();
            }
            this.current_game = None;
            cx.notify();
        },
    ));

    // Action buttons stacked directly under the art, same width as the art.
    let fav_label = if game.is_favorite { "Remove from Favorites" } else { "Add to Favorites" };
    let fav_icon = if game.is_favorite { Icon::Star } else { Icon::StarOutline };
    let rows: [(Icon, &str); HUB_ACTIONS] = [
        (Icon::Play, "Play"),
        (fav_icon, fav_label),
        (Icon::Cloud, "Saves & Cloud"),
        (Icon::Gear, "Game Options"),
    ];
    let mut buttons = div().w(px(col_w)).flex().flex_col().gap_2();
    for (i, (glyph, label)) in rows.into_iter().enumerate() {
        let focused = i == props.focused;
        let pop = if focused {
            crate::ui::components::motion::focus_pop("game-detail", i, 150)
        } else {
            1.0
        };
        let fg = if focused { c.on_fill(&c.accent_primary) } else { c.text_primary.clone() };
        let border = if focused { c.focus_ring.clone() } else { crate::ui::components::buttons::alpha(&c.bg_base, "00") };
        let fill = if focused { c.accent_primary.clone() } else { zone_top(c) };
        let row_label = if i == 3 {
            format!("{label}  ▸")
        } else {
            label.to_string()
        };
        buttons = buttons.child(
            div()
                .id(("hub-action", i))
                .relative()
                .left(px(if focused { (1.0 - pop) * 10.0 } else { 0.0 }))
                .h(px(64.))
                .w_full()
                .px_5()
                .gap_4()
                .flex()
                .items_center()
                .rounded(px(12.))
                .cursor_pointer()
                .border_3()
                .border_color(hex(&border))
                .bg(hex(&fill))
                .text_color(hex(&fg))
                .when(focused, |d| d.shadow_lg())
                .when(!focused, |d| {
                    let hover = crate::ui::mix(&zone_top(c), &c.text_primary, 0.1);
                    d.hover(move |st| st.bg(hex(&hover)))
                })
                .text_size(gpui_kit::rems(22. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .child(icon(glyph, 26., &if focused { c.on_fill(&c.accent_primary) } else { c.text_primary.clone() }))
                .child(SharedString::from(row_label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hub_focus = i;
                    this.hub_activate(i, cx);
                })),
        );
    }

    let left = div()
        .flex_none()
        .flex()
        .flex_col()
        .gap_4()
        .p(px(col_pad))
        .child(div().h(px(back_h)).flex().items_center().child(back))
        .child(div().w(px(col_w)).flex().justify_center().child(art))
        .child(buttons);

    // Right column: everything about the game.
    let stat = |label: &str, value: String| {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(gpui_kit::rems(14. / 16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(&c.text_muted))
                    .child(SharedString::from(label.to_string())),
            )
            .child(
                div()
                    .text_size(gpui_kit::rems(22. / 16.))
                    .text_color(hex(&c.text_primary))
                    .child(SharedString::from(value)),
            )
    };

    // Size of the game files on disk (cached per path so animations don't re-stat every frame).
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
    // Only show `id` when it looks like a readable disc serial (skip 64-char SHA-256 hashes).
    if !game.id.is_empty() && game.id.len() <= 16 {
        facts.push(game.id.clone());
    }

    let info = div()
        .id("hub-info")
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .px(px(28.))
        .pt(px(22.))
        .pb(px(28.))
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .px_6()
                .py_5()
                .rounded(px(16.))
                .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_surface, "e0")))
                .border_1()
                .border_color(hex(&crate::ui::components::buttons::alpha(&c.line(), "99")))
                .flex()
                .flex_col()
                .gap_3()
                .child(
                    div()
                        .text_size(gpui_kit::rems(42. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.clone())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .text_size(gpui_kit::rems(17. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.accent_secondary))
                        .child(crate::ui::components::icons::emulator_logo(&game.platform, 22.))
                        .child(SharedString::from(format!("{} · INSTALLED", game.platform.to_uppercase())))
                        .when(game.is_favorite, |d| d.child(
                            div()
                                .text_color(hex(&c.text_muted))
                                .child("· FAVORITE"),
                        )),
                )
                .child(
                    div()
                        .pt_1()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_10()
                        .child(stat("LAST PLAYED", last_played_text(game.last_played_at)))
                        .child(stat("PLAY TIME", playtime_text(game.playtime_seconds)))
                        .child(stat("GAME SIZE", game_size))
                        .when_some(props.achievements.clone(), |d, label| {
                            d.child(stat("ACHIEVEMENTS", label))
                        }),
                ),
        )
        .when(!facts.is_empty(), |d| {
            d.child(
                div()
                    .px_5()
                    .py_2()
                    .rounded(px(10.))
                    .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_surface, "b0")))
                    .border_1()
                    .border_color(hex(&crate::ui::components::buttons::alpha(&c.line(), "66")))
                    .text_size(gpui_kit::rems(18. / 16.))
                    .text_color(hex(&c.text_muted))
                    .child(SharedString::from(facts.join("  ·  "))),
            )
        })
        .child(
            div()
                .px_6()
                .py_5()
                .rounded(px(16.))
                .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_surface, "cc")))
                .border_1()
                .border_color(hex(&crate::ui::components::buttons::alpha(&c.line(), "77")))
                .text_size(gpui_kit::rems(20. / 16.))
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(
                    game.summary.clone().unwrap_or_else(|| "No description for this game yet.".into()),
                )),
        );

    let banner_source = game
        .backdrop_path
        .as_ref()
        .filter(|p| std::path::Path::new(p).exists())
        .or_else(|| {
            game.cover_path
                .as_ref()
                .filter(|p| std::path::Path::new(p).exists())
        })
        .cloned();

    div()
        .size_full()
        .relative()
        .overflow_hidden()
        .bg(hex(&c.bg_base))
        // Full-bleed backdrop: art washed with the base colour and faded on every edge the
        // text sits against (top bar, left column, bottom).
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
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
                .child(div().absolute().top_0().left_0().size_full().bg(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "b8"))))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(px(170.))
                        .bg(gpui_kit::linear_gradient(
                            180.,
                            gpui_kit::linear_color_stop(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "e6")), 0.0),
                            gpui_kit::linear_color_stop(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "00")), 1.0),
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .h(px(320.))
                        .bg(gpui_kit::linear_gradient(
                            180.,
                            gpui_kit::linear_color_stop(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "00")), 0.0),
                            gpui_kit::linear_color_stop(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "fa")), 1.0),
                        )),
                ),
        )
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .child(left)
                .child(info),
        )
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
