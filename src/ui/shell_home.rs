//! Home screen hero and shelf rendering for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn render_home(
        &mut self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> AnyElement {
        let s = self.ui_scale;
        let n = self.games.len();
        let pad = 32.0 * s.min(1.5);
        let tabs = self.home_ribbon_tabs(cx, c);

        if n == 0 {
            return self.home_empty_state(pad, s, tabs, cx, c);
        }

        let focused = self.focused.min(n.saturating_sub(1));
        let hero_game = self.games[focused].clone();
        let backdrop = self.home_backdrop(&hero_game, c);
        let title_block = self.home_title_block(&hero_game, n, pad, s, cx, c);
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
                    .child(title_block)
                    .child(shelf),
            )
            .into_any_element()
    }

    fn home_ribbon_tabs(
        &self,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let counts = self.library_state.counts;
        let tab_counts = [counts[0], counts[5], counts[4]];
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
        hero_game: &Game,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let mut fade: Option<f32> = None;
        if let Some(started) = self.hero_fade_start {
            let elapsed = crate::ui::components::busy::anim_ms().saturating_sub(started);
            if elapsed >= 180 {
                self.hero_prev_game = None;
                self.hero_fade_start = None;
            } else {
                fade = Some(1.0 - elapsed as f32 / 180.0);
            }
        }
        let mut backdrop = div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .overflow_hidden()
            .child(components::console::backdrop(components::console::game_art(hero_game), 0.12, c));
        if let (Some(prev), Some(t)) = (self.hero_prev_game.clone(), fade) {
            backdrop = backdrop.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .opacity(t)
                    .child(
                        components::console::backdrop(components::console::game_art(&prev), 0.12, c)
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
        hero_game: &Game,
        n: usize,
        pad: f32,
        s: f32,
        cx: &mut Context<Self>,
        c: &crate::ui::theme::SemanticColorTokens,
    ) -> gpui_kit::Div {
        let mut title_block = div()
            .w_full()
            .px(px(pad))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap_2();

        if self.focused < n {
            let game = hero_game.clone();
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

            let fg = c.on_fill(&c.accent_primary);
            let play_hover = crate::ui::mix(&c.accent_primary, "#FFFFFF", 0.14);
            let play_fg = fg.clone();
            let play_game = game.clone();
            let play_btn = div()
                .id("home-play")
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
                .hover(move |st| st.bg(hex(&play_hover)))
                .child(components::icons::icon(components::icons::Icon::Play, 22., &play_fg))
                .child("PLAY")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.global::<AudioPlayer>().play_launch();
                    this.launch_game(play_game.clone());
                    cx.notify();
                }));

            title_block = title_block
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(components::console::meta_chip(game.platform.to_uppercase(), c))
                        .child(components::console::eyebrow(meta.join("  ·  "), c)),
                )
                .child(
                    div()
                        .max_w(px(980.))
                        .w_full()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(gpui_kit::rems(52. * s / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(game.title.clone())),
                )
                .child(div().flex().items_center().gap_3().pt_1().child(play_btn));
        } else {
            let library = self.focused == n;
            let (title, meta, cta) = if library {
                ("Library", "ALL YOUR GAMES IN ONE GRID", "OPEN LIBRARY")
            } else {
                ("Add Games", "ISO, CHD, CSO, ZIP, 7Z OR NANOPACK", "ADD GAMES")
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
        let card_h = (160.0 * s).clamp(144.0, 220.0);
        let card_w = (card_h * 16.0 / 9.0).floor();
        let shelf_h = card_h + 34.0;
        let gap = (18.0 * s).clamp(14.0, 26.0);

        let mut shelf = div()
            .id("home-shelf")
            .w_full()
            .h(px(shelf_h + 14.))
            .flex()
            .items_center()
            .gap(px(gap))
            .px(px(pad))
            .overflow_x_scroll()
            .track_scroll(&self.shelf_scroll);

        for i in 0..n {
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
        }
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

        shelf.child(div().w(px(34.)).h(px(1.)).flex_none())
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
