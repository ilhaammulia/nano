//! Library grid view rendering for NanoShell.

use super::*;

impl NanoShell {
    /// Library view: a grid of covers with captions over a dimmed wash of the focused game's
    /// art, filter chips on top, like a console library.
    pub(crate) fn library_view(
        &mut self,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = self.ui_scale;
        let state = &self.library_state;
        let focused = state.focused;
        let n = state.len();
        let active = state.filter_index();
        let counts = state.counts;
        let sort_label = match state.sort {
            LibrarySort::TitleAZ => "Title A–Z",
            LibrarySort::LastPlayed => "Last played",
            LibrarySort::Rating => "Rating",
            LibrarySort::ReleaseYear => "Year",
        };
        let searching = !state.query.is_empty();

        // Tiles fill the width: as many as fit at about 200px each, shared out evenly.
        let pad = 32.0 * s.min(1.5);
        let gap = 24.0 * s.min(1.5);
        let content_w = (self.win_w - 2.0 * pad).max(320.0);
        let caption_h = 76.0 * s.min(1.4);
        // Title bar, header with filter tabs and action bar take roughly this much; the
        // filter tabs wrap onto a second line in a narrow window.
        let chrome_h = 63.0 + 170.0 * s + 70.0 * s + if self.win_w < 1100.0 { 50.0 } else { 0.0 };
        let viewport_h = (self.win_h - chrome_h).max(200.0);
        let mut cols = (((content_w + gap) / (200.0 * s + gap)).floor() as usize).max(2);
        let tile_size = |cols: usize| {
            let w = ((content_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            (w, (w * 1.5).floor())
        };
        // In a short window one row of tiles taller than the list would lose its top or its
        // caption: add columns (smaller tiles) until a whole row fits.
        while cols < 12 {
            let (w, h) = tile_size(cols);
            if h + caption_h + gap <= viewport_h || w <= 120.0 {
                break;
            }
            cols += 1;
        }
        self.library_cols = cols;
        let (tile_w, tile_h) = tile_size(cols);

        let pad_type = components::glyphs::current_type(cx.global::<Gamepad>().state());
        let shoulders = components::glyphs::hint_key_glyph("LB RB", pad_type);
        let mut parts = shoulders.split_whitespace();
        let (lb, rb) = (parts.next().unwrap_or("LB").to_string(), parts.last().unwrap_or("RB").to_string());
        let badge = |text: String| {
            div()
                .min_w(px(40.))
                .h(px(34.))
                .px_2()
                .rounded(px(10.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&crate::ui::components::buttons::alpha(&c.text_primary, "1a")))
                .text_color(hex(&c.text_primary))
                .text_size(gpui_kit::rems(15. / 16.))
                .font_weight(FontWeight::BOLD)
                .child(SharedString::from(text))
        };

        // Filter chips, left aligned under the page title.
        let labels = ["All Games", "PS2", "PS1", "PSP", "GC", "3DS", "Favorites", "Recently Played"];
        let mut tabs = div().flex().flex_wrap().items_center().gap_2();
        for (i, label) in labels.iter().enumerate() {
            tabs = tabs.child(
                components::buttons::chip_tab(("lib-tab", i), label, Some(counts[i]), i == active, true, c)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.global::<AudioPlayer>().play_tab();
                        this.library_state.set_filter_index(i);
                        this.refresh_library();
                        cx.notify();
                    })),
            );
        }

        let show_label = self.win_w >= 1000.0;

