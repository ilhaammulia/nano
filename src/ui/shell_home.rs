//! Home screen: a header, one large card for the selected game, the shelf of games under it
//! and, when there is room, a row of news cards.

use super::*;
use crate::ui::components::buttons::{alpha, icon_button};
use crate::ui::components::icons::{icon, Icon};
use gpui_kit::ObjectFit;

/// Corner radius of the big card on Home.
const HERO_RADIUS: f32 = 16.0;

impl NanoShell {
    pub(crate) fn render_home(
        &mut self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> AnyElement {
        let s = self.ui_scale;
        let n = self.games.len();
        let pad = shelf_pad(s);
        let header = self.home_header(pad, n, cx, c);
        let page = div().size_full().overflow_hidden().flex().flex_col().child(header);

        if n == 0 {
            return page.child(self.home_empty_state(cx, c)).into_any_element();
        }

        let focused = self.focused.min(n.saturating_sub(1));
        // Seed initial hero art synchronously so the first frame isn't blank.
        if self.hero_art_game_id.is_none() {
            self.commit_hero_art();
        }
        let info_h = 88.0 * s.min(1.3) * self.text_scale.max(1.0);
        // News only when the big card keeps a comfortable height without it.
        let (_, card_h, _) = shelf_metrics(s, self.text_scale);
        let news_card_h = news_card_height(s, self.text_scale);
        let left_for_hero = self.win_h - 103.0 - 72.0 * self.text_scale - (card_h + SHELF_PAD) - (news_card_h + 62.0);
        let show_news = self.settings_state.show_news
            && !self.news_items.is_empty()
            && left_for_hero >= info_h + 84.0;

        let info = if self.focused < n {
            let game = self.games[focused].clone();
            self.home_game_info(&game, focused, info_h, cx, c)
        } else {
            self.home_utility_info(self.focused == n, info_h, cx, c)
        };
        let art = self.home_art(focused, n, cx, c);
        let hero = div()
            .relative()
            .flex_1()
            .min_h_0()
            .mx(px(pad))
            .rounded(px(HERO_RADIUS))
            .overflow_hidden()
            .bg(hex(&c.bg_surface))
            .flex()
            .flex_col()
            .child(art)
            .child(info)
            .child(corner_frame(HERO_RADIUS, &c.bg_base));
        let shelf = self.home_shelf(n, pad, s, cx, c);

        page.child(hero)
            .child(shelf)
            .when(show_news, |d| d.child(self.home_news_panel(pad, news_card_h, cx, c)))
            .into_any_element()
    }

    /// "Your games", how many, the three lists and the Add games button.
    fn home_header(
        &self,
        pad: f32,
        n: usize,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let counts = self.library_state.counts;
        // `counts` order: All, PS2, PS1, PSP, GameCube, 3DS, Android, Favorites, Recently played.
        let tab_counts = [counts[0], counts[8], counts[7]];
        let room = self.win_w / self.text_scale;
        let wide = room >= 1000.0;
        // Large text in a small window: drop the counts so the Add button keeps its place.
        let show_counts = room >= 760.0;
        let mut tabs = div().flex().flex_none().items_center().gap_1();
        for (i, label) in RIBBONS.iter().enumerate() {
            tabs = tabs.child(
                components::buttons::chip_tab(("ribbon", i), label, show_counts.then_some(tab_counts[i]), i == self.ribbon, c)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_ribbon(i);
                        cx.notify();
                    })),
            );
        }
        div()
            .w_full()
            .flex_none()
            .h(px(72. * self.text_scale))
            .px(px(pad))
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .text_size(gpui_kit::rems(26. / 16.))
                    .font_weight(FontWeight::BOLD)
                    .whitespace_nowrap()
                    .child("Your games"),
            )
            .when(wide, |d| {
                d.child(
                    div()
                        .pt_1()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .text_color(hex(&c.text_muted))
                        .child(SharedString::from(count_text(n))),
                )
            })
            .child(div().flex_1())
            .child(tabs)
            .child(add_games_button("home-add", wide, c).on_click(cx.listener(|this, _, _, cx| {
                this.pick_games(false);
                cx.notify();
            })))
    }

    fn home_empty_state(
        &self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let (glyph, message, hint) = match self.ribbon {
            2 => (Icon::StarOutline, "No favorites yet", "Mark a game as a favorite and it shows up here."),
            1 => (Icon::Clock, "Nothing played yet", "Games you start appear here."),
            _ => (Icon::Gamepad, "Your library is empty", "Add game files, or drag them onto this window."),
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                div()
                    .size(px(88.))
                    .mb_2()
                    .rounded(px(44.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hex(&c.bg_surface))
                    .child(icon(glyph, 38., &c.accent_secondary)),
            )
            .child(
                div()
                    .text_size(gpui_kit::rems(24. / 16.))
                    .font_weight(FontWeight::BOLD)
                    .child(message),
            )
            .child(
                div()
                    .text_size(gpui_kit::rems(15. / 16.))
                    .text_color(hex(&c.text_secondary))
                    .child(hint),
            )
            .child(
                div()
                    .mt_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(primary_button("empty-add", "Add games", c, cx).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.pick_games(false);
                            cx.notify();
                        },
                    )))
                    .child(pill_button("empty-folder", "Add folder", false, c, cx).h(px(44.)).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.pick_games(true);
                            cx.notify();
                        }),
                    )),
            )
    }

    /// Top part of the big card: the selected game's picture, cross-faded when it changes.
    fn home_art(
        &mut self,
        focused: usize,
        n: usize,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let area = div().id("home-art").relative().w_full().flex_1().min_h_0().overflow_hidden();
        if self.focused >= n {
            self.hero_prev_art = None;
            self.hero_fade_start = None;
            let glyph = if self.focused == n { Icon::Grid } else { Icon::Plus };
            return area.flex().items_center().justify_center().bg(hex(&c.bg_elevated)).child(
                div()
                    .size(px(96.))
                    .rounded(px(48.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hex(&alpha(&c.accent_primary, "26")))
                    .child(icon(glyph, 42., &c.accent_secondary)),
            );
        }
        let mut fade: Option<f32> = None;
        if crate::ui::components::busy::reduce_motion() {
            self.hero_prev_art = None;
            self.hero_fade_start = None;
        } else if let Some(started) = self.hero_fade_start {
            let elapsed = crate::ui::components::busy::anim_ms().saturating_sub(started);
            if elapsed >= HERO_FADE_MS {
                self.hero_prev_art = None;
                self.hero_fade_start = None;
            } else {
                fade = Some(1.0 - elapsed as f32 / HERO_FADE_MS as f32);
            }
        }
        let layer = |path: std::path::PathBuf| {
            img(path).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Cover)
        };
        let area = area.bg(hex(&c.soft())).cursor_pointer();
        let area = match self.hero_art.clone() {
            Some(path) => area.child(layer(path)),
            None => area.flex().items_center().justify_center().child(icon(Icon::Gamepad, 64., &c.text_muted)),
        };
        area.when_some(self.hero_prev_art.clone().zip(fade), |d, (prev, t)| {
            d.child(div().absolute().top_0().left_0().size_full().opacity(t).child(layer(prev)))
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(g) = this.games.get(focused).cloned() {
                cx.global::<AudioPlayer>().play_select();
                this.launch_game_hub(g, cx);
                cx.notify();
            }
        }))
    }

    /// Bottom bar of the big card: cover, name, a few facts, and what you can do.
    fn home_game_info(
        &self,
        game: &Game,
        focused: usize,
        height: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        use components::console::fact;
        let roomy = self.win_w >= 1000.0;
        let mut facts = div().flex().items_center().gap_4().overflow_hidden();
        let played = format_home_playtime(game.playtime_seconds);
        let last = format_home_last_played(game.last_played_at);
        if played.is_empty() && last.is_empty() {
            facts = facts.child(fact(Icon::Clock, "Not played yet", c));
        }
        if !played.is_empty() {
            facts = facts.child(fact(Icon::Clock, played, c));
        }
        if !last.is_empty() {
            facts = facts.child(fact(Icon::Gamepad, last, c));
        }
        if roomy {
            if let Some(rating) = game.rating.filter(|r| *r > 0.0) {
                facts = facts.child(fact(Icon::StarOutline, format!("{rating:.1}"), c));
            }
            if let Some(year) = game.release_year {
                facts = facts.child(fact(Icon::Calendar, year.to_string(), c));
            }
            if let Some(ra) = self
                .ra_progress
                .get(&game.id)
                .and_then(|v| v.as_deref())
                .filter(|t| !t.trim().is_empty())
            {
                facts = facts.child(fact(Icon::Trophy, ra.to_string(), c));
            }
        }

        let cover_h = height - 28.0;
        let cover = game
            .cover_path
            .as_ref()
            .filter(|p| crate::rom::thumbs::media_exists(p))
            .map(|p| crate::rom::thumbs::card_image(p));
        let fav = game.is_favorite;
        let (fav_glyph, fav_tint) =
            if fav { (Icon::Star, &c.accent_secondary) } else { (Icon::StarOutline, &c.text_primary) };

        info_bar(height)
            .when_some(cover, |d, path| {
                d.child(
                    img(path)
                        .w(px((cover_h * 2.0 / 3.0).round()))
                        .h(px(cover_h))
                        .flex_none()
                        .rounded(px(8.))
                        .object_fit(ObjectFit::Cover),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(info_title(game.title.clone()))
                            .child(components::console::platform_chip(&game.platform, c)),
                    )
                    .child(facts),
            )
            .child(icon_button("home-fav", fav_glyph, fav_tint, c).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.toggle_favorite();
                    cx.notify();
                },
            )))
            .child(icon_button("home-details", Icon::Info, &c.text_primary, c).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(g) = this.games.get(focused).cloned() {
                        cx.global::<AudioPlayer>().play_select();
                        this.launch_game_hub(g, cx);
                        cx.notify();
                    }
                },
            )))
            .child(hero_button("home-play", Some(Icon::Play), "Play", roomy, c).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(g) = this.games.get(focused).cloned() {
                        cx.global::<AudioPlayer>().play_launch();
                        this.launch_game(g);
                        cx.notify();
                    }
                },
            )))
    }

    /// Bottom bar of the big card while the Library or Add games tile is selected.
    fn home_utility_info(
        &self,
        library: bool,
        height: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let (title, text, cta) = if library {
            ("Library", "All your games in one grid", "Open")
        } else {
            ("Add games", "ISO, CHD, RVZ, 3DS, APK, ZIP, 7Z or nanopack files", "Choose files")
        };
        info_bar(height)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(info_title(title))
                    .child(
                        div()
                            .text_size(gpui_kit::rems(14. / 16.))
                            .text_color(hex(&c.text_secondary))
                            .child(text),
                    ),
            )
            .child(hero_button("home-util-action", None, cta, self.win_w >= 1000.0, c).on_click(cx.listener(
                move |this, _, _, cx| {
                    if library {
                        this.open_library(cx);
                    } else {
                        this.pick_games(false);
                        cx.notify();
                    }
                },
            )))
    }

    fn home_shelf(
        &self,
        n: usize,
        pad: f32,
        s: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let (card_w, card_h, gap) = shelf_metrics(s, self.text_scale);

        let mut shelf = div()
            .id("home-shelf")
            .w_full()
            .h(px(card_h + SHELF_PAD))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(gap))
            .px(px(pad))
            .overflow_x_scroll()
            .track_scroll(&self.shelf_scroll);

        // Only cards near the viewport (and near the focused card) are built and their
        // pictures decoded. Each run of skipped cards becomes one spacer of the same
        // total width, so the shelf length stays right and the cost of a frame does not
        // grow with the library.
        let count = n + 2;
        let step = (card_w + gap).max(1.0);
        let visible = ((self.win_w / step).ceil() as usize + 1).max(2);
        let scroll_x = -f32::from(self.shelf_scroll.offset().x);
        let scroll_first = (scroll_x / step).floor().max(0.0) as usize;
        let focus = self.focused.min(count.saturating_sub(1));
        let scroll_lo = scroll_first.saturating_sub(2);
        let scroll_hi = (scroll_first + visible + 2).min(count);
        let focus_lo = focus.saturating_sub(2);
        let focus_hi = (focus + 3).min(count);

        let spacer = |cards: usize| {
            div().w(px(cards as f32 * step - gap)).h(px(card_h)).flex_none()
        };
        let mut next = 0usize;
        for i in shelf_window(scroll_lo..scroll_hi, focus_lo..focus_hi) {
            if i > next {
                shelf = shelf.child(spacer(i - next));
            }
            next = i + 1;
            if i < n {
                shelf = shelf.child(
                    components::console::shelf_card(
                        ("shelf-card", i),
                        &self.games[i],
                        card_w,
                        card_h,
                        self.focused == i,
                        c,
                    )
                    .on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                            this.open_card_menu(i, ev.position, cx);
                        }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if components::swipe::click_is_guarded(this.drag_ended) {
                            return;
                        }
                        if let Some(game) = this.games.get(i).cloned() {
                            cx.global::<AudioPlayer>().play_select();
                            this.focused = i;
                            this.home_focus.set_focused(i);
                            this.launch_game_hub(game, cx);
                        }
                        cx.notify();
                    })),
                );
            } else if i == n {
                shelf = shelf.child(
                    components::console::utility_card(
                        ("shelf-util", 0usize),
                        components::icons::Icon::Grid,
                        "Library",
                        "See them all",
                        self.focused == n,
                        card_w,
                        card_h,
                        c,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if components::swipe::click_is_guarded(this.drag_ended) {
                            return;
                        }
                        cx.global::<AudioPlayer>().play_tab();
                        this.focused = this.games.len();
                        this.home_focus.set_focused(this.focused);
                        this.open_library(cx);
                        cx.notify();
                    })),
                );
            } else {
                shelf = shelf.child(
                    components::console::utility_card(
                        ("shelf-util", 1usize),
                        components::icons::Icon::Plus,
                        "Add games",
                        "From your files",
                        self.focused == n + 1,
                        card_w,
                        card_h,
                        c,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if components::swipe::click_is_guarded(this.drag_ended) {
                            return;
                        }
                        this.focused = this.games.len() + 1;
                        this.home_focus.set_focused(this.focused);
                        this.pick_games(false);
                        cx.notify();
                    })),
                );
            }
        }

        if next < count {
            shelf = shelf.child(spacer(count - next));
        }
        shelf.child(div().w(px(34.)).h(px(1.)).flex_none())
    }

    /// Move the shelf just enough to show the focused card in full. Runs before the shelf
    /// is built, so the right cards are drawn in the same frame.
    pub(crate) fn scroll_shelf_to_focus(&self) {
        let (card_w, _, gap) = shelf_metrics(self.ui_scale, self.text_scale);
        let pad = shelf_pad(self.ui_scale);
        let index = self.focused.min(self.games.len() + 1);
        let mut offset = self.shelf_scroll.offset();
        offset.x = px(shelf_offset(index, f32::from(offset.x), card_w, gap, pad, self.win_w));
        self.shelf_scroll.set_offset(offset);
    }

    /// News headlines as small cards under the games: picture left, headline and source right.
    fn home_news_panel(
        &self,
        pad: f32,
        card_h: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let region = shell_news::NewsRegion::from_config(&self.settings_state.news_region).label();
        let shown = if self.win_w < 900.0 { 2 } else if self.win_w < 1200.0 { 3 } else { 4 };
        let hover = c.bg_elevated.clone();
        let thumb = card_h - 16.0;

        let mut row = div().w_full().flex().gap_3();
        for (i, item) in self.news_items.iter().take(shown).enumerate() {
            let link = item.link.clone();
            let picture = item
                .image_path
                .as_ref()
                .filter(|p| crate::rom::thumbs::media_exists(&p.to_string_lossy()))
                .cloned();
            let frame = div()
                .size(px(thumb))
                .flex_none()
                .rounded(px(8.))
                .overflow_hidden()
                .relative()
                .bg(hex(&c.soft()));
            let frame = match picture {
                Some(path) => frame
                    .child(img(path).size_full().object_fit(ObjectFit::Cover))
                    .child(corner_frame(8., &c.bg_surface)),
                None => frame.flex().items_center().justify_center().child(icon(Icon::News, 22., &c.text_muted)),
            };
            let source = if item.date.is_empty() {
                item.source.clone()
            } else {
                format!("{} · {}", item.source, item.date)
            };
            row = row.child(
                div()
                    .id(("home-news-item", i))
                    .flex_1()
                    .min_w_0()
                    .h(px(card_h))
                    .p_2()
                    .rounded(px(12.))
                    .flex()
                    .items_center()
                    .gap_3()
                    .cursor_pointer()
                    .bg(hex(&c.bg_surface))
                    .hover({
                        let hover = hover.clone();
                        move |st| st.bg(hex(&hover))
                    })
                    .child(frame)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .w_full()
                                    .line_clamp(2)
                                    .text_ellipsis()
                                    .text_size(gpui_kit::rems(13. / 16.))
                                    .line_height(gpui_kit::rems(17. / 16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(SharedString::from(item.title.clone())),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .text_size(gpui_kit::rems(12. / 16.))
                                    .text_color(hex(&c.text_muted))
                                    .child(SharedString::from(source)),
                            ),
                    )
                    .on_click(cx.listener(move |_, _, _, _| shell_news::open_url(&link))),
            );
        }

        div()
            .w_full()
            .flex_none()
            .px(px(pad))
            .pb(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(gpui_kit::rems(15. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Gaming news"),
                    )
                    .child(
                        div()
                            .text_size(gpui_kit::rems(13. / 16.))
                            .text_color(hex(&c.text_muted))
                            .child(SharedString::from(region.to_string())),
                    ),
            )
            .child(row)
    }
}

