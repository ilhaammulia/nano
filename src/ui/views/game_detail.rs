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
        .h(gpui_kit::relative(0.56))
        .flex_none()
        .overflow_hidden()
        .border_b_1()
        .border_color(hex(&c.line()))
        .bg(hex(&c.bg_elevated));
    if let Some(path) = art {
        banner = banner.child(img(path).size_full().object_fit(ObjectFit::Cover));
    }
    let banner = banner
        .child(div().absolute().top_0().left_0().w(gpui_kit::relative(0.5)).h_full().bg(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "55"))))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w(gpui_kit::relative(0.5))
                .h_full()
                .px_8()
                .flex()
                .items_center()
                .child(
                    div()
                        .text_size(gpui_kit::rems(48. / 16.))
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
                .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "80")))
                .text_size(gpui_kit::rems(18. / 16.))
                .text_color(hex(&c.text_primary))
                .child(SharedString::from(format!("{} · INSTALLED", game.platform.to_uppercase()))),
        );

    // Action list that overlaps the banner by one row.
    let fav_label = if game.is_favorite { "Remove from Favorites" } else { "Add to Favorites" };
    use crate::ui::components::icons::{icon, Icon};
    let fav_icon = if game.is_favorite { Icon::Star } else { Icon::StarOutline };
    let rows: [(Icon, &str); HUB_ACTIONS] = [(Icon::Play, "Play"), (fav_icon, fav_label), (Icon::Cloud, "Saves & Cloud")];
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
                .w(px(if focused { 412. } else { 400. }))
                .when(focused, |d| d.shadow_lg())
                .px_5()
                .gap_4()
                .flex()
                .items_center()
                .cursor_pointer()
                .border_3()
                .border_color(if focused { hex(&c.focus_ring) } else { hex(&crate::ui::components::buttons::alpha(&c.bg_base, "00")) })
                .bg(if focused { hex(&c.accent_primary) } else { hex(&zone_top(c)) })
                .text_color(if focused { on_accent } else { hex(&c.text_primary) })
                .when(!focused, |d| {
                    let hover = crate::ui::mix(&zone_top(c), &c.text_primary, 0.1);
                    d.hover(move |st| st.bg(hex(&hover)))
                })
                .text_size(gpui_kit::rems(22. / 16.))
                .child(icon(glyph, 26., &if focused { c.on_fill(&c.accent_primary) } else { c.text_primary.clone() }))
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
    let round_button = |id: &'static str, glyph: Icon, lit: bool| {
        div()
            .id(id)
            .size(px(48.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .rounded(px(24.))
            .hover(|st| st.bg(hex(&c.bg_elevated)))
            .child(icon(glyph, 32., if lit { &c.accent_primary } else { &c.text_primary }))
    };

    // Clock drawn from shapes: ring plus two hands.
    let ink = hex(&c.text_secondary);
    let clock_icon = div()
        .relative()
        .size(px(44.))
        .flex_none()
        .rounded(px(22.))
        .border_3()
        .border_color(ink)
        .child(div().absolute().left(px(19.)).top(px(8.)).w(px(3.)).h(px(14.)).bg(ink))
        .child(div().absolute().left(px(19.)).top(px(19.)).w(px(12.)).h(px(3.)).bg(ink));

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
        .id("hub-info")
        .flex_1()
        .min_w_0()
        .h_full()
        .px_8()
        .pt_5()
        .pb_6()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_6()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_10()
                        .child(stat("LAST PLAYED", last_played_text(game.last_played_at)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_4()
                                .child(clock_icon)
                                .child(stat("PLAY TIME", playtime_text(game.playtime_seconds))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(round_button("hub-saves", Icon::Gear, false).on_click(cx.listener(|this, _, _, cx| {
                            this.open_saves();
                            cx.notify();
                        })))
                        .child(
                            round_button("hub-fav", fav_icon, game.is_favorite)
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
                .bg(hex(&c.bg_base))
                .child(list)
                .child(info),
        )
}
