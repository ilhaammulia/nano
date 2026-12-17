//! ROM Manager view: game library, import/export .nanopack, and Fix Match.
//! Controller-navigable list of registered games with import/export actions.

use crate::core::database;
use crate::core::models::Game;
use crate::rom::bundler::NanopackBundle;
use crate::rom::scanner::extract_serial;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::{footer, screen_header, status_line};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px, AnyElement};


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

/// A single game row for the ROM manager.
#[derive(Debug, Clone)]
pub struct RomManagerRow {
    pub game: Game,
    pub action: RomManagerAction,
}

/// State for the ROM manager view.
#[derive(Debug, Clone)]
pub struct RomManagerState {
    pub games: Vec<Game>,
    pub focused: usize,
    /// Game the Export / Fix Match actions apply to.
    pub selected: usize,
    pub show_add_dialog: bool,
    pub status: String,
}

impl RomManagerState {
    pub fn new(db: &rusqlite::Connection) -> Self {
        let games = database::load_games(db, None).unwrap_or_default();
        Self {
            games,
            focused: 0,
            selected: 0,
            show_add_dialog: false,
            status: String::new(),
        }
    }

    pub fn focused_game(&self) -> Option<&Game> {
        self.games.get(self.selected)
    }

    pub fn move_focus(&mut self, delta: isize) {
        let n = self.games.len() + ACTION_COUNT;
        if n == 0 {
            return;
        }
        let new = (self.focused as isize + delta).rem_euclid(n as isize) as usize;
        self.focused = new;
    }

    pub fn refresh_games(&mut self, db: &rusqlite::Connection) {
        self.games = database::load_games(db, None).unwrap_or_default();
        if self.focused >= self.games.len() + ACTION_COUNT {
            self.focused = 0;
        }
        if self.selected >= self.games.len() {
            self.selected = self.games.len().saturating_sub(1);
        }
    }
}

impl Default for RomManagerState {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            focused: 0,
            selected: 0,
            show_add_dialog: false,
            status: String::new(),
        }
    }
}

/// Render the ROM manager view as a fullscreen panel.
/// Render the ROM manager: registered games on the left, actions on the right.
pub fn rom_manager_view(
    state: &RomManagerState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let n_games = state.games.len();
    let rows: Vec<_> = state
        .games
        .iter()
        .enumerate()
        .map(|(i, game)| {
            row_button(
                ("rom-game", i),
                game.title.clone(),
                if i == state.selected {
                    format!("{}  ·  selected", game.platform)
                } else {
                    game.platform.clone()
                },
                i == state.focused,
                c,
                cx,
            )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rom_click(i, cx);
                }))
        })
        .collect();

    let list: AnyElement = if rows.is_empty() {
        div()
            .text_color(hex(&c.text_secondary))
            .child("No games yet. Use Add Games (or drag ISO files onto this window).")
            .into_any_element()
    } else {
        div().flex().flex_col().gap_2().children(rows).into_any_element()
    };

    let action_labels = [
        ("Add Games", "pick one or many ISO files"),
        ("Add Folder", "scan a whole folder"),
        ("Import", "from data/import"),
        ("Export", "selected game"),
        ("Fix Match", "update all games"),
        ("Back", ""),
    ];
    let actions: Vec<_> = action_labels
        .iter()
        .enumerate()
        .map(|(i, (label, hint))| {
            let index = n_games + i;
            row_button(("rom-action", i), *label, *hint, state.focused == index, c, cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rom_click(index, cx);
                }))
        })
        .collect();

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .px_8()
                .pt_6()
                .child(screen_header("ROM Manager", c, cx))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .gap_8()
                        .child(
                            div()
                                .id("rom-list")
                                .flex_1()
                                .overflow_y_scroll()
                                .child(list),
                        )
                        .child(
                            div()
                                .w(px(380.))
                                .flex()
                                .flex_col()
                                .gap_2()
                                .children(actions),
                        ),
                )
                .child(status_line(&state.status, c)),
        )
        .child(footer(&[("A", "Select"), ("B", "Back"), ("↑↓", "Navigate")], c))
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
