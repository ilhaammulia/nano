//! Pure domain types and matching helpers for emulator saves.

use crate::domain::models::Game;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A save Nano can back up or sync.
#[derive(Debug, Clone)]
pub struct SaveItem {
    pub kind: &'static str,
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    /// Game id this save belongs to, if matched.
    pub game_id: Option<String>,
}

/// One game plus its saves, or "Other saves" for unmatched saves.
#[derive(Debug, Clone)]
pub struct SaveGroup {
    pub game: Option<Game>,
    pub saves: Vec<SaveItem>,
}

impl SaveGroup {
    /// Folder holding the group's saves, used by "Open saves folder".
    pub fn folder(&self) -> Option<PathBuf> {
        self.saves.first().and_then(|s| s.path.parent().map(Path::to_path_buf))
    }

    /// Card title: the game's name, an extracted disc serial for unmatched per-game saves,
    /// or "Other saves" when nothing identifies the game.
    pub fn title(&self) -> String {
        match &self.game {
            Some(game) => game.title.clone(),
            None => self
                .saves
                .first()
                .filter(|s| s.kind != "ps2-memcards")
                .and_then(|s| extract_serial_norm(&s.name))
                .map(|s| s.to_uppercase())
                .unwrap_or_else(|| "Other saves".to_string()),
        }
    }

    /// "God of War II (PS2)" or a plain label for unmatched saves.
    pub fn label(&self) -> String {
        match &self.game {
            Some(game) => format!("{} ({})", game.title, crate::emulator::registry::short_name(&game.platform)),
            None => "Other saves".to_string(),
        }
    }
}

pub fn norm(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '-' && *c != '_' && *c != ' ')
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Extract a disc/game serial like `SLUS-20312` or `ULUS10041` (normalized) if present.
/// The serial is 4 letters plus 5 digits; PSP/PS2 save folder names often glue another
/// numeric suffix right after it (e.g. `ULUS103200013000`), so take the first 5 digits.
pub(crate) fn extract_serial_norm(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 8 < bytes.len() {
        let prefix_ok = bytes[i..i + 4].iter().all(|b| b.is_ascii_alphabetic());
        if prefix_ok {
            let mut j = i + 4;
            if j < bytes.len() && (bytes[j] == b'-' || bytes[j] == b'_') {
                j += 1;
            }
            let digits_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let digits = j - digits_start;
            if digits >= 5 {
                let prefix: String = bytes[i..i + 4]
                    .iter()
                    .map(|b| (b.to_ascii_lowercase()) as char)
                    .collect();
                let num = &text[digits_start..digits_start + 5];
                return Some(format!("{prefix}{num}"));
            }
        }
        i += 1;
    }
    None
}

/// The disc serial of a game, normalised. Ids are normally the serial, but a game added
/// without one carries `FILE-<hash>`, and a duplicate dump `<serial>-<hash>`; fall back to
/// the serial in the ROM file name so its saves still match.
pub(crate) fn game_serial(game: &Game) -> Option<String> {
    if !game.id.to_ascii_uppercase().starts_with("FILE-") {
        if let Some(serial) = extract_serial_norm(&game.id) {
            return Some(serial);
        }
    }
    let file = std::path::Path::new(&game.rom_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    extract_serial_norm(&file)
}

/// Whether a save name matches a game's disc serial / id / ROM file name / title.
pub fn matches_game(save_name: &str, game: &Game) -> bool {
    // Exact serial match takes priority; if the game has a serial, don't let
    // loose substring/title checks cross-match another game's save.
    if let Some(serial) = game_serial(game) {
        return extract_serial_norm(save_name).as_deref() == Some(serial.as_str());
    }
    let s = norm(save_name);
    if s.is_empty() {
        return false;
    }
    let id = norm(&game.id);
    let title = norm(&game.title);
    let stem = std::path::Path::new(&game.rom_path)
        .file_stem()
        .map(|n| norm(&n.to_string_lossy()))
        .unwrap_or_default();
    s == id || (!title.is_empty() && s == title) || (!stem.is_empty() && s == stem)
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KB * KB * KB {
        format!("{:.1} GB", b / (KB * KB * KB))
    } else if b >= KB * KB {
        format!("{:.1} MB", b / (KB * KB))
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn ago(t: Option<SystemTime>) -> String {
    let Some(t) = t else {
        return "unknown date".into();
    };
    let secs = SystemTime::now()
        .duration_since(t)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86399 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86400),
    }
}

#[cfg(test)]
mod match_tests {
    use super::*;

    fn game(id: &str, title: &str, rom: &str) -> Game {
        Game {
            id: id.into(),
            igdb_id: None,
            title: title.into(),
            summary: None,
            genres: vec![],
            release_year: None,
            rating: None,
            platform: "PSP".into(),
            rom_path: rom.into(),
            emulator_id: "ppsspp".into(),
            cover_path: None,
            backdrop_path: None,
            is_favorite: false,
            playtime_seconds: 0,
            last_played_at: None,
        }
    }

    #[test]
    fn serial_id_matches_save_with_suffix() {
        let g = game("ULUS-10041", "Crisis Core", "/r/crisis.iso");
        assert!(matches_game("ULUS10041DATA00", &g));
        assert!(!matches_game("ULUS10042DATA00", &g));
    }

    #[test]
    fn serial_id_matches_save_with_numeric_suffix() {
        let g = game("ULUS-10320", "PSP Game", "/r/psp.iso");
        assert_eq!(extract_serial_norm("ULUS103200013000").as_deref(), Some("ulus10320"));
        assert!(matches_game("ULUS103200013000", &g));
        assert!(!matches_game("ULUS103210013000", &g));
    }

    #[test]
    fn hashed_duplicate_id_still_matches_serial() {
        let g = game("ULUS-10041-a1b2c3d4", "Crisis Core", "/r/crisis.iso");
        assert!(matches_game("ULUS10041DATA00", &g));
    }

    #[test]
    fn file_id_falls_back_to_rom_name_serial() {
        let g = game("FILE-12345abc", "Crisis Core", "/r/ULUS10041 - Crisis Core.iso");
        assert!(matches_game("ULUS10041DATA00", &g));
        assert!(!matches_game("ULUS99999DATA00", &g));
    }

    #[test]
    fn file_id_without_serial_matches_title_or_rom_stem() {
        let g = game("FILE-ffff0000", "Some Game", "/r/some_game.iso");
        assert!(matches_game("Some Game", &g));
        assert!(matches_game("some-game", &g));
        assert!(!matches_game("Other", &g));
    }
}
