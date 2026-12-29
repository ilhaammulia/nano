//! Library grid view rendering for NanoShell.

use super::*;

impl NanoShell {
    /// Library view: title, filter tabs and a grid of covers with captions.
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
            LibrarySort::TitleAZ => "title",
            LibrarySort::LastPlayed => "Last played",
            LibrarySort::Rating => "Rating",
            LibrarySort::ReleaseYear => "Year",
        };
        let searching = !state.query.is_empty();

        // Tiles fill the width: as many as fit at about 200px each, shared out evenly.
        let pad = 32.0 * s.min(1.5);
        let gap = 24.0 * s.min(1.5);
        let content_w = (self.win_w - 2.0 * pad).max(320.0);
        let caption_h = 62.0 * self.text_scale.max(1.0) + 6.0;
        // Title bar, busy line, page header with filter tabs, and the action bar.
        let chrome_h = 52.0 + 3.0 + 48.0 + 118.0 * self.text_scale;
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

        // Filter chips, left aligned under the page title.
        let labels: Vec<&str> = std::iter::once("All games")
            .chain(crate::emulator::registry::EMULATORS.iter().map(|e| e.short))
            .chain(["Favorites", "Recently played"])
            .collect();
        // The row is wider than a small window: keep the chosen tab in view.
        let mut tabs = div()
            .id("lib-tabs")
            .w_full()
            .flex()
            .items_center()
            .gap_1()
            .overflow_x_scroll()
            .track_scroll(&components::motion::follow_scroll("lib-tabs", active));
        for (i, label) in labels.iter().enumerate() {
            tabs = tabs.child(
                components::buttons::chip_tab(("lib-tab", i), label, Some(counts[i]), i == active, c)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.global::<AudioPlayer>().play_tab();
                        this.library_state.set_filter_index(i);
                        this.refresh_library();
                        cx.notify();
                    })),
            );
        }

        let show_label = self.win_w >= 1000.0;

        let add_button = shell_home::add_games_button("lib-add-games", show_label, c).on_click(cx.listener(
            |this, _, _, cx| {
                this.pick_games(false);
                cx.notify();
            },
        ));
        let search_label: Option<SharedString> = if searching {
            Some(self.library_state.query.clone().into())
        } else {
            show_label.then(|| "Search".into())
        };
        let search_button =
            shell_home::header_button("lib-search", components::icons::Icon::Search, search_label, c)
                .on_click(cx.listener(|this, _, _, cx| this.open_search(cx)));

        let subtitle = if searching {
            format!("Results for “{}”", self.library_state.query)
        } else if n == 0 {
            "Nothing here yet".to_string()
        } else {
            format!("{} · sorted by {}", shell_home::count_text(n), sort_label.to_lowercase())
        };

        let header = div()
            .w_full()
            .flex_none()
            .px(px(pad))
            .pt_4()
            .pb_3()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .text_size(gpui_kit::rems(26. / 16.))
                            .font_weight(FontWeight::BOLD)
                            .child("Library"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pt_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(gpui_kit::rems(14. / 16.))
                            .text_color(hex(&c.text_muted))
                            .child(SharedString::from(subtitle)),
                    )
                    .child(div().flex().flex_none().items_center().gap_2().child(search_button).child(add_button)),
            )
            .child(tabs);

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
                .text_size(gpui_kit::rems(18. / 16.))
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
                    d.child(primary_button("lib-empty-add", "Add games", c, cx).on_click(cx.listener(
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

        div()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .into_any_element()
    }
}
