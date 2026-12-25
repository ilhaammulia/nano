//! Home screen hero and shelf rendering for NanoShell.

use super::*;
use gpui_kit::ObjectFit;

impl NanoShell {
    pub(crate) fn render_home(
        &mut self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> AnyElement {
        let s = self.ui_scale;
        let n = self.games.len();
        let pad = shelf_pad(s);
        let tabs = self.home_ribbon_tabs(cx, c);

        if n == 0 {
            return self.home_empty_state(pad, s, tabs, cx, c);
        }

        let focused = self.focused.min(n.saturating_sub(1));
        // Seed initial hero art synchronously so the first frame isn't blank.
        if self.hero_art_game_id.is_none() {
            self.commit_hero_art();
        }
        let backdrop = self.home_backdrop(c);
        let hero_game = &self.games[focused];
        let title_block = self.home_title_block(hero_game, focused, n, s, cx, c);
        let show_news = self.settings_state.show_news && !self.news_items.is_empty();
        let hero_row = div()
            .w_full()
            .px(px(pad))
            .pb(px(if show_news { 8. } else { 14. }))
            .flex()
            .items_end()
            .gap(px(28.))
            .child(div().flex_1().min_w_0().child(title_block));
        let shelf = self.home_shelf(n, pad, s, cx, c);

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(backdrop)
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(div().w_full().flex().justify_end().px(px(pad)).pt(px(4.)).child(tabs))
                    .child(div().flex_1().min_h_0())
                    .child(hero_row)
                    .child(shelf)
                    .when(show_news, |d| d.child(self.home_news_panel(pad, cx, c))),
            )
            .into_any_element()
    }

