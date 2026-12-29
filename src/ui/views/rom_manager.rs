//! ROM Manager view: game library, import/export .nanopack, and Fix Match.
//! Console-friendly two-pane layout: D-pad Up/Down stays inside the current pane,
//! Left/Right jumps between Games and Actions, and actions always target the
//! currently highlighted game.

use crate::emulator::registry;
use crate::core::models::Game;
use crate::ui::components::buttons::{chip_tab, hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px, AnyElement};

/// Which column currently holds D-pad focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RomPane {
    #[default]
    Games,
    Actions,
}

/// What happens when a row or action is activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomManagerAction {
    AddGames,
    AddFolder,
    ImportRom,
    ExportNanopack,
    FixMatch,
    Back,
}

/// Number of action buttons beside the game list.
pub const ACTION_COUNT: usize = 6;

/// State for the ROM manager view.
#[derive(Debug, Clone)]
pub struct RomManagerState {
    pub games: Vec<Game>,
    /// Cached `(platform, count)`: every supported platform in menu order, then any others that
    /// games have. Rebuilt only when `games` changes.
    pub platform_counts: Vec<(String, usize)>,
    /// Cached indices into `games` matching `platform_filter`.
    pub filtered_indices: Vec<usize>,
    pub pane: RomPane,
    /// Highlighted game index inside `filtered_indices`.
    pub game_focused: usize,
    /// Highlighted action index (0..ACTION_COUNT) in the right pane.
    pub action_focused: usize,
    /// Optional platform filter (`None` = All).
    pub platform_filter: Option<String>,
    pub show_add_dialog: bool,
    pub status: String,
    scroll: gpui_kit::UniformListScrollHandle,
}

impl RomManagerState {
    #[allow(dead_code)]
    pub fn new(db: &rusqlite::Connection) -> Self {
        let repo = crate::infrastructure::database::SqliteGameRepository(db);
        let games = crate::application::LibraryUseCase::new(&repo)
            .load_games(None)
            .unwrap_or_default();
        Self::from_games(games)
    }

    pub fn from_games(games: Vec<Game>) -> Self {
        let mut s = Self {
            games,
            platform_counts: Vec::new(),
            filtered_indices: Vec::new(),
            pane: RomPane::Games,
            game_focused: 0,
            action_focused: 0,
            platform_filter: None,
            show_add_dialog: false,
            status: String::new(),
            scroll: gpui_kit::UniformListScrollHandle::new(),
        };
        s.rebuild_platform_counts();
        s.rebuild_filter();
        if s.filtered_indices.is_empty() {
            s.pane = RomPane::Actions;
        }
        s
    }

    fn rebuild_platform_counts(&mut self) {
        let mut counts: Vec<(String, usize)> =
            registry::EMULATORS.iter().map(|e| (e.platform.to_string(), 0)).collect();
        for g in &self.games {
            let p = g.platform.trim();
            if p.is_empty() {
                continue;
            }
            if let Some((_, c)) = counts.iter_mut().find(|(name, _)| name.eq_ignore_ascii_case(p)) {
                *c += 1;
            } else {
                counts.push((p.to_string(), 1));
            }
        }
        counts[registry::EMULATORS.len()..].sort_by(|a, b| a.0.cmp(&b.0));
        self.platform_counts = counts;
    }

    fn rebuild_filter(&mut self) {
        self.filtered_indices = match &self.platform_filter {
            None => (0..self.games.len()).collect(),
            Some(plat) => self
                .games
                .iter()
                .enumerate()
                .filter(|(_, g)| g.platform.eq_ignore_ascii_case(plat))
                .map(|(i, _)| i)
                .collect(),
        };
        let n = self.filtered_indices.len();
        if n == 0 {
            self.game_focused = 0;
            self.pane = RomPane::Actions;
        } else if self.game_focused >= n {
            self.game_focused = n - 1;
        }
    }

    /// Platforms in the filter row.
    pub fn platforms(&self) -> Vec<String> {
        self.platform_counts.iter().map(|(p, _)| p.clone()).collect()
    }

    /// The game targeted by Export / Fix Match.
    pub fn focused_game(&self) -> Option<&Game> {
        self.filtered_indices
            .get(self.game_focused)
            .and_then(|&i| self.games.get(i))
    }

    /// Move focus vertically inside the active pane without wrapping into the other pane.
    pub fn move_vertical(&mut self, delta: isize) {
        match self.pane {
            RomPane::Games => {
                let n = self.filtered_indices.len() as isize;
                if n > 0 {
                    self.game_focused = (self.game_focused as isize + delta).rem_euclid(n) as usize;
                    self.scroll
                        .scroll_to_item(self.game_focused, gpui_kit::ScrollStrategy::Nearest);
                }
            }
            RomPane::Actions => {
                let n = ACTION_COUNT as isize;
                self.action_focused = (self.action_focused as isize + delta).rem_euclid(n) as usize;
            }
        }
    }

    pub fn focus_games(&mut self) {
        if !self.filtered_indices.is_empty() {
            self.pane = RomPane::Games;
        }
    }

    pub fn focus_actions(&mut self) {
        self.pane = RomPane::Actions;
    }

