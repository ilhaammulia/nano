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

    /// Card title: the game's name, or "Other saves" when unmatched.
    pub fn title(&self) -> String {
        match &self.game {
            Some(game) => game.title.clone(),
            None => "Other saves".to_string(),
        }
    }

    /// "God of War II (PS2)" or a plain label for unmatched saves.
    pub fn label(&self) -> String {
        match &self.game {
            Some(game) => format!("{} ({})", game.title, game.platform),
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
            if digits == 5 {
                let prefix: String = bytes[i..i + 4]
                    .iter()
                    .map(|b| (b.to_ascii_lowercase()) as char)
                    .collect();
                let num = &text[digits_start..j];
                return Some(format!("{prefix}{num}"));
            }
        }
        i += 1;
    }
    None
}

/// Whether a save name matches a game's disc serial / id or title.
pub fn matches_game(save_name: &str, game: &Game) -> bool {
    let id = norm(&game.id);
    if id.is_empty() {
        return false;
    }
    // Exact serial match takes priority; if the game has a serial, don't let
    // loose substring/title checks cross-match another game's save.
    if let Some(id_serial) = extract_serial_norm(&game.id) {
        return extract_serial_norm(save_name).as_deref() == Some(id_serial.as_str());
    }
    let s = norm(save_name);
    if s == id {
        return true;
    }
    let title = norm(&game.title);
    !title.is_empty() && s == title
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
