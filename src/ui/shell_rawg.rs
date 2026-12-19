//! RAWG metadata search picker modal for NanoShell.

use super::*;

/// State for the RAWG metadata picker modal opened from a game card's context menu or Game Options.
pub(crate) struct RawgPickerState {
    pub(crate) game: Game,
    pub(crate) query: String,
    pub(crate) query_dirty: bool,
    pub(crate) search_seq: u64,
    pub(crate) results: Vec<crate::rom::rawg::RawgGame>,
    /// Cached preview paths keyed by `RawgGame.id` as they finish downloading.
    pub(crate) thumbs: std::collections::HashMap<i32, PathBuf>,
    pub(crate) focused: usize,
    pub(crate) loading: bool,
    pub(crate) status: String,
}

/// Root view of the console shell.

impl NanoShell {
    pub(crate) fn open_rawg_picker(&mut self, game: crate::core::models::Game, cx: &mut Context<Self>) {
        let client = cx.global::<RawgClient>().clone();
        if !client.has_key() {
            self.announce("Add a TheGamesDB or RAWG key in Settings → Library");
            cx.notify();
            return;
        }
        let query = game.title.clone();
        self.rawg_picker = Some(RawgPickerState {
            game: game.clone(),
            query: query.clone(),
            query_dirty: false,
            search_seq: 0,
            results: Vec::new(),
            thumbs: std::collections::HashMap::new(),
            focused: 0,
            loading: true,
            status: format!("Searching RAWG for \"{}\"...", query),
        });
        cx.notify();
        self.run_rawg_search(query, cx);
    }

