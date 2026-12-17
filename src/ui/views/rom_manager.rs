//! ROM Manager view: game library, import/export .nanopack, and Fix Match.
//! Console-friendly two-pane layout: D-pad Up/Down stays inside the current pane,
//! Left/Right jumps between Games and Actions, and actions always target the
//! currently highlighted game.

use crate::core::database;
use crate::core::models::Game;
use crate::rom::bundler::NanopackBundle;
use crate::rom::scanner::extract_serial;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px, AnyElement, FontWeight};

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
    pub pane: RomPane,
    /// Highlighted game index inside the filtered list.
    pub game_focused: usize,
    /// Highlighted action index (0..ACTION_COUNT) in the right pane.
    pub action_focused: usize,
    /// Optional platform filter (`None` = All).
    pub platform_filter: Option<String>,
    pub show_add_dialog: bool,
    pub status: String,
}

impl RomManagerState {
    pub fn new(db: &rusqlite::Connection) -> Self {
        let games = database::load_games(db, None).unwrap_or_default();
        Self {
            games,
            pane: RomPane::Games,
            game_focused: 0,
            action_focused: 0,
            platform_filter: None,
            show_add_dialog: false,
            status: String::new(),
        }
    }

    /// Unique sorted platforms present in the library.
    pub fn platforms(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for g in &self.games {
            let p = g.platform.trim();
            if !p.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(p)) {
                out.push(p.to_string());
            }
        }
        out.sort();
        out
    }

    /// Games matching the active platform filter.
    pub fn filtered_games(&self) -> Vec<&Game> {
        match &self.platform_filter {
            None => self.games.iter().collect(),
            Some(plat) => self
                .games
                .iter()
                .filter(|g| g.platform.eq_ignore_ascii_case(plat))
                .collect(),
        }
    }

    /// The game targeted by Export / Fix Match.
    pub fn focused_game(&self) -> Option<&Game> {
        self.filtered_games().get(self.game_focused).copied()
    }

    /// Move focus vertically inside the active pane without wrapping into the other pane.
    pub fn move_vertical(&mut self, delta: isize) {
        match self.pane {
            RomPane::Games => {
                let n = self.filtered_games().len() as isize;
                if n > 0 {
                    self.game_focused = (self.game_focused as isize + delta).rem_euclid(n) as usize;
                }
            }
            RomPane::Actions => {
                let n = ACTION_COUNT as isize;
                self.action_focused = (self.action_focused as isize + delta).rem_euclid(n) as usize;
            }
        }
    }

    pub fn focus_games(&mut self) {
        if !self.filtered_games().is_empty() {
            self.pane = RomPane::Games;
        }
    }

    pub fn focus_actions(&mut self) {
        self.pane = RomPane::Actions;
    }

    /// Cycle through `All` and each detected platform.
    pub fn cycle_filter(&mut self, delta: isize) {
        let mut options: Vec<Option<String>> = vec![None];
        for p in self.platforms() {
            options.push(Some(p));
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
    }

    pub fn set_filter(&mut self, filter: Option<String>) {
        self.platform_filter = filter;
        self.game_focused = 0;
    }

    pub fn refresh_games(&mut self, db: &rusqlite::Connection) {
        self.games = database::load_games(db, None).unwrap_or_default();
        let n = self.filtered_games().len();
        if n == 0 {
            self.game_focused = 0;
            self.pane = RomPane::Actions;
        } else if self.game_focused >= n {
            self.game_focused = n - 1;
        }
    }
}

impl Default for RomManagerState {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            pane: RomPane::Actions,
            game_focused: 0,
            action_focused: 0,
            platform_filter: None,
            show_add_dialog: false,
            status: String::new(),
        }
    }
}