    fn home_ribbon_tabs(
        &self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let counts = self.library_state.counts;
        // `counts` order: All, PS2, PS1, PSP, GameCube, 3DS, Favorites, Recently played.
        let tab_counts = [counts[0], counts[7], counts[6]];
        let mut tabs = div().flex().items_center().gap_1();
        for (i, label) in RIBBONS.iter().enumerate() {
            let active = i == self.ribbon;
            let hover_fg = c.text_primary.clone();
            let hover_bg = crate::ui::components::buttons::alpha(&c.text_primary, "14");
            tabs = tabs.child(
                div()
                    .id(("ribbon", i))
                    .h(px(36.))
                    .px_4()
                    .rounded(px(18.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(hex(&crate::ui::components::buttons::alpha(&c.text_primary, "1f")))
                            .text_color(hex(&c.text_primary))
                    })
                    .when(!active, |d| d.text_color(hex(&c.text_secondary)))
                    .when(!active, move |d| d.hover(move |st| st.bg(hex(&hover_bg)).text_color(hex(&hover_fg))))
                    .text_size(gpui_kit::rems(14. / 16.))
                    .font_weight(FontWeight::BOLD)
                    .child(SharedString::from(label.to_uppercase()))
                    .child(
                        div()
                            .text_color(hex(&c.text_muted))
                            .child(SharedString::from(tab_counts[i].to_string())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_ribbon(i);
                        cx.notify();
                    })),
            );
        }
        tabs
    }

    fn home_empty_state(
        &self,
        pad: f32,
        s: f32,
        tabs: gpui_kit::Div,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> AnyElement {
        let message = if self.ribbon == 2 {
            "No favorites yet"
        } else if self.ribbon == 1 {
            "Nothing played yet"
        } else {
            "Your library is empty"
        };
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(components::console::backdrop(None, 0.0, c))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(div().w_full().flex().justify_end().px(px(pad)).pt(px(4.)).child(tabs))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(self.spx(4.))
                            .child(
                                div()
                                    .text_size(gpui_kit::rems(48. * s / 16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child(message),
                            )
                            .child(
                                div()
                                    .text_size(gpui_kit::rems(20. * s / 16.))
                                    .text_color(hex(&c.text_secondary))
                                    .child("Add game files (one or many), or drag them onto this window."),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(self.spx(3.))
                                    .child(primary_button("empty-add", "Add Games", c, cx).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.pick_games(false);
                                            cx.notify();
                                        }),
                                    ))
                                    .child(pill_button("empty-folder", "Add Folder", false, c, cx).h(self.spx(52.)).on_click(
                                        cx.listener(|this, _, _, cx| {
                                            this.pick_games(true);
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn home_backdrop(
        &mut self,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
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
        let mut backdrop = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .child(components::console::backdrop(self.hero_art.clone(), 0.12, c));
        if let (Some(prev), Some(t)) = (self.hero_prev_art.clone(), fade) {
            backdrop = backdrop.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .opacity(t)
                    .child(
                        components::console::backdrop(Some(prev), 0.12, c)
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    ),
            );
        }
        backdrop
    }

    fn home_title_block(
        &self,
        game: &Game,
        focused: usize,
        n: usize,
        s: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let mut title_block = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2();

        if self.focused < n {
            let mut meta: Vec<String> = Vec::new();
            let lp = format_home_last_played(game.last_played_at);
            if game.playtime_seconds >= 60 {
                meta.push(format_home_playtime(game.playtime_seconds));
            }
            if !lp.is_empty() {
                meta.push(lp);
            }
            if meta.is_empty() {
                meta.push("NEW TO LIBRARY".into());
            }

            let mut meta_row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(components::console::meta_chip(game.platform.to_uppercase(), c));
            if let Some(rating) = game.rating.filter(|r| *r > 0.0) {
                meta_row = meta_row.child(components::console::meta_chip(
                    format!("★ {rating:.1}"),
                    c,
                ));
            }
            if let Some(year) = game.release_year {
                meta_row = meta_row.child(components::console::meta_chip(year.to_string(), c));
            }
            if let Some(ra_label) = self
                .ra_progress
                .get(&game.id)
                .and_then(|v| v.as_deref())
                .filter(|t| !t.trim().is_empty())
            {
                meta_row = meta_row.child(components::console::meta_chip(ra_label.to_uppercase(), c));
            }
            meta_row = meta_row.child(div().pl_1().child(components::console::eyebrow(meta.join("  ·  "), c)));

            let fg = c.on_fill(&c.accent_primary);
            let play_hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.14);
            let play_fg = fg.clone();
            let play_btn = div()
                .id("home-play")
                .h(px(54.))
                .px(px(26.))
                .rounded(px(27.))
                .flex()
                .items_center()
                .gap_3()
                .cursor_pointer()
                .bg(hex(&c.accent_primary))
                .text_color(hex(&fg))
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::BOLD)
                .hover(move |st| st.bg(hex(&play_hover)))
                .child(components::icons::icon(components::icons::Icon::Play, 20., &play_fg))
                .child("PLAY")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(g) = this.games.get(focused).cloned() {
                        cx.global::<AudioPlayer>().play_launch();
                        this.launch_game(g);
                        cx.notify();
                    }
                }));

            let sec_bg = crate::ui::components::buttons::alpha(&c.text_primary, "1a");
            let sec_hover = crate::ui::components::buttons::alpha(&c.text_primary, "2b");
            let sec_border = crate::ui::components::buttons::alpha(&c.text_primary, "22");
            let details_btn = div()
                .id("home-details")
                .h(px(54.))
                .px(px(22.))
                .rounded(px(27.))
                .border_1()
                .border_color(hex(&sec_border))
                .bg(hex(&sec_bg))
                .hover(move |st| st.bg(hex(&sec_hover)))
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .text_color(hex(&c.text_primary))
                .text_size(gpui_kit::rems(15. / 16.))
                .font_weight(FontWeight::BOLD)
                .child("DETAILS")
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(g) = this.games.get(focused).cloned() {
                        cx.global::<AudioPlayer>().play_select();
                        this.launch_game_hub(g, cx);
                        cx.notify();
                    }
                }));

            let fav = game.is_favorite;
            let fav_icon = if fav {
                components::icons::Icon::Star
            } else {
                components::icons::Icon::StarOutline
            };
            let fav_color = if fav { &c.accent_primary } else { &c.text_primary };
            let fav_bg = crate::ui::components::buttons::alpha(&c.text_primary, "1a");
            let fav_hover = crate::ui::components::buttons::alpha(&c.text_primary, "2b");
            let fav_border = crate::ui::components::buttons::alpha(&c.text_primary, "22");
            let fav_btn = div()
                .id("home-fav")
                .h(px(54.))
                .px(px(18.))
                .rounded(px(27.))
                .border_1()
                .border_color(hex(&fav_border))
                .bg(hex(&fav_bg))
                .hover(move |st| st.bg(hex(&fav_hover)))
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .text_color(hex(&c.text_primary))
                .text_size(gpui_kit::rems(14. / 16.))
                .font_weight(FontWeight::BOLD)
                .child(components::icons::icon(fav_icon, 18., fav_color))
                .child(if fav { "FAVORITED" } else { "FAVORITE" })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_favorite();
                    cx.notify();
                }));

            let summary = game
                .summary
                .as_deref()
                .map(|t| truncate_summary(t, 165))
                .unwrap_or_default();

            title_block = title_block
                .child(meta_row)
                .child(
                    div()
                        .max_w(px(900.))
                        .w_full()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(gpui_kit::rems(52. * s / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.clone())),
                )
                .when(!summary.is_empty(), |d| {
                    d.child(
                        div()
                            .max_w(px(720.))
                            .text_size(gpui_kit::rems(15. * s.min(1.15) / 16.))
                            .line_height(gpui_kit::rems(21. * s.min(1.15) / 16.))
                            .text_color(hex(&c.text_secondary))
                            .child(SharedString::from(summary)),
                    )
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .pt_1()
                        .child(play_btn)
                        .child(details_btn)
                        .child(fav_btn),
                );
        } else {
            let library = self.focused == n;
            let (title, meta, cta) = if library {
                ("Library", "ALL YOUR GAMES IN ONE GRID", "OPEN LIBRARY")
            } else {
                ("Add Games", "ISO, CHD, RVZ, 3DS, ZIP, 7Z OR NANOPACK", "ADD GAMES")
            };
            let fg = c.on_fill(&c.accent_primary);
            let hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.14);
            let cta_btn = div()
                .id("home-util-action")
                .h(px(56.))
                .px(px(26.))
                .rounded(px(28.))
                .flex()
                .items_center()
                .gap_3()
                .cursor_pointer()
                .bg(hex(&c.accent_primary))
                .text_color(hex(&fg))
                .text_size(gpui_kit::rems(19. / 16.))
                .font_weight(FontWeight::BOLD)
                .hover(move |st| st.bg(hex(&hover)))
                .child(SharedString::from(cta))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if library {
                        this.open_library(cx);
                    } else {
                        this.pick_games(false);
                        cx.notify();
                    }
                }));
            title_block = title_block
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(components::console::meta_chip("NANO", c))
                        .child(components::console::eyebrow(meta, c)),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(52. * s / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(title)),
                )
                .child(div().flex().items_center().gap_3().pt_1().child(cta_btn));
        }

        title_block
    }

    fn home_shelf(
        &self,
        n: usize,
        pad: f32,
        s: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Stateful<gpui_kit::Div> {
        let (card_w, card_h, gap) = shelf_metrics(s);
        let shelf_h = card_h + 34.0;

        let mut shelf = div()
            .id("home-shelf")
            .w_full()
            .h(px(shelf_h + 6.))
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
                        "home-shelf",
                        i,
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
                        n,
                        ("shelf-util", 0usize),
                        components::icons::Icon::Grid,
                        "Library",
                        &format!("{n} GAMES"),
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
                        n + 1,
                        ("shelf-util", 1usize),
                        components::icons::Icon::Plus,
                        "Add Games",
                        "IMPORT ROMS",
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
        let (card_w, _, gap) = shelf_metrics(self.ui_scale);
        let pad = shelf_pad(self.ui_scale);
        let index = self.focused.min(self.games.len() + 1);
        let mut offset = self.shelf_scroll.offset();
        offset.x = px(shelf_offset(index, f32::from(offset.x), card_w, gap, pad, self.win_w));
        self.shelf_scroll.set_offset(offset);
    }

    /// Borderless news strip sitting directly over the hero's bottom scrim. Each story
    /// card matches the game shelf card width above (slightly shorter) with rounded art
    /// so both rows align column-for-column.
    fn home_news_panel(
        &self,
        pad: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let s = self.ui_scale;
        let card_h = (160.0 * s).clamp(144.0, 220.0);
        let card_w = (card_h * 16.0 / 9.0).floor();
        let news_h = (card_h * 0.78).round();
        let gap = (18.0 * s).clamp(14.0, 26.0);
        let radius = 14.0;
        let sc = s.clamp(0.9, 1.15);

        let link_icon_fg = crate::ui::components::buttons::alpha(&c.text_primary, "cc");
        let region_label =
            shell_news::NewsRegion::from_config(&self.settings_state.news_region).label();
        let shown = self.news_items.len().min(4);

        let header = div()
            .w_full()
            .px(px(pad))
            .flex()
            .items_center()
            .gap_2()
            .child(components::icons::icon(
                components::icons::Icon::News,
                (13.0 * sc).round(),
                &c.accent_secondary,
            ))
            .child(
                div()
                    .text_size(gpui_kit::rems(11.5 / 16.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(hex(&c.text_secondary))
                    .child("GAMING NEWS"),
            )
            .child(
                div()
                    .text_size(gpui_kit::rems(11. / 16.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(hex(&c.text_muted))
                    .child(SharedString::from(format!("·  {}", region_label.to_uppercase()))),
            );

        let mut list = div()
            .id("home-news-row")
            .w_full()
            .px(px(pad))
            .flex()
            .items_center()
            .gap(px(gap))
            .overflow_x_scroll();
        let fallback_a = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.28);
        let fallback_b = crate::ui::mix(&c.bg_surface, &c.accent_secondary, 0.14);
        let fallback_fg = crate::ui::components::buttons::alpha(&c.text_primary, "b8");

        for (i, item) in self.news_items.iter().take(shown).enumerate() {
            let link = item.link.clone();
            let thumb_path = item
                .image_path
                .as_ref()
                .filter(|p| crate::rom::thumbs::media_exists(&p.to_string_lossy()))
                .cloned();
            let mut card = div()
                .id(("home-news-item", i))
                .relative()
                .w(px(card_w))
                .h(px(news_h))
                .flex_none()
                .rounded(px(radius))
                .overflow_hidden()
                .cursor_pointer()
                .bg(gpui_kit::linear_gradient(
                    135.,
                    gpui_kit::linear_color_stop(hex(&fallback_a), 0.0),
                    gpui_kit::linear_color_stop(hex(&fallback_b), 1.0),
                ))
                .hover(|st| st.opacity(0.92));

            if let Some(path) = thumb_path {
                card = card.child(
                    img(path)
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded(px(radius))
                        .object_fit(ObjectFit::Cover),
                );
            } else {
                let initial = item
                    .source
                    .chars()
                    .find(|ch| ch.is_alphanumeric())
                    .map(|ch| ch.to_uppercase().collect::<String>())
                    .unwrap_or_else(|| "N".into());
                card = card.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded(px(radius))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(gpui_kit::rems(38. * sc / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&fallback_fg))
                        .child(SharedString::from(initial)),
                );
            }

            let mut meta_line = div()
                .flex()
                .items_center()
                .gap(px(5.))
                .text_size(gpui_kit::rems(10.5 / 16.))
                .line_height(gpui_kit::rems(13. / 16.))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.accent_secondary))
                        .child(SharedString::from(item.source.to_uppercase())),
                );
            if !item.date.is_empty() {
                meta_line = meta_line
                    .child(
                        div()
                            .text_color(hex(&c.text_muted))
                            .child(SharedString::from("·")),
                    )
                    .child(
                        div()
                            .text_color(hex(&c.text_secondary))
                            .child(SharedString::from(item.date.clone())),
                    );
            }

            let scrim = gpui_kit::linear_gradient(
                180.,
                gpui_kit::linear_color_stop(
                    hex(&crate::ui::components::buttons::alpha(&c.bg_base, "00")),
                    0.0,
                ),
                gpui_kit::linear_color_stop(
                    hex(&crate::ui::components::buttons::alpha(&c.bg_base, "e8")),
                    1.0,
                ),
            );
            card = card
                .child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .right(px(10.))
                        .size(px(24.))
                        .rounded(px(12.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_base, "99")))
                        .child(components::icons::icon(
                            components::icons::Icon::ExternalLink,
                            12.,
                            &link_icon_fg,
                        )),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .h(px(news_h * 0.72))
                        .rounded_b(px(radius))
                        .bg(scrim),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .w_full()
                        .px(px(12.))
                        .pb(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(meta_line)
                        .child(
                            div()
                                .w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(gpui_kit::rems(14. * sc.min(1.1) / 16.))
                                .line_height(gpui_kit::rems(18. * sc.min(1.1) / 16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&c.text_primary))
                                .child(SharedString::from(item.title.clone())),
                        ),
                )
                .on_click(cx.listener(move |_, _, _, _| {
                    shell_news::open_url(&link);
                }));
            list = list.child(card);
        }

        div()
            .w_full()
            .pt(px(2.))
            .pb(px(10.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(header)
            .child(list)
    }
}

