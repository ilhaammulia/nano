//! Saves: memory cards, save data and save states of the console emulators.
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
use gpui_kit::{div, px, FontWeight, SharedString};
use super::saves_cards::{save_card, save_menu_overlay};
use std::path::PathBuf;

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
    /// Cached `(total_size, newest)` per group in `groups`, computed in `scan()`.
    pub group_stats: Vec<(u64, Option<std::time::SystemTime>)>,
    /// `Some(username)` when signed in to a Nano server (the name may be empty).
    pub account: Option<String>,
    pub backups: PathBuf,
    pub menu: Option<SaveMenu>,
    /// True until the first scan of the save folders has finished.
    pub loading: bool,
}

/// Result of `SavesState::scan`.
pub struct SavesScan {
    groups: Vec<SaveGroup>,
    stats: Vec<(u64, Option<std::time::SystemTime>)>,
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
            Some(g) => g.title(),
            None => String::new(),
        }
    }

    /// Read the save folders and group what is there per game. Touches the disk, so run
    /// it off the UI thread and hand the result to `apply_scan`.
    pub fn scan(games: &[crate::core::models::Game]) -> SavesScan {
        let groups = SavesUseCase::scan_groups(games);
        let stats = groups.iter().map(|g| (g.total_size(), g.newest())).collect();
        SavesScan { groups, stats }
    }

    /// Show the result of a finished scan, keeping focus and the open popup valid.
    pub fn apply_scan(&mut self, scan: SavesScan) {
        self.groups = scan.groups;
        self.group_stats = scan.stats;
        self.loading = false;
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
pub(super) trait SaveGroupExt {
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

pub fn saves_view(
    state: &SavesState,
    win_w: f32,
    text_scale: f32,
    win_h: f32,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let cols = if win_w >= SAVES_TWO_COLUMN_W { 2 } else { 1 };
    let gap = 16.0f32;
    let avail = (win_w - 64.0 * text_scale).max(360.0);
    let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).clamp(360.0, if cols == 1 { avail } else { 640.0 });
    let count = state.card_count();
    let n_groups = state.groups.len();
    let total_saves: usize = state.groups.iter().map(|g| g.saves.len()).sum();
    let total_bytes: u64 = state.group_stats.iter().map(|(bytes, _)| *bytes).sum();
    let intro = if total_saves == 0 && state.loading {
        "Looking for save files...".to_string()
    } else if total_saves == 0 {
        format!("Saves from {} appear here automatically once you play.", crate::emulator::registry::save_emulators_text("and"))
    } else {
        format!(
            "{total_saves} save file{} · {n_groups} game{} · {} in total. Select a card to back up or restore.",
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
                ("Cloud saves".to_string(), who, "Synced")
            }
            None => (
                "Cloud saves".to_string(),
                "Sign in to keep saves in sync between devices".to_string(),
                "Sign in",
            ),
        };
        let banner_hover_bg = c.bg_elevated.clone();
        let clear = crate::ui::components::buttons::alpha(&c.bg_base, "00");
        div()
            .id(("save-card", 0usize))
            .w(px(grid_w))
            .px_5()
            .py_3()
            .rounded(px(12.))
            .cursor_pointer()
            .bg(hex(&bg))
            .border_2()
            .border_color(hex(if focused { &c.focus_ring } else { &clear }))
            .when(!focused, move |d| d.hover(move |st| st.bg(hex(&banner_hover_bg))))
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
                    .rounded(px(12.))
                    .bg(hex(&c.soft()))
                    .child(icon(Icon::Cloud, 24.0, &glyph)),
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
                            .text_size(gpui_kit::rems(16. / 16.))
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
                    .rounded(px(8.))
                    .bg(hex(&if signed_in {
                        crate::ui::components::buttons::alpha(&c.status_success, "24")
                    } else {
                        c.soft_hover()
                    }))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(&if signed_in { c.status_success.clone() } else { c.text_primary.clone() }))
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
                .text_size(gpui_kit::rems(14. / 16.))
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
                .when(total_saves == 0 && !state.loading, |d| {
                    d.child(
                        div()
                            .w(px(grid_w))
                            .py_12()
                            .px_6()
                            .rounded(px(14.))
                            .bg(hex(&c.bg_surface))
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
                                    .text_center()
                                    .text_color(hex(&c.text_muted))
                                    .child(SharedString::from(format!(
                                        "Play a game in {} and its memory cards or save states will show up here. Android apps keep their data in data/android.",
                                        crate::emulator::registry::save_emulators_text("or"),
                                    ))),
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