/// Render the ROM manager: platform pills at top, games on the left, actions on the right.
pub fn rom_manager_view(
    state: &RomManagerState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let filtered = state.filtered_games();
    let n_games = filtered.len();
    let target_title = state
        .focused_game()
        .map(|g| g.title.clone())
        .unwrap_or_else(|| "No game selected".into());

    // Platform filter pills
    let mut pills: Vec<AnyElement> = Vec::new();
    let all_active = state.platform_filter.is_none();
    pills.push(
        filter_pill(
            "rom-filter-all",
            format!("All ({})", state.games.len()),
            all_active,
            c,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.rom_manager_state.set_filter(None);
            cx.notify();
        }))
        .into_any_element(),
    );
    for (idx, plat) in state.platforms().into_iter().enumerate() {
        let count = state
            .games
            .iter()
            .filter(|g| g.platform.eq_ignore_ascii_case(&plat))
            .count();
        let active = state
            .platform_filter
            .as_deref()
            .map_or(false, |f| f.eq_ignore_ascii_case(&plat));
        let p_clone = plat.clone();
        pills.push(
            filter_pill(
                ("rom-filter", idx),
                format!("{plat} ({count})"),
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

    let rows: Vec<_> = filtered
        .iter()
        .enumerate()
        .map(|(i, game)| {
            let is_focused = state.pane == RomPane::Games && i == state.game_focused;
            let is_target = i == state.game_focused;
            let detail = if is_target && state.pane == RomPane::Actions {
                format!("{}  ·  target", game.platform)
            } else {
                game.platform.clone()
            };
            row_button(
                "rom-manager",
                i,
                ("rom-game", i),
                game.title.clone(),
                detail,
                is_focused,
                c,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.rom_click_game(i, cx);
            }))
        })
        .collect();

    let list: AnyElement = if rows.is_empty() {
        div()
            .p_6()
            .rounded(px(8.))
            .bg(hex(&c.bg_surface))
            .border_1()
            .border_color(hex(&c.line()))
            .text_color(hex(&c.text_secondary))
            .child("No games match this filter. Use Add Games or drop ISO files onto this window.")
            .into_any_element()
    } else {
        div().flex().flex_col().gap_2().children(rows).into_any_element()
    };

    let action_labels = [
        ("Add Games", "pick one or many ISO files"),
        ("Add Folder", "scan a whole folder"),
        ("Import", "from data/import"),
        ("Export", target_title.as_str()),
        ("Fix Match", "re-match all games"),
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
            .child(div().flex().items_center().gap_2().children(pills))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap_8()
                    .child(
                        div()
                            .id("rom-list")
                            .track_scroll(&crate::ui::components::motion::follow_scroll(
                                "rom-manager",
                                state.game_focused.min(n_games.saturating_sub(1)),
                            ))
                            .flex_1()
                            .overflow_y_scroll()
                            .child(list),
                    )
                    .child(
                        div()
                            .w(px(380.))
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

fn filter_pill(
    id: impl Into<gpui_kit::ElementId>,
    label: String,
    active: bool,
    c: &crate::ui::theme::SemanticColorTokens,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .px_4()
        .py_1()
        .rounded(px(999.))
        .cursor_pointer()
        .bg(hex(&if active { c.accent_primary.clone() } else { c.bg_surface.clone() }))
        .border_1()
        .border_color(hex(&if active { c.accent_primary.clone() } else { c.line() }))
        .text_sm()
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(hex(&if active { c.bg_base.clone() } else { c.text_secondary.clone() }))
        .child(label)
}

/// Fix the match for a game by re-extracting its serial from the ROM file.
pub fn fix_match(game: &mut Game, db: &rusqlite::Connection) -> Result<String, String> {
    let serial = extract_serial(&game.rom_path)
        .ok_or_else(|| "No serial found in ROM file".to_string())?;
    let old_id = game.id.clone();
    game.id = serial.clone();
    db.execute(
        "UPDATE games SET id = ?1 WHERE id = ?2",
        rusqlite::params![&serial, &old_id],
    )
    .map_err(|e| format!("DB error: {}", e))?;
    Ok(serial)
}

/// Export a game to a .nanopack archive.
pub fn export_nanopack(game: &Game, db: &rusqlite::Connection, out_path: &std::path::Path) -> Result<(), String> {
    let bundle = NanopackBundle::export(&game.id, db).map_err(|e| format!("Export error: {}", e))?;
    bundle
        .write_archive(out_path)
        .map_err(|e| format!("Write error: {}", e))
}

/// Import a .nanopack archive into the library.
pub fn import_nanopack(archive_path: &std::path::Path, db: &rusqlite::Connection, data_dir: &std::path::Path) -> Result<Game, String> {
    let bundle = NanopackBundle::import(archive_path, db, data_dir).map_err(|e| format!("Import error: {}", e))?;
    Ok(Game {
        id: bundle.manifest.game_id.clone(),
        igdb_id: None,
        title: bundle.manifest.title.clone(),
        summary: None,
        genres: Vec::new(),
        release_year: None,
        rating: None,
        platform: bundle.manifest.platform.clone(),
        rom_path: bundle.rom_path.to_string_lossy().into_owned(),
        emulator_id: bundle.manifest.emulator_id.clone(),
        cover_path: bundle.manifest.cover_path.clone(),
        backdrop_path: bundle.manifest.backdrop_path.clone(),
        is_favorite: false,
        playtime_seconds: 0,
        last_played_at: None,
    })
}
