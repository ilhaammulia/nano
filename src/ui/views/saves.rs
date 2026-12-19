//! Saves: PS2 memory cards, PS2 save states, PSP memory stick saves and PSP save states.
//! Grouped per game: each registered game shows its memory cards, save states and
//! backups together. Unregistered saves fall under "Other saves".

use crate::application::SavesUseCase;
use crate::domain::save::{ago, human_size, SaveGroup};
use crate::ui::components::buttons::hex;
use crate::ui::components::icons::{icon, Icon};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px, AnyElement, Div, FontWeight, SharedString, Stateful};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveAction {
    /// Show a folder in the file manager.
    Open(PathBuf),
    /// Copy one save into data/backups.
    Backup(PathBuf),
    /// Copy every listed save into data/backups.
    BackupAll(Vec<PathBuf>),
    /// Sync every save with the Nano server.
    Sync,
    /// Open the sign-in screen.
    Account,
    /// Forget the signed-in account on this device.
    SignOut,
    /// A heading row: nothing to run.
    None,
    Back,
}

/// One entry in the save options popup opened for a game card.
#[derive(Debug, Clone)]
pub struct SaveMenuEntry {
    pub label: String,
    pub detail: String,
    pub action: SaveAction,
}

/// The open save options popup: the card it belongs to, the highlighted entry and
/// where it opened (`None` = centred, used for keyboard and controller).
#[derive(Debug, Clone)]
pub struct SaveMenu {
    pub card: usize,
    pub focused: usize,
    pub pos: Option<gpui_kit::Point<gpui_kit::Pixels>>,
}

/// Geometry shared by the popup renderer and the keyboard scroll maths.
pub const SAVE_MENU_W: f32 = 340.;
pub const SAVE_MENU_HEADER: f32 = 54.;
pub const SAVE_MENU_ROW: f32 = 50.;
/// Per-save backup entries shown on a game card before relying on "Back up all saves".
const MAX_SINGLE_ENTRIES: usize = 6;
/// Width at which the card list switches from one column to two.
pub const SAVES_TWO_COLUMN_W: f32 = 1180.;

#[derive(Debug, Clone, Default)]
pub struct SavesState {
    /// Focused card: 0 is the cloud card, then one card per save group.
    pub focused: usize,
    pub status: String,
    /// One card per game that has saves; an unmatched "Other saves" group may follow.
    pub groups: Vec<SaveGroup>,
    /// Cached `(total_size, newest)` per group in `groups`, computed in `refresh()`.
    pub group_stats: Vec<(u64, Option<std::time::SystemTime>)>,
    /// `Some(username)` when signed in to a Nano server (the name may be empty).
    pub account: Option<String>,
    pub backups: PathBuf,
    pub menu: Option<SaveMenu>,
}

impl SavesState {
    /// Card 0 is always the cloud card; the rest are the save groups.
    pub fn card_count(&self) -> usize {
        1 + self.groups.len()
    }

    /// Move focus across the card grid (dx steps sideways, dy rows up or down).
    pub fn move_focus(&mut self, dx: isize, dy: isize, cols: usize) {
        let n = self.card_count() as isize;
        if n <= 0 || (dx == 0 && dy == 0) {
            return;
        }
        let next = self.focused as isize + dx + dy * cols.max(1) as isize;
        self.focused = next.rem_euclid(n) as usize;
    }

    /// Title shown at the top of the options popup for a card.
    pub fn card_title(&self, card: usize) -> String {
        if card == 0 {
            return "Cloud saves".into();
        }
        match self.groups.get(card - 1) {
            Some(g) => match &g.game {
                Some(game) => game.title.clone(),
                None => "Other saves".into(),
            },
            None => String::new(),
        }
    }

    /// Load games from the db and rebuild the save cards grouped per game.
    pub fn refresh(&mut self, db: &Connection, backups: &Path, account: Option<&str>) {
        let repo = crate::infrastructure::database::SqliteGameRepository(db);
        let games = crate::application::LibraryUseCase::new(&repo)
            .load_games(None)
            .unwrap_or_default();
        self.groups = SavesUseCase::scan_groups(&games);
        self.group_stats = self
            .groups
            .iter()
            .map(|g| (g.total_size(), g.newest()))
            .collect();
        self.account = account.map(|s| s.to_string());
        self.backups = backups.to_path_buf();
        let n = self.card_count();
        if self.focused >= n {
            self.focused = 0;
        }
        if self.menu.as_ref().map_or(false, |m| m.card >= n) {
            self.menu = None;
        }
        // The popup may be open while a sync finishes and regroups the cards: keep the
        // highlighted entry inside the current list.
        if let Some(card) = self.menu.as_ref().map(|m| m.card) {
            let len = self.menu_entries(card).len();
            if let Some(m) = self.menu.as_mut() {
                if len > 0 {
                    m.focused = m.focused.min(len - 1);
                }
            }
        }
    }