/// "1 game", "12 games".
pub(crate) fn count_text(n: usize) -> String {
    if n == 1 { "1 game".into() } else { format!("{n} games") }
}

/// Soft "Add games" button used in the Home and Library headers.
pub(crate) fn add_games_button(
    id: &'static str,
    label: bool,
    c: &crate::ui::theme::SemanticColorTokens,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    header_button(id, Icon::Plus, label.then(|| "Add games".into()), c)
}

/// Soft header button: an icon and, when there is room, a label.
pub(crate) fn header_button(
    id: &'static str,
    glyph: Icon,
    label: Option<SharedString>,
    c: &crate::ui::theme::SemanticColorTokens,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let hover = c.soft_hover();
    div()
        .id(id)
        .h(px(38.))
        .px_3()
        .flex_none()
        .rounded(px(10.))
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(hex(&c.soft()))
        .hover(move |st| st.bg(hex(&hover)))
        .text_size(gpui_kit::rems(14. / 16.))
        .font_weight(FontWeight::MEDIUM)
        .child(icon(glyph, 16., &c.text_primary))
        .when_some(label, |d, text| {
            d.child(div().max_w(px(220.)).overflow_hidden().whitespace_nowrap().text_ellipsis().child(text))
        })
}

/// Bottom bar of the big card.
fn info_bar(height: f32) -> gpui_kit::Div {
    div().w_full().h(px(height)).flex_none().px_4().flex().items_center().gap_3()
}