        // Add Games pill on the right of the title row alongside Search.
        let add_fg = c.on_fill(&c.accent_primary);
        let add_hover = crate::ui::mix(&c.accent_primary, &c.text_primary, 0.14);
        let add_button = div()
            .id("lib-add-games")
            .h(px(44.))
            .px_4()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(22.))
            .bg(hex(&c.accent_primary))
            .text_color(hex(&add_fg))
            .text_size(gpui_kit::rems(17. / 16.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .hover(move |st| st.bg(hex(&add_hover)))
            .child(components::icons::icon(components::icons::Icon::Plus, 18., &add_fg))
            .when(show_label, |d| d.child("Add Games"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.pick_games(false);
                cx.notify();
            }));

        // Search pill on the right of the title row.
        let search_hover = crate::ui::mix(&c.bg_elevated, &c.text_primary, 0.10);
        let search_border = c.accent_secondary.clone();
        let search_button = div()
            .id("lib-search")
            .h(px(44.))
            .px_4()
            .flex_none()
            .flex()
            .items_center()
            .gap_2()
            .rounded(px(22.))
            .border_1()
            .border_color(hex(&crate::ui::components::buttons::alpha(&c.line(), "cc")))
            .bg(hex(&crate::ui::components::buttons::alpha(&c.bg_elevated, "d9")))
            .text_color(hex(&c.text_primary))
            .text_size(gpui_kit::rems(17. / 16.))
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .hover(move |st| st.bg(hex(&search_hover)).border_color(hex(&search_border)))
            .child(components::icons::icon(components::icons::Icon::Search, 20., &c.text_primary))
            .when(searching, |d| d.border_color(hex(&c.accent_secondary)))
            .when(searching, |d| {
                d.child(
                    div()
                        .max_w(px(260.))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(SharedString::from(self.library_state.query.clone())),
                )
            })
            .when(!searching && show_label, |d| d.child("Search"))
            .on_click(cx.listener(|this, _, _, cx| this.open_search(cx)));

        let subtitle = if searching {
            format!("Results for “{}”", self.library_state.query)
        } else if n == 0 {
            "Nothing here yet".to_string()
        } else {
            format!(
                "{} {} · sorted by {}",
                n,
                if n == 1 { "game" } else { "games" },
                sort_label.to_lowercase()
            )
        };

        let header = div()
            .w_full()
            .flex_none()
            .px(px(32.))
            .pt_6()
            .pb_3()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_6()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(components::console::eyebrow("LIBRARY", c))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_4()
                                    .child(
                                        div()
                                            .text_size(gpui_kit::rems(38. / 16.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(&c.text_primary))
                                            .child("Library"),
                                    )
                                    .child(
                                        div()
                                            .text_size(gpui_kit::rems(1.0))
                                            .text_color(hex(&c.text_secondary))
                                            .child(SharedString::from(subtitle)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(add_button)
                            .child(search_button),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(tabs)
                    .child(div().flex_1())
                    .when(self.win_w >= 1000.0, |d| {
                        d.child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(badge(lb))
                                .child(badge(rb)),
                        )
                    }),
            );

        // Only when focus, column count or filter result changes: scroll that row into view.
        // Doing this every frame snapped the grid back to the focused tile on every repaint,
        // which stopped the mouse wheel and drag from scrolling down the list.
        let scroll_key = (focused, cols, n);
        let row_h = tile_h + caption_h + gap;
        if self.library_scrolled_to != Some(scroll_key) {
            self.library_scrolled_to = Some(scroll_key);
            // A row taller than the list would be pushed up and lose its top edge: align its top.
            let strategy = if row_h > viewport_h {
                gpui_kit::ScrollStrategy::Top
            } else {
                gpui_kit::ScrollStrategy::Nearest
            };
            self.library_scroll.scroll_to_item(focused / cols, strategy);
        }
        // Virtual list: one list row = one row of tiles, so only the rows on screen are built.
        let row_count = n.div_ceil(cols);
        let list = gpui_kit::uniform_list(
            "library-list",
            row_count,
            cx.processor(move |this: &mut NanoShell, range: std::ops::Range<usize>, _window, cx| {
                let focused = this.library_state.focused;
                let colors = &this.theme.colors;
                let indices = &this.library_state.filtered_indices;
                let all = &this.all_games;
                range
                    .map(|r| {
                        let mut row = div()
                            .w_full()
                            .h(px(row_h))
                            .px(px(pad))
                            .flex()
                            .gap(px(gap));
                        for i in (r * cols)..((r + 1) * cols).min(indices.len()) {
                            let game = &all[indices[i]];
                            row = row.child(
                                components::console::library_tile(
                                    "library",
                                    i,
                                    format!("lib-tile-{i}"),
                                    game,
                                    tile_w,
                                    tile_h,
                                    i == focused,
                                    colors,
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if components::swipe::click_is_guarded(this.drag_ended) {
                                        return;
                                    }
                                    // A click opens the game right away (no select-first step).
                                    if let Some(game) = this
                                        .library_state
                                        .game_at(&this.all_games, i)
                                        .cloned()
                                    {
                                        cx.global::<AudioPlayer>().play_select();
                                        this.library_state.focused = i;
                                        this.launch_game_hub(game, cx);
                                    }
                                    cx.notify();
                                })),
                            );
                        }
                        row
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .track_scroll(&self.library_scroll)
        .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, e: &gpui_kit::MouseDownEvent, _, _| {
            this.library_drag = Some(components::swipe::DragScroll::begin(
                &this.library_base(), false, f32::from(e.position.y),
            ));
        }))
        .on_mouse_move(cx.listener(|this, e: &gpui_kit::MouseMoveEvent, _, _| {
            if e.pressed_button == Some(gpui_kit::MouseButton::Left) {
                let base = this.library_base();
                if let Some(d) = this.library_drag.as_mut() {
                    d.update(&base, f32::from(e.position.y));
                }
            }
        }))
        .on_mouse_up(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, _| {
            if let Some(d) = this.library_drag.take() {
                if d.moved() {
                    this.drag_ended = Some(std::time::Instant::now());
                }
            }
        }));

        let body = if n == 0 {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_4()
                .text_size(gpui_kit::rems(24. * s / 16.))
                .text_color(hex(&c.text_secondary))
                .child(if searching { "No games match your search" } else { "Nothing here yet" })
                .when(searching, |d| {
                    d.child(primary_button("lib-clear-search", "Clear search", c, cx).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.library_state.query.clear();
                            this.library_state.focused = 0;
                            this.refresh_library();
                            cx.notify();
                        },
                    )))
                })
                .when(!searching, |d| {
                    d.child(primary_button("lib-empty-add", "Add Games", c, cx).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.pick_games(false);
                            cx.notify();
                        },
                    )))
                })
                .into_any_element()
        } else {
            list.into_any_element()
        };

        // Dimmed wash of the focused game's art behind the grid, debounced so rapid
        // navigation never swaps or flickers skipped games' backdrops.
        let focused_game = self.library_state.game_at(&self.all_games, focused);
        let focused_id = focused_game.map(|g| g.id.clone());
        if self.library_art_game_id.is_none() && focused_game.is_some() {
            self.library_art = focused_game.and_then(components::console::game_art);
            self.library_art_game_id = focused_id.clone();
            self.library_pending_game_id = None;
            self.library_pending_since = None;
        } else if focused_id != self.library_art_game_id {
            if focused_id != self.library_pending_game_id {
                self.library_pending_game_id = focused_id;
                self.library_pending_since = Some(crate::ui::components::busy::anim_ms());
            }
        } else {
            self.library_pending_game_id = None;
            self.library_pending_since = None;
        }
        let art = self.library_art.clone();
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(components::console::backdrop(art, 0.48, c))
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(header)
                    .child(body),
            )
            .into_any_element()
    }

}