    /// What the options popup offers for `card`: cloud and account actions on card 0;
    /// sync, backup and folder actions plus one backup entry per save on a game card.
    pub fn menu_entries(&self, card: usize) -> Vec<SaveMenuEntry> {
        let mut out = Vec::new();
        let entry = |label: &str, detail: &str, action: SaveAction| SaveMenuEntry {
            label: label.to_string(),
            detail: detail.to_string(),
            action,
        };
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        if card == 0 {
            match &self.account {
                Some(name) => {
                    let who = if name.trim().is_empty() { String::new() } else { format!(" as {name}") };
                    out.push(entry(
                        "Sync saves now",
                        &format!("Signed in{who}; upload new saves and download newer ones"),
                        SaveAction::Sync,
                    ));
                    out.push(entry("Change cloud account", "Switch server or user", SaveAction::Account));
                    out.push(entry("Sign out", "Stop syncing on this device; your saves stay", SaveAction::SignOut));
                }
                None => out.push(entry(
                    "Sign in to cloud saves",
                    "Use your Nano server to sync saves between devices",
                    SaveAction::Account,
                )),
            }
            let all: Vec<PathBuf> = self.groups.iter().flat_map(|g| g.saves.iter().map(|s| s.path.clone())).collect();
            if !all.is_empty() {
                out.push(entry(
                    "Back up all saves",
                    &format!("Copy {} save file{} to the backups folder", all.len(), plural(all.len())),
                    SaveAction::BackupAll(all),
                ));
            }
            out.push(entry("Open backups folder", "Open in file manager", SaveAction::Open(self.backups.clone())));
            return out;
        }
        let Some(group) = self.groups.get(card - 1) else { return out };
        let n = group.saves.len();
        if self.account.is_some() {
            out.push(entry(
                "Sync saves now",
                &format!("{}: upload new saves, download newer ones", group.label()),
                SaveAction::Sync,
            ));
        } else {
            out.push(entry(
                "Sign in to sync saves",
                "Use your Nano server to keep these saves in sync",
                SaveAction::Account,
            ));
        }
        let paths: Vec<PathBuf> = group.saves.iter().map(|s| s.path.clone()).collect();
        out.push(entry(
            "Back up all saves",
            &format!("{n} save file{} · {}", plural(n), human_size(group.total_size())),
            SaveAction::BackupAll(paths),
        ));
        if let Some(folder) = group.folder() {
            out.push(entry("Open saves folder", "Open in file manager", SaveAction::Open(folder)));
        }
        for save in group.saves.iter().take(MAX_SINGLE_ENTRIES) {
            out.push(entry(
                &format!("Back up {}", save.name),
                &format!("{} · changed {}", human_size(SavesUseCase::size_of(&save.path)), ago(SavesUseCase::newest(&save.path))),
                SaveAction::Backup(save.path.clone()),
            ));
        }
        out.push(entry("Open backups folder", "Open in file manager", SaveAction::Open(self.backups.clone())));
        out
    }
}

/// Helper methods on `SaveGroup` that inspect filesystem sizes and timestamps.
trait SaveGroupExt {
    fn total_size(&self) -> u64;
    fn newest(&self) -> Option<std::time::SystemTime>;
}

impl SaveGroupExt for SaveGroup {
    fn total_size(&self) -> u64 {
        self.saves.iter().map(|s| SavesUseCase::size_of(&s.path)).sum()
    }

    fn newest(&self) -> Option<std::time::SystemTime> {
        self.saves.iter().filter_map(|s| SavesUseCase::newest(&s.path)).max()
    }
}