fn info_title(text: impl Into<SharedString>) -> gpui_kit::Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_size(gpui_kit::rems(20. / 16.))
        .font_weight(FontWeight::BOLD)
        .child(text.into())
}

/// Wide accent button at the end of the big card.
fn hero_button(
    id: &'static str,
    glyph: Option<Icon>,
    label: &'static str,
    wide: bool,
    c: &crate::ui::theme::SemanticColorTokens,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let fg = c.on_fill(&c.accent_primary);
    let hover = crate::ui::mix(&c.accent_primary, &c.text_primary, 0.14);
    div()
        .id(id)
        .h(px(44.))
        .min_w(px(if wide { 168. } else { 112. }))
        .px_5()
        .flex_none()
        .rounded(px(10.))
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .cursor_pointer()
        .bg(hex(&c.accent_primary))
        .hover(move |st| st.bg(hex(&hover)))
        .text_color(hex(&fg))
        .text_size(gpui_kit::rems(1.0))
        .font_weight(FontWeight::SEMIBOLD)
        .when_some(glyph, |d, g| d.child(icon(g, 17., &fg)))
        .child(label)
}

/// Covers the square corners of a cropped picture: an outline in the colour around the
/// parent, with a rounded hole. Put it last inside a parent that clips its content.
pub(crate) fn corner_frame(radius: f32, around: &str) -> gpui_kit::Div {
    const T: f32 = 12.0;
    div()
        .absolute()
        .top(px(-T))
        .left(px(-T))
        .right(px(-T))
        .bottom(px(-T))
        .border(px(T))
        .border_color(hex(around))
        .rounded(px(radius + T))
}