    pub(crate) fn run_rawg_search(&mut self, raw_query: String, cx: &mut Context<Self>) {
        let query = raw_query.trim().to_string();
        if query.is_empty() {
            if let Some(picker) = self.rawg_picker.as_mut() {
                picker.loading = false;
                picker.status = "Enter a search query first".to_string();
            }
            cx.notify();
            return;
        }

        let client = cx.global::<RawgClient>().clone();
        if !client.has_key() {
            self.announce("Add a TheGamesDB or RAWG key in Settings → Library");
            cx.notify();
            return;
        }

        let platform_id: Option<u32> = self
            .rawg_picker
            .as_ref()
            .map(|p| p.game.platform.to_ascii_lowercase())
            .and_then(|plat| match plat.as_str() {
                "ps2" => Some(8),
                "ps1" | "psx" => Some(10),
                "psp" => Some(38),
                "gc" | "gamecube" => Some(2),
                "3ds" => Some(37),
                _ => None,
            });

        let seq = if let Some(picker) = self.rawg_picker.as_mut() {
            picker.query = query.clone();
            picker.query_dirty = false;
            picker.search_seq = picker.search_seq.wrapping_add(1);
            picker.loading = true;
            picker.focused = 0;
            picker.status = format!("Searching RAWG for \"{}\"...", query);
            picker.search_seq
        } else {
            return;
        };
        cx.notify();

        let search_query = query.clone();
        let cache_dir = self.data_dir.join("cache").join("media");
        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let mut client = client;
                let res = client.search_games(&search_query, platform_id).await;
                let hits_for_thumbs: Vec<(i32, crate::rom::rawg::RawgImage)> = match &res {
                    Ok(list) => list
                        .iter()
                        .filter_map(|g| {
                            g.cover
                                .clone()
                                .or_else(|| g.banner.clone())
                                .map(|img| (g.id, img))
                        })
                        .collect(),
                    Err(_) => Vec::new(),
                };
                let _ = this.update(&mut app, |this, cx| {
                    if let Some(picker) = this.rawg_picker.as_mut() {
                        if picker.search_seq != seq {
                            return;
                        }
                        picker.loading = false;
                        picker.focused = 0;
                        picker.thumbs.clear();
                        match res {
                            Ok(list) if list.is_empty() => {
                                picker.results.clear();
                                picker.status = format!("No RAWG results found for \"{query}\"");
                            }
                            Ok(list) => {
                                picker.status = format!(
                                    "{} result(s) for \"{query}\" — Click or Enter to apply, or edit query above",
                                    list.len()
                                );
                                picker.results = list;
                            }
                            Err(e) => {
                                picker.results.clear();
                                picker.status = format!("RAWG search error: {e}");
                            }
                        }
                    }
                    cx.notify();
                });

                for (rawg_id, img) in hits_for_thumbs {
                    if let Some(path) =
                        crate::rom::rawg::download_preview_thumb(&img, rawg_id, &cache_dir).await
                    {
                        let still_valid = this
                            .update(&mut app, |this, cx| {
                                let Some(picker) = this.rawg_picker.as_mut() else {
                                    return false;
                                };
                                if picker.search_seq != seq {
                                    return false;
                                }
                                picker.thumbs.insert(rawg_id, path);
                                cx.notify();
                                true
                            })
                            .unwrap_or(false);
                        if !still_valid {
                            break;
                        }
                    }
                }
            }
        })
        .detach();
    }

    pub(crate) fn open_rawg_query_keyboard(&mut self, cx: &mut Context<Self>) {
        let current_query = self
            .rawg_picker
            .as_ref()
            .map(|p| p.query.clone())
            .unwrap_or_default();
        cx.global::<AudioPlayer>().play_modal(true);
        let mut kb = KeyboardState::default();
        kb.text = current_query;
        self.keyboard_state = Some(kb);
        self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::RawgQuery, field: 0 });
        cx.notify();
    }

    /// Apply the user-selected RAWG entry to the target game and download its cover if available.
    pub(crate) fn apply_rawg_match(
        &mut self,
        target: crate::core::models::Game,
        chosen: crate::rom::rawg::RawgGame,
        cx: &mut Context<Self>,
    ) {
        self.rawg_picker = None;
        self.announce(&format!("Applying \"{}\" to {}...", chosen.title, target.title));
        cx.notify();

        let db = self.db.clone();
        let cache_dir = self.data_dir.join("cache").join("media");
        let game_id = target.id.clone();

        cx.spawn(move |this: WeakEntity<NanoShell>, cx: &mut AsyncApp| {
            let mut app = (&*cx).clone();
            async move {
                let mut cover_path: Option<String> = None;
                let mut backdrop_path: Option<String> = None;
                let mut cover_note: Option<String> = None;
                if let Some(ref img) = chosen.cover {
                    match crate::rom::rawg::download_cover_art(img, &game_id, &cache_dir).await {
                        Ok(path) => cover_path = Some(path.to_string_lossy().into_owned()),
                        Err(e) => cover_note = Some(format!("cover download failed: {e}")),
                    }
                } else {
                    cover_note = Some("no artwork URL on the match".to_string());
                }
                if let Some(ref b_img) = chosen.banner {
                    if let Ok(path) = crate::rom::rawg::download_banner_art(b_img, &game_id, &cache_dir).await {
                        backdrop_path = Some(path.to_string_lossy().into_owned());
                    }
                }
                // The old banner belongs to the previous match: drop it when there is no new one.
                if backdrop_path.is_none() {
                    crate::rom::rawg::remove_old_art(&cache_dir.join(&game_id), "banner", None);
                }

                let genres_str = chosen.genres.as_ref().map(|gs| {
                    gs.iter()
                        .map(|g| g.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                });
                let year = chosen.release_year();
                let rating = chosen.rating;
                let summary = chosen.summary.clone();
                let new_title = chosen.title.clone();

                let save_res = app
                    .background_executor()
                    .spawn(async move {
                        let conn = db.lock().map_err(|e| e.to_string())?;
                        let meta = crate::domain::ports::MetadataUpdate {
                            title: new_title,
                            summary,
                            genres_json: genres_str,
                            release_year: year,
                            rating,
                            cover_path,
                            backdrop_path,
                        };
                        let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                        crate::application::LibraryUseCase::new(&repo)
                            .update_metadata(&game_id, &meta)
                    })
                    .await;

                let msg = match save_res {
                    Ok(()) => match cover_note {
                        None => format!("Updated \"{}\" with RAWG match \"{}\"", target.title, chosen.title),
                        Some(n) => format!("Updated \"{}\" ({n})", chosen.title),
                    },
                    Err(e) => format!("Failed saving RAWG match: {e}"),
                };

                let _ = this.update(&mut app, |this, cx| {
                    this.announce(&msg);
                    this.after_library_change();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(crate) fn rawg_picker_view(
        &mut self,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(picker) = self.rawg_picker.as_ref() else {
            return div().into_any_element();
        };

        let mut rows = div()
            .id("rawg-picker-rows")
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .max_h(px(360.))
            .overflow_y_scroll();
        if picker.loading {
            rows = rows.child(
                div()
                    .p_4()
                    .text_color(hex(&c.text_secondary))
                    .child(gpui_kit::SharedString::from(picker.status.clone())),
            );
        } else if picker.results.is_empty() {
            rows = rows.child(
                div()
                    .p_4()
                    .text_color(hex(&c.text_secondary))
                    .child(gpui_kit::SharedString::from(picker.status.clone())),
            );
        } else {
            let focused_idx = picker.focused.min(picker.results.len() - 1);
            for (i, hit) in picker.results.iter().enumerate() {
                let selected = i == focused_idx;
                let meta_year = hit
                    .release_year()
                    .map(|y| y.to_string())
                    .unwrap_or_else(|| "—".to_string());
                let meta_genres = hit
                    .genres
                    .as_ref()
                    .map(|gs| gs.iter().take(2).map(|g| g.name.as_str()).collect::<Vec<_>>().join(", "))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Genre unknown".to_string());
                let meta_rating = hit
                    .rating
                    .map(|r| format!("{:.0}%", r))
                    .unwrap_or_else(|| "—".to_string());
                let sub = format!("{meta_year}  ·  {meta_genres}  ·  {meta_rating}");

                let row_bg = if selected {
                    hex(&c.accent_primary)
                } else {
                    hex(&c.bg_surface)
                };
                let row_fg = if selected {
                    hex(&c.on_fill(&c.accent_primary))
                } else {
                    hex(&c.text_primary)
                };
                let sub_fg = if selected {
                    hex(&c.on_fill(&c.accent_primary))
                } else {
                    hex(&c.text_secondary)
                };

                let target_game = picker.game.clone();
                let chosen_hit = hit.clone();
                let thumb_path = picker
                    .thumbs
                    .get(&hit.id)
                    .filter(|p| p.is_file())
                    .cloned();
                let fallback_monogram = crate::ui::components::game_card::monogram(&hit.title);
                let thumb_cell = div()
                    .w(px(72.))
                    .h(px(48.))
                    .flex_none()
                    .rounded(px(10.))
                    .overflow_hidden()
                    .bg(hex(&c.bg_elevated))
                    .border_1()
                    .border_color(if selected {
                        hex(&c.focus_ring)
                    } else {
                        hex(&c.line())
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(match thumb_path {
                        Some(path) => img(path)
                            .size_full()
                            .object_fit(gpui_kit::ObjectFit::Cover)
                            .into_any_element(),
                        None => div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(&c.text_muted))
                            .child(gpui_kit::SharedString::from(fallback_monogram))
                            .into_any_element(),
                    });

                rows = rows.child(
                    div()
                        .id(("rawg-hit", i))
                        .px_4()
                        .py_3()
                        .rounded(px(6.))
                        .cursor_pointer()
                        .bg(row_bg)
                        .border_1()
                        .border_color(if selected { hex(&c.focus_ring) } else { hex(&c.line()) })
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(thumb_cell)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(row_fg)
                                        .child(gpui_kit::SharedString::from(hit.title.clone())),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(sub_fg)
                                        .child(gpui_kit::SharedString::from(sub)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(row_fg)
                                .child(if selected { "Select" } else { "Apply" }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.apply_rawg_match(target_game.clone(), chosen_hit.clone(), cx);
                        })),
                );
            }
        }

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .child(
                div()
                    .id("rawg-picker-backdrop")
                    .occlude()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(hex("#00000099"))
                    .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.rawg_picker = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("rawg-picker-card")
                    .occlude()
                    .relative()
                    .w_full()
                    .max_w(px(640.))
                    .p_5()
                    .rounded(px(10.))
                    .bg(hex(&c.bg_elevated))
                    .border_2()
                    .border_color(hex(&c.line()))
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child(gpui_kit::SharedString::from(format!(
                                        "Choose RAWG metadata — {}",
                                        picker.game.title
                                    ))),
                            )
                            .child(
                                div()
                                    .id("rawg-picker-close")
                                    .px_3()
                                    .py_1()
                                    .rounded(px(10.))
                                    .cursor_pointer()
                                    .bg(hex(&c.bg_surface))
                                    .border_1()
                                    .border_color(hex(&c.line()))
                                    .text_xs()
                                    .text_color(hex(&c.text_secondary))
                                    .child("Cancel (B)")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.rawg_picker = None;
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("rawg-query-box")
                                    .flex_1()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .bg(hex(&c.bg_surface))
                                    .border_1()
                                    .border_color(hex(&c.focus_ring))
                                    .text_sm()
                                    .text_color(hex(&c.text_primary))
                                    .child(gpui_kit::SharedString::from(if picker.query.is_empty() {
                                        "Type or click to enter search query...".to_string()
                                    } else {
                                        picker.query.clone()
                                    }))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_rawg_query_keyboard(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id("rawg-query-edit")
                                    .px_3()
                                    .py_2()
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .bg(hex(&c.bg_surface))
                                    .border_1()
                                    .border_color(hex(&c.line()))
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child("Edit Query")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_rawg_query_keyboard(cx);
                                    })),
                            )
                            .child({
                                let q = picker.query.clone();
                                div()
                                    .id("rawg-query-search")
                                    .px_4()
                                    .py_2()
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .bg(hex(&c.accent_primary))
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.on_fill(&c.accent_primary)))
                                    .child("Search")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.run_rawg_search(q.clone(), cx);
                                    }))
                            }),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(hex(&c.text_muted))
                            .child(gpui_kit::SharedString::from(picker.status.clone())),
                    )
                    .child(rows),
            )
            .into_any_element()
    }

}