/// One card: the cloud card at index 0, then one game card per save group.
fn save_card(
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
fn save_menu_overlay(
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

pub fn saves_view(
    state: &SavesState,
    win_w: f32,
    win_h: f32,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let cols = if win_w >= SAVES_TWO_COLUMN_W { 2 } else { 1 };
    let gap = 16.0f32;
    let avail = (win_w - 64.0).max(360.0);
    let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).clamp(360.0, 640.0);
    let count = state.card_count();
    let n_groups = state.groups.len();
    let total_saves: usize = state.groups.iter().map(|g| g.saves.len()).sum();
    let total_bytes: u64 = state.group_stats.iter().map(|(bytes, _)| *bytes).sum();
    let intro = if total_saves == 0 {
        "Saves from DuckStation, PCSX2, PPSSPP, Dolphin, and Azahar appear here automatically once you play.".to_string()
    } else {
        format!(
            "{total_saves} save file{} · {n_groups} game{} · {} total — click a card or press Options (≡) for actions",
            if total_saves == 1 { "" } else { "s" },
            if n_groups == 1 { "" } else { "s" },
            human_size(total_bytes),
        )
    };

    let grid_w = (avail).min(if cols == 2 { card_w * 2.0 + gap } else { card_w });
    let cloud_banner = {
        let focused = state.focused == 0;
        let pop = if focused { crate::ui::components::motion::focus_pop("saves", 0, 150) } else { 1.0 };
        let bg = if focused {
            crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.18 + 0.22 * (1.0 - pop))
        } else {
            c.bg_surface.clone()
        };
        let signed_in = state.account.is_some();
        let glyph = if signed_in { c.accent_secondary.clone() } else { c.text_muted.clone() };
        let (title, subtitle, pill) = match &state.account {
            Some(name) => {
                let who = if name.trim().is_empty() {
                    "Signed in".to_string()
                } else {
                    format!("Signed in as {name}")
                };
                ("Cloud Saves".to_string(), who, "Synced")
            }
            None => (
                "Cloud Saves".to_string(),
                "Sign in to keep saves in sync between devices".to_string(),
                "Sign In",
            ),
        };
        let banner_hover_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.14);
        let banner_hover_ring = crate::ui::components::buttons::alpha(&c.focus_ring, "66");
        div()
            .id(("save-card", 0usize))
            .w(px(grid_w))
            .px_5()
            .py_3()
            .rounded(px(12.))
            .cursor_pointer()
            .bg(hex(&bg))
            .border_3()
            .border_color(hex(&if focused { c.focus_ring.clone() } else { c.line() }))
            .when(focused, |d| d.shadow_lg())
            .when(!focused, move |d| d.hover(move |st| st.bg(hex(&banner_hover_bg)).border_color(hex(&banner_hover_ring))))
            .flex()
            .items_center()
            .gap_4()
            .child(
                div()
                    .w(px(48.))
                    .h(px(48.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(8.))
                    .bg(hex(&c.bg_elevated))
                    .child(icon(Icon::Cloud, 28.0, &glyph)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_size(gpui_kit::rems(20. / 16.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(hex(&c.text_primary))
                            .child(SharedString::from(title)),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(hex(&c.text_secondary))
                            .text_ellipsis()
                            .child(SharedString::from(subtitle)),
                    ),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .rounded(px(999.))
                    .bg(hex(&if signed_in { c.accent_primary.clone() } else { c.bg_elevated.clone() }))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(&if signed_in { c.bg_base.clone() } else { c.text_primary.clone() }))
                    .child(pill),
            )
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                    this.open_save_menu(0, Some(ev.position), cx);
                }),
            )
            .on_mouse_down(
                gpui_kit::MouseButton::Right,
                cx.listener(|this, ev: &gpui_kit::MouseDownEvent, _, cx| {
                    this.open_save_menu(0, Some(ev.position), cx);
                }),
            )
    };

    let row_indices: Vec<Vec<usize>> = (1..count).collect::<Vec<_>>().chunks(cols).map(|c| c.to_vec()).collect();
    let mut rows = div().w_full().flex().flex_col().gap(px(gap));
    for chunk in row_indices {
        let mut row = div().w_full().flex().gap(px(gap));
        for i in chunk {
            row = row.child(save_card(state, i, card_w, c, cx));
        }
        rows = rows.child(row);
    }

    let body = div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(cloud_banner)
        .child(
            div()
                .text_size(gpui_kit::rems(1.0))
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(intro)),
        )
        .child(
            div()
                .id("saves-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .w_full()
                .track_scroll(&crate::ui::components::motion::follow_scroll("saves", state.focused.saturating_sub(1) / cols))
                .when(total_saves == 0, |d| {
                    d.child(
                        div()
                            .w(px(grid_w))
                            .py_12()
                            .px_6()
                            .rounded(px(12.))
                            .bg(hex(&c.bg_surface))
                            .border_1()
                            .border_color(hex(&c.line()))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .child(icon(Icon::Disc, 34.0, &c.text_muted))
                            .child(
                                div()
                                    .text_size(gpui_kit::rems(18. / 16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child("No saves yet"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(hex(&c.text_muted))
                                    .child("Play a game in DuckStation, PCSX2, PPSSPP, Dolphin, or Azahar and its memory cards or save states will show up here."),
                            ),
                    )
                })
                .when(total_saves > 0, |d| d.child(rows)),
        );

    let mut root = div().relative().size_full().child(page("Saves", &state.status, body, c, cx));
    if let Some(menu) = state.menu.as_ref().filter(|m| m.card < state.card_count()) {
        root = root.child(save_menu_overlay(state, menu, win_w, win_h, c, cx));
    }
    root
}

/// Which emulator a save group belongs to: the game's own, else the kind of its first save.
fn group_emulator(group: &SaveGroup) -> &str {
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

#[cfg(test)]
mod tests {
    use super::{human_size, SaveAction, SaveGroup, SavesState, MAX_SINGLE_ENTRIES};
    use crate::domain::save::SaveItem;
    use std::path::PathBuf;

    #[test]
    fn human_size_units() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    fn other_group(n: usize) -> SaveGroup {
        let saves = (0..n)
            .map(|i| SaveItem {
                kind: "ps2-memcards",
                name: format!("save-{i}.ps2"),
                path: PathBuf::from(format!("/not/on/disk/save-{i}.ps2")),
                is_dir: false,
                game_id: None,
            })
            .collect();
        SaveGroup { game: None, saves }
    }

    #[test]
    fn cloud_card_offers_sign_in_or_account_actions() {
        let mut state = SavesState {
            backups: PathBuf::from("/data/backups"),
            ..Default::default()
        };
        let signed_out = state.menu_entries(0);
        assert_eq!(signed_out[0].label, "Sign in to cloud saves");
        assert!(matches!(signed_out[0].action, SaveAction::Account));
        assert!(signed_out.iter().any(|e| matches!(e.action, SaveAction::Open(_))));

        state.account = Some("nano".into());
        let labels: Vec<String> = state.menu_entries(0).into_iter().map(|e| e.label).collect();
        assert!(labels.iter().any(|l| l == "Sync saves now"));
        assert!(labels.iter().any(|l| l == "Change cloud account"));
        assert!(labels.iter().any(|l| l == "Sign out"));
    }

    #[test]
    fn game_card_lists_backup_actions() {
        let state = SavesState {
            backups: PathBuf::from("/data/backups"),
            groups: vec![other_group(MAX_SINGLE_ENTRIES + 3)],
            ..Default::default()
        };
        let entries = state.menu_entries(1);
        assert!(matches!(entries[0].action, SaveAction::Account));
        assert!(matches!(entries[1].action, SaveAction::BackupAll(_)));
        let per_save = entries.iter().filter(|e| matches!(e.action, SaveAction::Backup(_))).count();
        assert_eq!(per_save, MAX_SINGLE_ENTRIES);
        let all = entries.iter().find_map(|e| match &e.action {
            SaveAction::BackupAll(paths) => Some(paths.len()),
            _ => None,
        });
        assert_eq!(all, Some(MAX_SINGLE_ENTRIES + 3));
        // Out of range cards have no menu.
        assert!(state.menu_entries(9).is_empty());
    }

    #[test]
    fn grid_focus_moves_and_wraps() {
        let mut state = SavesState {
            groups: vec![other_group(1), other_group(1), other_group(1)],
            ..Default::default()
        };
        assert_eq!(state.card_count(), 4);
        state.move_focus(1, 0, 2);
        assert_eq!(state.focused, 1);
        state.move_focus(0, 1, 2);
        assert_eq!(state.focused, 3);
        state.move_focus(0, 1, 2);
        assert_eq!(state.focused, 1); // wraps back around
        state.move_focus(-1, 0, 2);
        assert_eq!(state.focused, 0);
        state.move_focus(-1, 0, 2);
        assert_eq!(state.focused, 3); // wraps backwards too
    }
}