fn truncate_summary(raw: &str, max_chars: usize) -> String {
    let flat = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        return flat;
    }
    let cut: String = flat.chars().take(max_chars).collect();
    if let Some(pos) = cut.rfind(' ') {
        format!("{}…", cut[..pos].trim_end())
    } else {
        format!("{cut}…")
    }
}

fn format_home_playtime(secs: u64) -> String {
    if secs >= 6000 {
        format!("{:.1} HOURS PLAYED", secs as f32 / 3600.0)
    } else if secs >= 60 {
        format!("{} MIN PLAYED", secs / 60)
    } else {
        String::new()
    }
}

fn format_home_last_played(ts: Option<i64>) -> String {
    let Some(ts) = ts else { return String::new() };
    let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) else { return String::new() };
    let days = (chrono::Local::now().date_naive() - dt.with_timezone(&chrono::Local).date_naive()).num_days();
    match days {
        i64::MIN..=0 => "PLAYED TODAY".into(),
        1 => "PLAYED YESTERDAY".into(),
        d @ 2..=13 => format!("PLAYED {d} DAYS AGO"),
        _ => format!("LAST PLAYED {}", dt.with_timezone(&chrono::Local).format("%b %-d, %Y").to_string().to_uppercase()),
    }
}

/// Side padding of the Home content for a UI scale.
fn shelf_pad(s: f32) -> f32 {
    32.0 * s.min(1.5)
}

/// Shelf card width, card height and the gap between cards for a UI scale.
fn shelf_metrics(s: f32) -> (f32, f32, f32) {
    let card_h = (160.0 * s).clamp(144.0, 220.0);
    ((card_h * 16.0 / 9.0).floor(), card_h, (18.0 * s).clamp(14.0, 26.0))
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
