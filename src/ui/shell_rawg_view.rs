//! Rendering for the RAWG metadata search picker modal.

use super::*;

impl NanoShell {
    pub(crate) fn rawg_picker_view(
        &mut self,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(picker) = self.rawg_picker.as_ref() else {
            return div().into_any_element();
        };

        let focused_idx = if picker.results.is_empty() {
            0
        } else {
            picker.focused.min(picker.results.len() - 1)
        };
        let mut rows = div()
            .id("rawg-picker-rows")
            .min_h_0()
            .flex()
            .flex_col()
            .gap_2()
            .max_h(px(400.))
            .overflow_y_scroll()
            .track_scroll(&crate::ui::components::motion::follow_scroll("rawg-picker", focused_idx));
        if picker.loading {
            rows = rows.child(
                div()
                    .p_5()
                    .rounded(px(10.))
                    .bg(hex(&c.bg_surface))
                    .text_sm()
                    .text_color(hex(&c.text_secondary))
                    .child(gpui_kit::SharedString::from(picker.status.clone())),
            );
        } else if picker.results.is_empty() {
            rows = rows.child(
                div()
                    .p_5()
                    .rounded(px(10.))
                    .bg(hex(&c.bg_surface))
                    .text_sm()
                    .text_color(hex(&c.text_secondary))
                    .child(gpui_kit::SharedString::from(picker.status.clone())),
            );
        } else {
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
                    .filter(|s| !s.is_empty());
                let mut parts = vec![meta_year];
                if let Some(genres) = meta_genres {
                    parts.push(genres);
                }
                if let Some(r) = hit.rating.filter(|r| *r > 0.0) {
                    parts.push(format!("{r:.0}%"));
                }
                if hit.cover.is_some() {
                    parts.push("Has art".to_string());
                } else {
                    parts.push("No art".to_string());
                }
                let sub = parts.join("  ·  ");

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
                let summary_snippet = hit
                    .summary
                    .as_deref()
                    .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|s| !s.is_empty())
                    .map(|s| {
                        if s.chars().count() > 96 {
                            let cut: String = s.chars().take(96).collect();
                            format!("{}…", cut.trim_end())
                        } else {
                            s
                        }
                    });

                let target_game = picker.game.clone();
                let chosen_hit = hit.clone();
                let thumb_path = picker
                    .thumbs
                    .get(&i)
                    .filter(|p| crate::rom::thumbs::media_exists(&p.to_string_lossy()))
                    .cloned();
                let fallback_monogram = crate::ui::components::game_card::monogram(&hit.title);
                let thumb_cell = div()
                    .w(px(56.))
                    .h(px(72.))
                    .flex_none()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .bg(hex(&c.bg_base))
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
                            .rounded(px(7.))
                            .object_fit(gpui_kit::ObjectFit::Contain)
                            .into_any_element(),
                        None => div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(&c.text_muted))
                            .child(gpui_kit::SharedString::from(fallback_monogram))
                            .into_any_element(),
                    });

                let mut info_col = div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .flex_1()
                    .gap(px(2.))
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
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
                    );
                if let Some(snippet) = summary_snippet {
                    info_col = info_col.child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_xs()
                            .text_color(sub_fg)
                            .opacity(0.85)
                            .child(gpui_kit::SharedString::from(snippet)),
                    );
                }

                let on_fill = c.on_fill(&c.accent_primary);
                let action_bg = crate::ui::components::buttons::alpha(
                    if selected { &on_fill } else { &c.text_primary },
                    "18",
                );
                let row_hover = crate::ui::mix(&c.bg_surface, &c.text_primary, 0.08);
                let row_hover_border = c.accent_secondary.clone();
                rows = rows.child(
                    div()
                        .id(("rawg-hit", i))
                        .px_3()
                        .py_2()
                        .rounded(px(10.))
                        .cursor_pointer()
                        .bg(row_bg)
                        .border_1()
                        .border_color(if selected { hex(&c.focus_ring) } else { hex(&c.line()) })
                        .when(!selected, |d| {
                            d.hover(move |st| {
                                st.bg(hex(&row_hover)).border_color(hex(&row_hover_border))
                            })
                        })
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(thumb_cell)
                        .child(info_col)
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded(px(8.))
                                .bg(hex(&action_bg))
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(row_fg)
                                .child(if selected { "Apply" } else { "Select" }),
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
                    .max_w(px(720.))
                    .p_5()
                    .rounded(px(12.))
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
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(&c.text_primary))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(gpui_kit::SharedString::from(format!(
                                                "Choose Metadata — {}",
                                                picker.game.title
                                            ))),
                                    )
                                    .child(components::console::meta_chip(
                                        picker.game.platform.to_uppercase(),
                                        c,
                                    )),
                            )
                            .child({
                                let close_hover = crate::ui::mix(&c.bg_surface, &c.text_primary, 0.10);
                                let close_fg = c.text_primary.clone();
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
                                    .hover(move |st| {
                                        st.bg(hex(&close_hover)).text_color(hex(&close_fg))
                                    })
                                    .child("Close")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.rawg_picker = None;
                                        cx.notify();
                                    }))
                            }),
                    )
                    .child({
                        let pad = components::glyphs::current_type(cx.global::<Gamepad>().state());
                        let x_glyph = components::glyphs::hint_key_glyph("X", pad);
                        let query_focused = picker.query_dirty || picker.results.is_empty();
                        let q_hover = crate::ui::mix(&c.bg_surface, &c.text_primary, 0.08);
                        let q_ring = c.accent_secondary.clone();
                        let search_hover = crate::ui::mix(&c.accent_primary, &c.text_primary, 0.14);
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
                                    .rounded(px(10.))
                                    .cursor_pointer()
                                    .bg(hex(&c.bg_surface))
                                    .border_1()
                                    .border_color(if query_focused {
                                        hex(&c.focus_ring)
                                    } else {
                                        hex(&c.line())
                                    })
                                    .hover(move |st| {
                                        st.bg(hex(&q_hover)).border_color(hex(&q_ring))
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .text_sm()
                                    .text_color(hex(&c.text_primary))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_ellipsis()
                                            .child(gpui_kit::SharedString::from(
                                                if picker.query.is_empty() {
                                                    "Type or click to enter search query...".to_string()
                                                } else {
                                                    picker.query.clone()
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(6.))
                                            .bg(hex(&crate::ui::components::buttons::alpha(
                                                &c.text_primary,
                                                "14",
                                            )))
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(hex(&c.text_secondary))
                                            .child(gpui_kit::SharedString::from(format!(
                                                "{x_glyph} Edit"
                                            ))),
                                    )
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
                                    .rounded(px(10.))
                                    .cursor_pointer()
                                    .bg(hex(&c.accent_primary))
                                    .hover(move |st| st.bg(hex(&search_hover)))
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.on_fill(&c.accent_primary)))
                                    .child("Search")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.run_rawg_search(q.clone(), cx);
                                    }))
                            })
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(hex(&c.text_muted))
                            .child(gpui_kit::SharedString::from(picker.status.clone())),
                    )
                    .child(rows)
                    .child({
                        let pad = components::glyphs::current_type(cx.global::<Gamepad>().state());
                        let a_glyph = components::glyphs::hint_key_glyph("A", pad);
                        let x_glyph = components::glyphs::hint_key_glyph("X", pad);
                        let y_glyph = components::glyphs::hint_key_glyph("Y", pad);
                        let b_glyph = components::glyphs::hint_key_glyph("B", pad);
                        let a_label = if picker.query_dirty || picker.results.is_empty() {
                            "Search"
                        } else {
                            "Apply"
                        };
                        div()
                            .pt_1()
                            .flex()
                            .items_center()
                            .justify_end()
                            .child(components::steam::hint_row_tight(
                                &[
                                    ("↑ ↓", "Move"),
                                    (&a_glyph, a_label),
                                    (&x_glyph, "Edit"),
                                    (&y_glyph, "Search"),
                                    (&b_glyph, "Cancel"),
                                ],
                                c,
                            ))
                    }),
            )
            .into_any_element()
    }

}