fn format_home_playtime(secs: u64) -> String {
    match components::console::short_playtime(secs) {
        t if t.is_empty() => t,
        t => format!("{t} played"),
    }
}

fn format_home_last_played(ts: Option<i64>) -> String {
    let Some(ts) = ts else { return String::new() };
    let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) else { return String::new() };
    let days = (chrono::Local::now().date_naive() - dt.with_timezone(&chrono::Local).date_naive()).num_days();
    match days {
        i64::MIN..=0 => "Played today".into(),
        1 => "Played yesterday".into(),
        d @ 2..=13 => format!("Played {d} days ago"),
        _ => format!("Last played {}", dt.with_timezone(&chrono::Local).format("%b %-d, %Y")),
    }
}

/// Side padding of the Home content for a UI scale.
fn shelf_pad(s: f32) -> f32 {
    32.0 * s.min(1.5)
}

/// Space above and below the shelf cards together.
const SHELF_PAD: f32 = 32.0;

/// Shelf card width, card height and the gap between cards for a UI scale and text scale.
fn shelf_metrics(s: f32, text: f32) -> (f32, f32, f32) {
    let w = (212.0 * s).clamp(200.0, 340.0).floor();
    let art = ((w - 4.0) * 9.0 / 16.0).round();
    (w, art + (68.0 * text).round(), (16.0 * s).clamp(14.0, 24.0))
}

