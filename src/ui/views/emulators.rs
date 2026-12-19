//! Emulator manager: one console card per emulator (PCSX2, PPSSPP) with status
//! badges and a focused action popup for installed emulators (protects Remove).

use crate::emulator::installer::{self, InstallState};
use crate::emulator::registry;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px, AnyElement, FontWeight};

/// What an action does when activated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmuAction {
    Install(String),
    Remove(String),
    /// Open the Reinstall / Remove popup for an installed emulator.
    OpenMenu(String),
    Busy,
    Unsupported,
    Back,
}

/// One emulator card on the main screen.
pub struct EmuCard {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub badge: String,
    pub badge_kind: BadgeKind,
    pub detail: String,
    pub action: EmuAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeKind {
    Installed,
    NotInstalled,
    Busy,
    Failed,
    Unavailable,
}

/// Action popup opened for an installed emulator.
#[derive(Debug, Clone)]
pub struct EmuMenu {
    pub id: String,
    pub name: String,
    pub focused: usize,
}

/// One row inside the installed-emulator action popup.
pub struct EmuMenuEntry {
    pub label: String,
    pub detail: String,
    pub action: EmuAction,
}

impl EmuMenu {
    pub fn entries(&self) -> Vec<EmuMenuEntry> {
        vec![
            EmuMenuEntry {
                label: format!("Reinstall {}", self.name),
                detail: "Download and set up the latest version again".into(),
                action: EmuAction::Install(self.id.clone()),
            },
            EmuMenuEntry {
                label: format!("Remove {}", self.name),
                detail: "Delete the installed emulator files (keeps your saves)".into(),
                action: EmuAction::Remove(self.id.clone()),
            },
            EmuMenuEntry {
                label: "Cancel".into(),
                detail: String::new(),
                action: EmuAction::Back,
            },
        ]
    }
}

/// Build one card per registered emulator.
pub fn cards() -> Vec<EmuCard> {
    let mut out = Vec::new();
    for e in registry::default_profiles() {
        if !installer::is_supported(&e.id) {
            out.push(EmuCard {
                id: e.id.clone(),
                name: e.name.clone(),
                platform: e.platform.clone(),
                badge: "Unavailable".into(),
                badge_kind: BadgeKind::Unavailable,
                detail: format!("No prebuilt download for {} {}", std::env::consts::OS, std::env::consts::ARCH),
                action: EmuAction::Unsupported,
            });
            continue;
        }
        let state = installer::state(&e.id);
        match &state {
            s if s.is_busy() => out.push(EmuCard {
                id: e.id.clone(),
                name: e.name.clone(),
                platform: e.platform.clone(),
                badge: "Installing…".into(),
                badge_kind: BadgeKind::Busy,
                detail: s.label(),
                action: EmuAction::Busy,
            }),
            InstallState::Installed => out.push(EmuCard {
                id: e.id.clone(),
                name: e.name.clone(),
                platform: e.platform.clone(),
                badge: "Installed".into(),
                badge_kind: BadgeKind::Installed,
                detail: "Ready to play. Press A for Reinstall or Remove.".into(),
                action: EmuAction::OpenMenu(e.id.clone()),
            }),
            InstallState::Failed(_) => out.push(EmuCard {
                id: e.id.clone(),
                name: e.name.clone(),
                platform: e.platform.clone(),
                badge: "Failed".into(),
                badge_kind: BadgeKind::Failed,
                detail: format!("{} — press A to retry", state.label()),
                action: EmuAction::Install(e.id.clone()),
            }),
            _ => out.push(EmuCard {
                id: e.id.clone(),
                name: e.name.clone(),
                platform: e.platform.clone(),
                badge: "Not Installed".into(),
                badge_kind: BadgeKind::NotInstalled,
                detail: "One-click install: downloads and configures automatically.".into(),
                action: EmuAction::Install(e.id.clone()),
            }),
        }
    }
    out
}

/// Responsive column count for the emulator card grid.
pub fn grid_cols(win_w: f32) -> usize {
    if win_w >= 1180.0 {
        3
    } else if win_w >= 760.0 {
        2
    } else {
        1
    }
}

/// View state.
#[derive(Debug, Clone, Default)]
pub struct EmulatorsState {
    pub focused: usize,
    pub status: String,
    pub menu: Option<EmuMenu>,
}

impl EmulatorsState {
    pub fn move_focus(&mut self, dx: isize, dy: isize, cols: usize) {
        if let Some(menu) = &mut self.menu {
            let delta = if dy != 0 { dy } else { dx };
            let n = menu.entries().len() as isize;
            if n > 0 && delta != 0 {
                menu.focused = (menu.focused as isize + delta).rem_euclid(n) as usize;
            }
            return;
        }
        let n = cards().len() as isize;
        if n > 0 && (dx != 0 || dy != 0) {
            let next = self.focused as isize + dx + dy * cols.max(1) as isize;
            self.focused = next.rem_euclid(n) as usize;
        }
    }
}

pub fn emulators_view(
    state: &EmulatorsState,
    win_w: f32,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let cols = grid_cols(win_w);
    let gap = 16.0f32;
    let avail = (win_w - 64.0).max(320.0);
    let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).clamp(260.0, 420.0);

