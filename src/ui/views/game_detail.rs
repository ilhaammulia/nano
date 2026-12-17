//! Game Details, console style: a wide banner with the game art, a short action list that
//! overlaps the banner's bottom edge (Play first), and play statistics plus the summary to the
//! right. Only the theme colors differ from a stock console UI.

use crate::core::models::Game;
use crate::ui::components::buttons::{hex, zone_top};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, Context, FontWeight, ObjectFit, SharedString};

/// Number of rows in the action list: Play, Favorite, Saves.
pub const HUB_ACTIONS: usize = 3;

/// Props for the game detail view.
pub struct GameDetailProps {
    pub game: Game,
    /// Focused action row (0 = Play).
    pub focused: usize,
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

/// Render the game detail view as a fullscreen panel.
pub fn game_detail_view(
    props: &GameDetailProps,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let game = props.game.clone();
    let on_accent = hex(&c.on_fill(&c.accent_primary));

    // Banner: landscape art (or a flat panel), a soft dark wash, the title and the platform tag.
    let art = game
        .cover_path
        .as_ref()
        .filter(|p| std::path::Path::new(p).exists())
        .map(|p| crate::rom::thumbs::hero_image(p));
    let mut banner = div()
        .relative()
        .w_full()
        .flex_1()
        .overflow_hidden()
        .bg(hex(&c.bg_elevated));
    if let Some(path) = art {
        banner = banner.child(img(path).size_full().object_fit(ObjectFit::Cover));
    }
    let banner = banner
        .child(div().absolute().top_0().left_0().size_full().bg(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "66"))))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .px_8()
                .flex()
                .items_center()
                .child(
                    div()
                        .text_size(gpui_kit::rems(56. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.to_uppercase())),
                ),
        )
        .child(
            div()
                .absolute()
                .top(px(16.))
                .right(px(16.))
                .px_4()
                .py_2()
                .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "99")))
                .text_size(gpui_kit::rems(18. / 16.))
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(format!("{} · INSTALLED", game.platform.to_uppercase()))),
        );

    // Action list that overlaps the banner by one row.
    let fav_label = if game.is_favorite { "Remove from Favorites" } else { "Add to Favorites" };
    let rows: [(&str, &str); HUB_ACTIONS] = [("▶", "Play"), ("★", fav_label), ("☁", "Saves & Cloud")];
    let mut list = div()
        .relative()
        .top(px(-76.))
        .ml_8()
        .w(px(400.))
        .flex_none()
        .flex()
        .flex_col();
    for (i, (glyph, label)) in rows.into_iter().enumerate() {
        let focused = i == props.focused;
        list = list.child(
            div()
                .id(("hub-action", i))
                .h(px(76.))
                .px_5()
                .gap_4()
                .flex()
                .items_center()
                .cursor_pointer()
                .border_3()
                .border_color(if focused { hex(&c.focus_ring) } else { hex(&crate::ui::components::buttons::alpha(&c.bg_base, "00")) })
                .bg(if focused { hex(&c.accent_primary) } else { hex(&c.bg_elevated) })
                .text_color(if focused { on_accent } else { hex(&c.text_primary) })
                .text_size(gpui_kit::rems(24. / 16.))
                .child(div().w(px(32.)).flex().justify_center().child(glyph))
                .child(SharedString::from(label.to_string()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hub_focus = i;
                    this.hub_activate(i, cx);
                })),
        );
    }

    let stat = |label: &str, value: String| {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(gpui_kit::rems(20. / 16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(&c.text_primary))
                    .child(SharedString::from(label.to_string())),
            )
            .child(
                div()
                    .text_size(gpui_kit::rems(20. / 16.))
                    .text_color(hex(&c.text_secondary))
                    .child(SharedString::from(value)),
            )
    };
    let round_button = |id: &'static str, glyph: &'static str, lit: bool| {
        div()
            .id(id)
            .size(px(48.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(gpui_kit::rems(30. / 16.))
            .text_color(if lit { hex(&c.accent_primary) } else { hex(&c.text_primary) })
            .child(glyph)
    };

    let mut facts: Vec<String> = Vec::new();
    if let Some(year) = game.release_year {
        facts.push(year.to_string());
    }
    if let Some(rating) = game.rating {
        facts.push(format!("★ {rating:.1}"));
    }
    if !game.genres.is_empty() {
        facts.push(game.genres.join(", "));
    }

    let info = div()
        .flex_1()
        .min_w_0()
        .px_8()
        .pt_5()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .gap_10()
                        .child(stat("LAST PLAYED", last_played_text(game.last_played_at)))
                        .child(stat("PLAY TIME", playtime_text(game.playtime_seconds))),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(round_button("hub-saves", "⚙", false).on_click(cx.listener(|this, _, _, cx| {
                            this.open_saves();
                            cx.notify();
                        })))
                        .child(
                            round_button("hub-fav", if game.is_favorite { "★" } else { "☆" }, game.is_favorite)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.hub_toggle_favorite(cx);
                                })),
                        ),
                ),
        )
        .when(!facts.is_empty(), |d| {
            d.child(
                div()
                    .text_size(gpui_kit::rems(20. / 16.))
                    .text_color(hex(&c.text_muted))
                    .child(SharedString::from(facts.join("  ·  "))),
            )
        })
        .child(
            div()
                .text_size(gpui_kit::rems(22. / 16.))
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(
                    game.summary.clone().unwrap_or_else(|| "No description for this game yet.".into()),
                )),
        );

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(hex(&c.bg_base))
        .child(banner)
        .child(
            div()
                .flex_1()
                .w_full()
                .flex()
                .bg(hex(&zone_top(c)))
                .child(list)
                .child(info),
        )
}
