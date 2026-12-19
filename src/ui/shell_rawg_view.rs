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
