//! Save card tile and save options overlay rendering for the Saves view.

use super::saves::{SaveGroupExt, SaveMenu, SavesState, SAVE_MENU_HEADER, SAVE_MENU_ROW, SAVE_MENU_W};
use crate::domain::save::{ago, human_size, SaveGroup};
use crate::ui::components::buttons::hex;
use crate::ui::components::icons::{icon, Icon};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, AnyElement, Context, Div, FontWeight, SharedString, Stateful};
use std::path::Path;

/// One card: the cloud card at index 0, then one game card per save group.
pub(super) fn save_card(
    state: &SavesState,
    index: usize,
    w: f32,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> Stateful<Div> {
    let focused = state.focused == index;
    let pop = if focused { crate::ui::components::motion::focus_pop("saves", index, 150) } else { 1.0 };
    let bg = if focused {
        crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.18 + 0.22 * (1.0 - pop))
    } else {
        c.bg_surface.clone()
    };
    let hover_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.14);
    let ring = format!("{}66", c.focus_ring.trim_start_matches('#'));
    let transparent = crate::ui::components::buttons::alpha(&c.bg_base, "00");

    // Cover art or cloud glyph on the left.
    let thumb: AnyElement = if index == 0 {
        let signed_in = state.account.is_some();
        let glyph = if signed_in { c.accent_secondary.clone() } else { c.text_muted.clone() };
        let edge = if signed_in { c.accent_secondary.clone() } else { c.line() };
        div()
            .w(px(84.))
            .h(px(112.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(hex(&c.bg_elevated))
            .border_1()
            .border_color(hex(&edge))
            .child(icon(Icon::Cloud, 44.0, &glyph))
            .into_any_element()
    } else if let Some(group) = state.groups.get(index - 1) {
        // The game's cover when it has one; otherwise the emulator the save belongs to.
        let cover = group
            .game
            .as_ref()
            .filter(|g| g.cover_path.as_deref().is_some_and(|p| Path::new(p).is_file()));
        match (cover, &group.game) {
            (Some(game), _) => {
                crate::ui::components::cover_tile("saves-thumb", index, format!("save-thumb-{index}"), game, 84.0, 112.0, false, false, c)
                    .into_any_element()
            }
            _ => {
                let emu = group_emulator(group);
                div()
                    .w(px(84.))
                    .h(px(112.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .bg(hex(&c.bg_elevated))
                    .border_1()
                    .border_color(hex(&c.line()))
                    .child(crate::ui::components::icons::emulator_logo(emu, 56.0))
                    .into_any_element()
            }
        }
    } else {
        div().w(px(84.)).h(px(112.)).flex_none().into_any_element()
    };

    let (title, line1, line2): (String, String, String) = if index == 0 {
        match &state.account {
            Some(name) => {
                let who = if name.trim().is_empty() { "Signed in".to_string() } else { format!("Signed in as {name}") };
                (
                    "Cloud saves".to_string(),
                    who,
                    "Sync, account and sign out are in the options menu".to_string(),
                )
            }
            None => (
                "Cloud saves".to_string(),
                "Not signed in".to_string(),
                "Sign in to keep saves in sync between devices".to_string(),
            ),
        }
    } else {
        match state.groups.get(index - 1) {
            Some(g) => {
                let n = g.saves.len();
                let sub = match &g.game {
                    Some(game) => game.platform.clone(),
                    None => "Not matched to a library game".to_string(),
                };
                let line1 = format!("{sub} · {n} save file{}", if n == 1 { "" } else { "s" });
                let (total_size, newest) = state
                    .group_stats
                    .get(index - 1)
                    .copied()
                    .unwrap_or_else(|| (g.total_size(), g.newest()));
                let line2 = format!("{} · changed {}", human_size(total_size), ago(newest));
                (g.title(), line1, line2)
            }
            None => (String::new(), String::new(), String::new()),
        }
    };

    let dot_color = if focused { c.text_primary.clone() } else { c.text_muted.clone() };
    let dot_hover_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.22);
    let mut dots_stack = div().flex().flex_col().items_center().gap_1();
    for _ in 0..3 {
        dots_stack = dots_stack.child(div().w(px(5.)).h(px(5.)).rounded(px(3.)).bg(hex(&dot_color)));
    }
    let dots = div()
        .id(("save-card-menu", index))
        .occlude()
        .flex_none()
        .w(px(36.))
        .h(px(44.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .hover(move |st| st.bg(hex(&dot_hover_bg)))
        .on_mouse_down(
            gpui_kit::MouseButton::Left,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                this.open_save_menu(index, Some(ev.position), cx);
            }),
        )
        .child(dots_stack);

    let hover_ring = ring;
    div()
        .id(("save-card", index))
        .relative()
        .left(px(if focused { (1.0 - pop) * 8.0 } else { 0.0 }))
        .w(px(w))
        .h(px(140.))
        .flex_none()
        .flex()
        .items_center()
        .gap_4()
        .p_3()
        .rounded(px(12.))
        .cursor_pointer()
        .bg(hex(&bg))
        .border_3()
        .border_color(hex(&if focused { c.focus_ring.clone() } else { transparent }))
        .when(focused, |d| d.shadow_lg())
        .when(!focused, |d| d.hover(move |st| st.bg(hex(&hover_bg)).border_color(hex(&hover_ring))))
        .child(thumb)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(gpui_kit::rems(22. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .text_ellipsis()
                        .child(SharedString::from(title)),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(17. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .text_ellipsis()
                        .child(SharedString::from(line1)),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(15. / 16.))
                        .text_color(hex(&c.text_muted))
                        .text_ellipsis()
                        .child(SharedString::from(line2)),
                ),
        )
        .child(dots)
        .on_mouse_down(
            gpui_kit::MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.saves_state.focused = index;
                this.saves_state.menu = None;
                cx.global::<crate::ui::AudioPlayer>().play_select();
                cx.notify();
            }),
        )
        .on_mouse_down(
            gpui_kit::MouseButton::Right,
            cx.listener(move |this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                this.open_save_menu(index, Some(ev.position), cx);
            }),
        )
}

