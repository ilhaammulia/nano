//! Card and Game Hub context menu overlays for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn activate_card_menu_item(&mut self, index: usize, item_idx: usize, cx: &mut Context<Self>) {
        self.context_menu = None;
        match item_idx {
            0 => {
                if let Some(game) = self.games.get(index).cloned() {
                    self.fix_match_game(game, cx);
                }
            }
            1 => {
                if let Some(game) = self.games.get(index).cloned() {
                    self.open_rawg_picker(game, cx);
                }
            }
            2 => {
                cx.global::<AudioPlayer>().play_select();
                self.focused = index;
                if let Some(game) = self.games.get(index).cloned() {
                    self.launch_game_hub(game, cx);
                }
            }
            3 => {
                if let Some(game) = self.games.get(index).cloned() {
                    self.remove_game(game, cx);
                }
            }
            4 => {
                self.focused = index;
                self.toggle_favorite();
            }
            _ => {}
        }
        cx.notify();
    }

    /// Search RAWG for a specific game so the user can pick the right entry manually.

    pub(crate) fn detail_context_menu(
        &mut self,
        pos: gpui_kit::Point<gpui_kit::Pixels>,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focus = self.context_menu_focus;
        let game_opt = self.current_game.clone();
        let title = game_opt.as_ref().map(|g| g.title.clone()).unwrap_or_default();
        let fav_label = game_opt
            .as_ref()
            .map(|g| {
                if g.is_favorite {
                    "Remove from Favorites"
                } else {
                    "Add to Favorites"
                }
            })
            .unwrap_or("Add to Favorites");
        let labels: [&str; 5] = [
            "Update info & cover",
            "Choose metadata",
            "Show in folder",
            fav_label,
            "Remove game (keeps saves)",
        ];

        let mut list = div()
            .id("detail-context-menu")
            .occlude()
            .absolute()
            .left(pos.x)
            .top(pos.y)
            .w(px(280.))
            .p_2()
            .rounded(px(12.))
            .bg(hex(&c.bg_elevated))
            .border_1()
            .border_color(hex(&c.line()))
            .shadow_lg()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .px_4()
                    .py_1()
                    .text_xs()
                    .text_color(hex(&c.text_muted))
                    .overflow_hidden()
                    .max_h(px(20.))
                    .child(gpui_kit::SharedString::from(title)),
            );

        for (idx, label) in labels.iter().enumerate() {
            let active = idx == focus;
            let hover_bg = c.accent_primary.clone();
            let hover_fg = c.on_fill(&c.accent_primary);
            let active_fg = hover_fg.clone();
            let mut el = div()
                .id(("hub-ctx-item", idx))
                .px_4()
                .py_2()
                .rounded(px(10.))
                .cursor_pointer()
                .hover(move |s| s.bg(hex(&hover_bg)).text_color(hex(&hover_fg)));
            if active {
                el = el
                    .bg(hex(&c.accent_primary))
                    .text_color(hex(&active_fg))
                    .font_weight(FontWeight::SEMIBOLD);
            } else {
                el = el.text_color(hex(&c.text_primary));
            }
            if let Some(ref g) = game_opt {
                let target_game = g.clone();
                el = el.child(*label).on_click(cx.listener(move |this, _, _, cx| {
                    this.run_detail_context_item(target_game.clone(), idx, cx);
                }));
            } else {
                el = el.child(*label);
            }
            list = list.child(el);
        }

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                div()
                    .id("hub-ctx-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    }))
                    .on_mouse_down(gpui_kit::MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    })),
            )
            .child(list)
    }

    /// Right-click menu for one game card, with a click-away backdrop.
    pub(crate) fn card_menu(
        &mut self,
        index: usize,
        pos: gpui_kit::Point<gpui_kit::Pixels>,
        c: &crate::ui::theme::SemanticColorTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focus = self.context_menu_focus;
        let item = |idx: usize, id: &'static str, label: &'static str| {
            let active = idx == focus;
            let hover_bg = c.accent_primary.clone();
            let hover_fg = c.on_fill(&c.accent_primary);
            let active_fg = hover_fg.clone();
            let mut el = div()
                .id(id)
                .px_4()
                .py_2()
                .rounded(px(10.))
                .cursor_pointer()
                .hover(move |s| s.bg(hex(&hover_bg)).text_color(hex(&hover_fg)));
            if active {
                el = el
                    .bg(hex(&c.accent_primary))
                    .text_color(hex(&active_fg))
                    .font_weight(FontWeight::SEMIBOLD);
            } else {
                el = el.text_color(hex(&c.text_primary));
            }
            el.child(label)
        };
        let title = self.games.get(index).map(|g| g.title.clone()).unwrap_or_default();
        let fav_label = self
            .games
            .get(index)
            .map(|g| {
                if g.is_favorite {
                    "Remove from Favorites"
                } else {
                    "Add to Favorites"
                }
            })
            .unwrap_or("Add to Favorites");
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .child(
                div()
                    .id("card-menu-backdrop")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .on_mouse_down(gpui_kit::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    }))
                    .on_mouse_down(gpui_kit::MouseButton::Right, cx.listener(|this, _, _, cx| {
                        this.context_menu = None;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("card-menu")
                    .occlude()
                    .absolute()
                    .left(pos.x)
                    .top(pos.y)
                    .w(px(260.))
                    .p_2()
                    .rounded(px(12.))
                    .bg(hex(&c.bg_elevated))
                    .border_1()
                    .border_color(hex(&c.line()))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .px_4()
                            .py_1()
                            .text_xs()
                            .text_color(hex(&c.text_muted))
                            .overflow_hidden()
                            .max_h(px(20.))
                            .child(gpui_kit::SharedString::from(title)),
                    )
                    .child(item(0, "ctx-update", "Update info & cover").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 0, cx);
                        },
                    )))
                    .child(item(1, "ctx-rawg", "Choose metadata").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 1, cx);
                        },
                    )))
                    .child(item(2, "ctx-details", "Details").on_click(cx.listener(move |this, _, _, cx| {
                        this.activate_card_menu_item(index, 2, cx);
                    })))
                    .child(item(3, "ctx-remove", "Remove game (keeps saves)").on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 3, cx);
                        },
                    )))
                    .child(item(4, "ctx-fav", fav_label).on_click(cx.listener(
                        move |this, _, _, cx| {
                            this.activate_card_menu_item(index, 4, cx);
                        },
                    ))),
            )
    }

}
