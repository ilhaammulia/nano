//! Adding games: single files, many files, or whole folders (batch).
//! Games are registered in place, nothing is copied, so adding is instant even
//! for multi-GB images.

use crate::core::database;
use crate::core::models::Game;
use crate::rom::scanner::{identify_disc, serial_from_filename};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// File types Nano can register.
pub const ROM_EXTENSIONS: [&str; 5] = ["iso", "cso", "chd", "pbp", "cue"];

/// What the progress panel shows while a long job runs. Shared between the worker thread
/// and the UI, which polls it every frame.
#[derive(Debug, Clone, Default)]
pub struct ProgressState {
    pub active: bool,
    pub title: String,
    pub done: usize,
    /// 0 while the total is still unknown.
    pub total: usize,
    pub detail: String,
}

/// Outcome of a batch add.
#[derive(Debug, Default, Clone)]
pub struct AddReport {
    pub added: usize,
    /// Ids of the newly added games (used to fetch their metadata).
    pub added_ids: Vec<String>,
    pub already_present: usize,
    pub failed: Vec<String>,
}

impl AddReport {
    pub fn summary(&self) -> String {
        let mut s = format!("Added {} game(s)", self.added);
        if self.already_present > 0 {
            s.push_str(&format!(", {} already in library", self.already_present));
        }
        if !self.failed.is_empty() {
            s.push_str(&format!(", {} failed ({})", self.failed.len(), self.failed[0]));
        }
        s
    }
}

fn is_rom(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| ROM_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

/// Expand files and folders (recursively) into the list of ROM files.
pub fn collect_rom_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
        if depth > 8 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out, depth + 1);
            } else if is_rom(&p) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out, 0);
        } else if is_rom(p) {
            out.push(p.clone());
        }
    }
    out.sort();
    out.dedup();
    out
}

fn short_hash(s: &str) -> String {
    let digest = Sha256::digest(s.as_bytes());
    digest.iter().take(5).map(|b| format!("{b:02X}")).collect()
}

/// Make a readable title from a file name: "God_of_War_(USA).iso" -> "God of War (USA)".
fn title_from_path(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let cleaned = stem.replace('_', " ").replace('.', " ");
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() { "Unknown Game".into() } else { cleaned }
}

/// Guess the platform when the disc itself does not say.
fn guess_platform(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let hint = path.to_string_lossy().to_ascii_lowercase();
    if ext == "cso" || ext == "pbp" || hint.contains("psp") {
        return "PSP";
    }
    if hint.contains("ps2") || hint.contains("playstation 2") {
        return "PS2";
    }
    // UMD discs top out near 1.8 GB; bigger images are DVD based.
    match std::fs::metadata(path).map(|m| m.len()) {
        Ok(len) if len < 1_800_000_000 && ext == "iso" => "PSP",
        _ => "PS2",
    }
}

/// Register every ROM in `paths` (files or folders). Safe to call with one file.
#[allow(dead_code)]
pub fn add_games(paths: &[PathBuf], conn: &rusqlite::Connection) -> AddReport {
    add_games_with(paths, conn, |_, _, _| {})
}

/// Like [`add_games`], and calls `progress(done, total, current_file)` as it goes.
pub fn add_games_with(
    paths: &[PathBuf],
    conn: &rusqlite::Connection,
    progress: impl Fn(usize, usize, &str),
) -> AddReport {
    let mut report = AddReport::default();
    let files = collect_rom_files(paths);
    if files.is_empty() {
        report.failed.push("no .iso/.cso/.chd/.pbp files found".into());
        return report;
    }
    if let Err(e) = database::ensure_emulators(conn) {
        report.failed.push(format!("database: {e}"));
        return report;
    }
    let total = files.len();
    progress(0, total, "");
    for (n, file) in files.into_iter().enumerate() {
        let name = file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        progress(n, total, &name);
        let rom_path = file.to_string_lossy().to_string();
        if database::rom_exists(conn, &rom_path) {
            report.already_present += 1;
            continue;
        }
        let (serial, platform) = match identify_disc(&file) {
            Some((serial, platform)) => (Some(serial), platform),
            None => {
                let serial = serial_from_filename(&file);
                let platform = match serial.as_deref() {
                    Some(s) if s.starts_with("UL") || s.starts_with("UC") || s.starts_with("NP") => "PSP",
                    Some(s) if s.starts_with("SL") || s.starts_with("SC") || s.starts_with("PB") => "PS2",
                    _ => guess_platform(&file),
                };
                (serial, platform)
            }
        };
        let mut id = serial.unwrap_or_else(|| format!("FILE-{}", short_hash(&rom_path)));
        if database::id_exists(conn, &id) {
            // Same serial from a second copy (other region or dump): keep both.
            id = format!("{id}-{}", short_hash(&rom_path));
        }
        let emulator_id = if platform == "PSP" { "ppsspp" } else { "pcsx2" };
        let game = Game {
            id,
            igdb_id: None,
            title: title_from_path(&file),
            summary: None,
            genres: Vec::new(),
            release_year: None,
            rating: None,
            platform: platform.to_string(),
            rom_path,
            emulator_id: emulator_id.to_string(),
            cover_path: None,
            backdrop_path: None,
            is_favorite: false,
            playtime_seconds: 0,
            last_played_at: None,
        };
        match database::insert_game(conn, &game) {
            Ok(()) => {
                report.added += 1;
                report.added_ids.push(game.id.clone());
            }
            Err(e) => report.failed.push(format!("{}: {e}", game.title)),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_is_cleaned() {
        assert_eq!(title_from_path(Path::new("/x/God_of_War_(USA).iso")), "God of War (USA)");
    }

    #[test]
    fn rom_extensions_match_case_insensitively() {
        assert!(is_rom(Path::new("a.ISO")));
        assert!(!is_rom(Path::new("a.txt")));
    }
}