/// Height of one news card.
fn news_card_height(s: f32, text: f32) -> f32 {
    (72.0 * s.min(1.25)).max(72.0 * text)
}

/// Shelf offset (zero or negative) that brings card `index` fully into view while moving
/// as little as possible. The side padding stays visible so the focus ring is not cut off.
fn shelf_offset(index: usize, offset: f32, card_w: f32, gap: f32, pad: f32, view_w: f32) -> f32 {
    let left = pad + index as f32 * (card_w + gap);
    let right = left + card_w;
    if left + offset < pad {
        pad - left
    } else if right + offset > view_w - pad {
        (view_w - pad - right).min(0.0)
    } else {
        offset
    }
}

/// Card indexes to build, in order and without repeats: those near the viewport plus
/// those near the focused card.
fn shelf_window(
    scroll: std::ops::Range<usize>,
    focus: std::ops::Range<usize>,
) -> impl Iterator<Item = usize> {
    let (first, second) = if scroll.start <= focus.start { (scroll, focus) } else { (focus, scroll) };
    let rest = second.start.max(first.end)..second.end;
    first.chain(rest)
}

#[cfg(test)]
mod shelf_tests {
    use super::*;

    #[test]
    fn window_joins_both_ranges_in_order() {
        let w = |a, b| shelf_window(a, b).collect::<Vec<_>>();
        assert_eq!(w(0..4, 2..6), vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(w(10..12, 2..4), vec![2, 3, 10, 11]);
        assert_eq!(w(0..6, 1..3), vec![0, 1, 2, 3, 4, 5]);
    }

    #[test]
    fn shelf_moves_only_when_the_card_would_be_cut_off() {
        // Cards of 100 with gaps of 10, padding 20, window 500 wide.
        let at = |i, off| shelf_offset(i, off, 100.0, 10.0, 20.0, 500.0);
        assert_eq!(at(0, 0.0), 0.0);
        assert_eq!(at(2, 0.0), 0.0);
        assert_eq!(at(4, 0.0), -80.0);
        assert_eq!(at(4, -80.0), -80.0);
        assert_eq!(at(0, -80.0), 0.0);
    }
}
