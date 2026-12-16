//! ROM Manager view: game library, import/export .nanopack, and Fix Match.
//! Controller-navigable list of registered games with import/export actions.

use crate::core::database;
use crate::core::models::Game;
use crate::rom::bundler::NanopackBundle;
use crate::rom::scanner::extract_serial;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgba, Div, FontWeight, Rgba, SharedString};

fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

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
) -> Div {
    let rows: Vec<_> = state
        .games
        .iter()
        .enumerate()
        .map(|(i, game)| {
            let focused = i == state.focused;
            let bg = if focused {
                hex(&c.focus_ring)
            } else {
                hex(&c.bg_elevated)
            };
            div()
                .w_full()
                .h(px(56.))
                .rounded(px(8.))
                .bg(bg)
                .flex()
                .items_center()
                .px_4()
                .gap_4()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(&game.title)),
                )
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(hex(&c.text_muted))
                        .child(SharedString::from(format!("{} · {}", game.platform, game.id))),
                )
        })
        .collect();

    let action_labels: Vec<(&str, RomManagerAction)> = vec![
        ("Import ROM", RomManagerAction::ImportRom),
        ("Export .nanopack", RomManagerAction::ExportNanopack),
        ("Fix Match (serial)", RomManagerAction::FixMatch),
        ("Back", RomManagerAction::Back),
    ];
    let n_actions = action_labels.len();
    let actions: Vec<_> = action_labels
        .into_iter()
        .enumerate()
        .map(|(i, (label, action))| {
            let focused = i == state.focused % n_actions;
        let bg = if focused {
            hex(&c.focus_ring)
        } else {
            hex(&c.bg_elevated)
        };
        div()
            .w_full()
            .h(px(56.))
            .rounded(px(8.))
            .bg(bg)
            .flex()
            .items_center()
            .px_4()
            .gap_4()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(hex(&c.text_primary))
                    .child(SharedString::from(label)),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(hex(&c.text_muted))
                    .child(SharedString::from(match action {
                        RomManagerAction::ImportRom => "Add a game file to the library",
                        RomManagerAction::ExportNanopack => "Export game + saves to archive",
                        RomManagerAction::FixMatch => "Re-scan ROM serial from disc",
                        RomManagerAction::Back => "Return to home",
                    })),
            )
    })
    .collect();

    let status = if state.status.is_empty() {
        vec![]
    } else {
        vec![div()
            .mt_4()
            .text_xs()
            .text_color(hex(&c.status_success))
            .child(SharedString::from(&state.status))]
    };

    let footer = div()
        .mt_auto()
        .text_xs()
        .text_color(hex(&c.text_muted))
        .child(SharedString::from(
            "D-pad: move · A/cross: select · B/circle: back",
        ));

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .p_8()
        .gap_6()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .child("ROM Manager"),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child("Registered Games"),
        )
        .child(div().flex().flex_col().gap_2().children(rows))
        .children(status)
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(hex(&c.text_primary))
                .child("Actions"),
        )
        .child(div().flex().flex_col().gap_2().children(actions))
        .child(footer)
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