/// Dim backdrop plus the options popup for the focused save card.
pub(super) fn save_menu_overlay(
    state: &SavesState,
    menu: &SaveMenu,
    win_w: f32,
    win_h: f32,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> AnyElement {
    let entries = state.menu_entries(menu.card);
    let footer_h = 32.0;
    let panel_h = SAVE_MENU_HEADER + entries.len() as f32 * SAVE_MENU_ROW + footer_h + 16.0;
    let (x, y) = match menu.pos {
        Some(p) => {
            let raw_x = f32::from(p.x) - SAVE_MENU_W + 24.0;
            (
                raw_x.min(win_w - SAVE_MENU_W - 12.0).max(12.0),
                f32::from(p.y).min(win_h - panel_h - 12.0).max(12.0),
            )
        }
        None => ((win_w - SAVE_MENU_W) / 2.0, ((win_h - panel_h) / 2.0).max(12.0)),
    };
    let title = state.card_title(menu.card);
    let selected_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.24);
    let hover_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.14);
    let rows: Vec<_> = entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let active = i == menu.focused;
            let hb = hover_bg.clone();
            div()
                .id(("save-menu-item", i))
                .w_full()
                .h(px(SAVE_MENU_ROW))
                .px_4()
                .flex()
                .flex_col()
                .justify_center()
                .gap_0p5()
                .rounded(px(10.))
                .cursor_pointer()
                .when(active, |d| d.bg(hex(&selected_bg)))
                .when(!active, move |d| d.hover(move |st| st.bg(hex(&hb))))
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(move |this, _, _, cx| this.save_menu_click(i, cx)),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(18. / 16.))
                        .font_weight(if active { FontWeight::BOLD } else { FontWeight::NORMAL })
                        .text_color(hex(&c.text_primary))
                        .text_ellipsis()
                        .child(SharedString::from(e.label.clone())),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(13. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .text_ellipsis()
                        .child(SharedString::from(e.detail.clone())),
                )
                .into_any_element()
        })
        .collect();

    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .child(
            div()
                .id("save-menu-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_mouse_down(
                    gpui_kit::MouseButton::Left,
                    cx.listener(|this, _, _, cx| this.close_save_menu(cx)),
                )
                .on_mouse_down(
                    gpui_kit::MouseButton::Right,
                    cx.listener(|this, _, _, cx| this.close_save_menu(cx)),
                ),
        )
        .child(
            div()
                .id("save-menu")
                .occlude()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(SAVE_MENU_W))
                .p_2()
                .rounded(px(12.))
                .bg(hex(&c.bg_elevated))
                .border_1()
                .border_color(hex(&c.line()))
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(SAVE_MENU_HEADER - 8.0))
                        .px_4()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(4.)).h(px(20.)).rounded(px(2.)).bg(hex(&c.accent_primary)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(gpui_kit::rems(20. / 16.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(hex(&c.text_primary))
                                .text_ellipsis()
                                .child(SharedString::from(title)),
                        ),
                )
                .children(rows)
                .child(
                    div()
                        .h(px(footer_h))
                        .mt_1()
                        .px_4()
                        .border_t_1()
                        .border_color(hex(&c.line()))
                        .flex()
                        .items_center()
                        .text_size(gpui_kit::rems(13. / 16.))
                        .text_color(hex(&c.text_muted))
                        .child("↑/↓ Move · Enter Select · Esc Close"),
                ),
        )
        .into_any_element()
}


/// Which emulator a save group belongs to: the game's own, else the kind of its first save.
pub(super) fn group_emulator(group: &SaveGroup) -> &str {
    if let Some(g) = &group.game {
        return if g.emulator_id.is_empty() { &g.platform } else { &g.emulator_id };
    }
    match group.saves.first().map(|s| s.kind) {
        Some(k) if k.starts_with("psp") => "ppsspp",
        Some(k) if k.starts_with("3ds") => "azahar",
        Some(k) if k.starts_with("ps1") => "duckstation",
        Some(k) if k.starts_with("gc") => "dolphin",
        _ => "pcsx2",
    }
}