    /// Cycle through `All` and each platform.
    pub fn cycle_filter(&mut self, delta: isize) {
        let mut options: Vec<Option<String>> = vec![None];
        for (p, _) in &self.platform_counts {
            options.push(Some(p.clone()));
        }
        if options.len() <= 1 {
            return;
        }
        let current = options
            .iter()
            .position(|o| match (o, &self.platform_filter) {
                (None, None) => true,
                (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
                _ => false,
            })
            .unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(options.len() as isize) as usize;
        self.platform_filter = options[next].clone();
        self.game_focused = 0;
        self.rebuild_filter();
    }

    pub fn set_filter(&mut self, filter: Option<String>) {
        self.platform_filter = filter;
        self.game_focused = 0;
        self.rebuild_filter();
    }

    pub fn set_games(&mut self, games: Vec<Game>) {
        self.games = games;
        self.rebuild_platform_counts();
        self.rebuild_filter();
    }

    #[allow(dead_code)]
    pub fn refresh_games(&mut self, db: &rusqlite::Connection) {
        let repo = crate::infrastructure::database::SqliteGameRepository(db);
        let games = crate::application::LibraryUseCase::new(&repo)
            .load_games(None)
            .unwrap_or_default();
        self.set_games(games);
    }
}

impl Default for RomManagerState {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            platform_counts: registry::EMULATORS.iter().map(|e| (e.platform.to_string(), 0)).collect(),
            filtered_indices: Vec::new(),
            pane: RomPane::Actions,
            game_focused: 0,
            action_focused: 0,
            platform_filter: None,
            show_add_dialog: false,
            status: String::new(),
            scroll: gpui_kit::UniformListScrollHandle::new(),
        }
    }
}

/// Render the ROM manager: platform pills at top, virtualized games on the left, actions on the right.
pub fn rom_manager_view(
    state: &RomManagerState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let n_games = state.filtered_indices.len();
    let target_title = state
        .focused_game()
        .map(|g| g.title.clone())
        .unwrap_or_else(|| "No game selected".into());

    // Platform filter pills (served from cached platform_counts)
    let mut pills: Vec<AnyElement> = Vec::new();
    let all_active = state.platform_filter.is_none();
    let active_pill = state
        .platform_filter
        .as_deref()
        .and_then(|f| state.platform_counts.iter().position(|(p, _)| p.eq_ignore_ascii_case(f)))
        .map_or(0, |i| i + 1);
    pills.push(
        chip_tab("rom-filter-all", "All", Some(state.games.len()),
            all_active,
            c,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.rom_manager_state.set_filter(None);
            cx.notify();
        }))
        .into_any_element(),
    );
    for (idx, (plat, count)) in state.platform_counts.iter().enumerate() {
        let active = state
            .platform_filter
            .as_deref()
            .map_or(false, |f| f.eq_ignore_ascii_case(plat));
        let p_clone = plat.clone();
        pills.push(
            chip_tab(("rom-filter", idx), registry::short_name(plat), Some(*count),
                active,
                c,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.rom_manager_state.set_filter(Some(p_clone.clone()));
                cx.notify();
            }))
            .into_any_element(),
        );
    }

    let list: AnyElement = if n_games == 0 {
        div()
            .flex_1()
            .p_6()
            .rounded(px(14.))
            .bg(hex(&c.bg_surface))
            .text_color(hex(&c.text_secondary))
            .child("No games here yet. Use Add games, or drop game files onto this window.")
            .into_any_element()
    } else {
        gpui_kit::uniform_list(
            "rom-list",
            n_games,
            cx.processor(move |this: &mut NanoShell, range: std::ops::Range<usize>, _window, cx| {
                let st = &this.rom_manager_state;
                let colors = &this.theme.colors;
                range
                    .map(|i| {
                        let game = &st.games[st.filtered_indices[i]];
                        let is_focused = st.pane == RomPane::Games && i == st.game_focused;
                        let is_target = i == st.game_focused;
                        let detail = if is_target && st.pane == RomPane::Actions {
                            format!("{}  ·  target", registry::short_name(&game.platform))
                        } else {
                            registry::short_name(&game.platform).to_string()
                        };
                        div().pb_1().child(
                            row_button(
                                "rom-manager",
                                i,
                                ("rom-game", i),
                                game.title.clone(),
                                detail,
                                is_focused,
                                colors,
                                cx,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.rom_click_game(i, cx);
                            })),
                        )
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
        .track_scroll(&state.scroll)
        .into_any_element()
    };

    let action_labels = [
        ("Add games", "choose game files"),
        ("Add folder", "scan a whole folder"),
        ("Import", "from data/import"),
        ("Export", target_title.as_str()),
        ("Fix match", "re-match all games"),
        ("Back", "return to library"),
    ];
    let actions: Vec<_> = action_labels
        .iter()
        .enumerate()
        .map(|(i, (label, hint))| {
            let is_focused = state.pane == RomPane::Actions && state.action_focused == i;
            row_button("rom-actions", i, ("rom-action", i), *label, *hint, is_focused, c, cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rom_click_action(i, cx);
                }))
        })
        .collect();

    page(
        "ROM Manager",
        &state.status,
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .id("rom-filters")
                    .w_full()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .overflow_x_scroll()
                    .track_scroll(&crate::ui::components::motion::follow_scroll("rom-filters", active_pill))
                    .children(pills),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap_6()
                    .child(list)
                    .child(
                        div()
                            .w(px(320.))
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .children(actions),
                    ),
            ),
        c,
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_row_lists_every_platform_even_without_games() {
        let expected: Vec<&str> = registry::EMULATORS.iter().map(|e| e.platform).collect();
        assert_eq!(RomManagerState::from_games(Vec::new()).platforms(), expected);
        assert_eq!(RomManagerState::default().platforms(), expected);
    }
}