    let all_cards = cards();
    let total_emus = all_cards.len();
    let installed_emus = all_cards.iter().filter(|c| c.badge_kind == BadgeKind::Installed).count();
    let summary = format!(
        "{installed_emus} of {total_emus} emulators installed — select a card to install or manage"
    );

    let hover_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.14);
    let hover_ring = crate::ui::components::buttons::alpha(&c.focus_ring, "66");

    let card_list: Vec<AnyElement> = all_cards
        .into_iter()
        .enumerate()
        .map(|(i, card)| {
            let focused = state.menu.is_none() && i == state.focused;
            let (badge_bg, badge_fg) = match card.badge_kind {
                BadgeKind::Installed => (c.accent_primary.clone(), c.bg_base.clone()),
                BadgeKind::Busy => (c.bg_elevated.clone(), c.text_primary.clone()),
                BadgeKind::Failed => (c.status_danger.clone(), c.text_primary.clone()),
                BadgeKind::NotInstalled | BadgeKind::Unavailable => {
                    (c.bg_elevated.clone(), c.text_secondary.clone())
                }
            };
            let hb = hover_bg.clone();
            let hr = hover_ring.clone();
            div()
                .id(("emu-card", i))
                .w(px(card_w))
                .h(px(210.))
                .flex_none()
                .p_5()
                .rounded(px(12.))
                .cursor_pointer()
                .bg(hex(&if focused { c.bg_elevated.clone() } else { c.bg_surface.clone() }))
                .border_color(hex(&if focused { c.focus_ring.clone() } else { c.line() }))
                .border_3()
                .when(focused, |d| d.shadow_lg())
                .when(!focused, move |d| d.hover(move |st| st.bg(hex(&hb)).border_color(hex(&hr))))
                .flex()
                .flex_col()
                .justify_between()
                .gap_3()
                .on_click(cx.listener(move |this, _, _, cx| this.emulator_click(i, cx)))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .size(px(64.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(12.))
                                .bg(hex(&c.bg_base))
                                .child(crate::ui::components::icons::emulator_logo(&card.id, 44.)),
                        )
                        .child(
                            div()
                                .px_3()
                                .py_1()
                                .rounded(px(999.))
                                .bg(hex(&badge_bg))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(&badge_fg))
                                .child(card.badge),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_size(gpui_kit::rems(20. / 16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(hex(&c.text_primary))
                                        .text_ellipsis()
                                        .child(card.name),
                                )
                                .child(
                                    div()
                                        .px_2()
                                        .py_0p5()
                                        .rounded(px(10.))
                                        .bg(hex(&c.bg_base))
                                        .text_xs()
                                        .text_color(hex(&c.text_muted))
                                        .child(card.platform),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(hex(&c.text_secondary))
                                .child(card.detail),
                        ),
                )
                .into_any_element()
        })
        .collect();

    let mut rows = div().w_full().flex().flex_col().gap(px(gap));
    let mut iter = card_list.into_iter();
    loop {
        let chunk: Vec<AnyElement> = iter.by_ref().take(cols).collect();
        if chunk.is_empty() {
            break;
        }
        rows = rows.child(div().w_full().flex().gap(px(gap)).children(chunk));
    }

    let mut content = div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(
            div()
                .text_size(gpui_kit::rems(16. / 16.))
                .text_color(hex(&c.text_secondary))
                .child(summary),
        )
        .child(
            div()
                .id("emu-grid-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .w_full()
                .child(rows)
                .child(
                    div()
                        .pt_4()
                        .text_sm()
                        .text_color(hex(&c.text_muted))
                        .child("Emulators are saved in data/emulators and launched automatically."),
                ),
        );

    if let Some(menu) = &state.menu {
        let entries: Vec<AnyElement> = menu
            .entries()
            .into_iter()
            .enumerate()
            .map(|(i, e)| {
                row_button(
                    "emu-menu",
                    i,
                    ("emu-menu-row", i),
                    e.label,
                    e.detail,
                    i == menu.focused,
                    c,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.emulator_menu_click(i, cx)))
                .into_any_element()
            })
            .collect();

        content = content.child(
            div()
                .id("emu-menu-backdrop")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui_kit::rgba(0x00000088))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.emulators_state.menu = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("emu-menu-card")
                        .w(px(460.))
                        .p_5()
                        .rounded(px(10.))
                        .bg(hex(&c.bg_surface))
                        .border_2()
                        .border_color(hex(&c.line()))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .on_click(|_, _, _| {})
                        .child(
                            div()
                                .text_size(gpui_kit::rems(20. / 16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(hex(&c.text_primary))
                                .child(format!("{} Options", menu.name)),
                        )
                        .child(div().flex().flex_col().gap_2().children(entries)),
                ),
        );
    }

    page("Emulators", &state.status, content, c, cx)
}
