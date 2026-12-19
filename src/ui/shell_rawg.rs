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
        let kb = KeyboardState { text: current_query, ..Default::default() };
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

    /// Move focus inside the RAWG picker result list.
    pub(crate) fn rawg_picker_step(&mut self, delta: isize) {
        if let Some(p) = self.rawg_picker.as_mut() {
            if !p.results.is_empty() {
                if delta < 0 {
                    p.focused = p.focused.saturating_sub(delta.unsigned_abs());
                } else {
                    p.focused = (p.focused + delta as usize).min(p.results.len() - 1);
                }
            }
        }
    }

    /// Run a search if the query changed or results are empty, otherwise apply the focused match.
    pub(crate) fn rawg_picker_confirm(&mut self, cx: &mut Context<Self>) {
        let action = self.rawg_picker.as_ref().map(|p| {
            if p.query_dirty || p.results.is_empty() {
                (Some(p.query.clone()), None)
            } else if !p.loading {
                (None, p.results.get(p.focused).cloned().map(|h| (p.game.clone(), h)))
            } else {
                (None, None)
            }
        });
        if let Some((Some(q), _)) = action {
            self.run_rawg_search(q, cx);
        } else if let Some((_, Some((target, match_game)))) = action {
            self.apply_rawg_match(target, match_game, cx);
        }
    }
}
