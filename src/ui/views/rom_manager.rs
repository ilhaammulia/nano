//! ROM Manager view: game library, import/export .nanopack, and Fix Match.
//! Controller-navigable list of registered games with import/export actions.

use crate::core::database;
use crate::core::models::Game;
use crate::rom::bundler::NanopackBundle;
use crate::rom::scanner::extract_serial;
use crate::ui::components::buttons::{hex, nano_button};
use crate::ui::NanoShell;
use gpui_kit::component::label::Label;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::div;


/// What happens when a row or action is activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RomManagerAction {
    ImportRom,
    ExportNanopack,
    FixMatch,
    Back,
}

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
    pub show_add_dialog: bool,
    pub status: String,
}

impl RomManagerState {
    pub fn new(db: &rusqlite::Connection) -> Self {
        let games = database::load_games(db, None).unwrap_or_default();
        Self {
            games,
            focused: 0,
            show_add_dialog: false,
            status: String::new(),
        }
    }

    pub fn focused_game(&self) -> Option<&Game> {
        self.games.get(self.focused)
    }

    pub fn move_focus(&mut self, delta: isize) {
        let n = self.games.len() + 4;
        if n == 0 {
            return;
        }
        let new = (self.focused as isize + delta).rem_euclid(n as isize) as usize;
        self.focused = new;
    }

    pub fn refresh_games(&mut self, db: &rusqlite::Connection) {
        self.games = database::load_games(db, None).unwrap_or_default();
        if self.focused >= self.games.len() {
            self.focused = self.games.len().saturating_sub(1);
        }
    }
}

impl Default for RomManagerState {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            focused: 0,
            show_add_dialog: false,
            status: String::new(),
        }
    }
}

/// Render the ROM manager view as a fullscreen panel.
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
            let label = format!("{}  ·  {}  ·  {}", game.title, game.platform, game.id);
            nano_button(("rom-game", i), label, i == state.focused, c, cx)
                .w_full()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rom_click(i, cx);
                }))
        })
        .collect();

    let action_labels = [
        ("Import ROM", "Add a game file to the library"),
        ("Export .nanopack", "Export game + saves to archive"),
        ("Fix Match (serial)", "Re-scan ROM serial from disc"),
        ("Back", "Return to home"),
    ];
    let actions: Vec<_> = action_labels
        .iter()
        .enumerate()
        .map(|(i, (label, hint))| {
            let index = n_games + i;
            nano_button(("rom-action", i), format!("{}  ·  {}", label, hint), state.focused == index, c, cx)
                .w_full()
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
        .p_8()
        .gap_4()
        .child(Label::new("ROM Manager"))
        .child(Label::new("Registered Games"))
        .child(div().flex().flex_col().gap_2().children(rows))
        .child(Label::new(state.status.clone()))
        .child(Label::new("Actions"))
        .child(div().flex().flex_col().gap_2().children(actions))
}

/// Fix the match for a game by re-extracting its serial from the ROM file.
pub fn fix_match(game: &mut Game, db: &rusqlite::Connection) -> Result<String, String> {
    let serial = extract_serial(&game.rom_path)
        .ok_or_else(|| "No serial found in ROM file".to_string())?;
    game.id = serial.clone();
    db.execute(
        "UPDATE games SET id = ?1 WHERE id = ?2",
        rusqlite::params![&serial, &game.id],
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
pub fn import_nanopack(archive_path: &std::path::Path, db: &rusqlite::Connection) -> Result<Game, String> {
    let bundle = NanopackBundle::import(archive_path, db).map_err(|e| format!("Import error: {}", e))?;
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
