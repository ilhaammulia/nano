//! Adding games: single files, many files, folders, archives (.zip/.7z) and
//! .nanopack bundles. Disc images are copied into `data/roms/<platform>/` so the
//! library folder holds them. Archives are unpacked to a temp folder first, and that
//! folder is removed once its discs are copied.

use crate::core::database;
use crate::core::models::Game;
use crate::rom::bundler::NanopackBundle;
use crate::rom::disc::{platform_of_serial, DiscInfo};
use crate::rom::scanner::{identify_disc, read_playstation_disc, serial_from_filename};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Disc images Nano registers directly. A `.bin` is only registered when no cue sheet owns it.
pub const DISC_EXTENSIONS: [&str; 16] = [
    "iso", "cso", "chd", "pbp", "cue", "bin", "3ds", "cci", "cxi", "cia", "3dsx", "rvz", "gcm", "gcz", "wbfs", "apk",
];
/// Nintendo 3DS game files (Azahar). They are single files, so no disc scan is needed.
pub const N3DS_EXTENSIONS: [&str; 5] = ["3ds", "cci", "cxi", "cia", "3dsx"];
/// Nintendo GameCube / Wii disc image formats (Dolphin).
pub const GC_EXTENSIONS: [&str; 4] = ["rvz", "gcm", "gcz", "wbfs"];
/// Android apps (Tinydroid).
pub const ANDROID_EXTENSIONS: [&str; 1] = ["apk"];
/// Archives whose disc images are unpacked and imported.
pub const ARCHIVE_EXTENSIONS: [&str; 2] = ["zip", "7z"];
/// Nano's own bundle format (a zip with manifest, ROM, saves and art).
pub const BUNDLE_EXTENSIONS: [&str; 1] = ["nanopack"];
/// Every file type the file picker offers and the importer accepts.
pub const ROM_EXTENSIONS: [&str; 19] = [
    "iso", "cso", "chd", "pbp", "cue", "bin", "3ds", "cci", "cxi", "cia", "3dsx", "rvz", "gcm", "gcz", "wbfs", "apk",
    "zip", "7z", "nanopack",
];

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
            s.push_str(&format!(", {} duplicate(s) skipped", self.already_present));
        }
        if !self.failed.is_empty() {
            s.push_str(&format!(", {} failed ({})", self.failed.len(), self.failed[0]));
        }
        s
    }
}

fn has_ext(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

fn is_supported(path: &Path) -> bool {
    has_ext(path, &ROM_EXTENSIONS)
}

fn is_disc(path: &Path) -> bool {
    has_ext(path, &DISC_EXTENSIONS)
}

fn is_archive(path: &Path) -> bool {
    has_ext(path, &ARCHIVE_EXTENSIONS)
}

fn is_bundle(path: &Path) -> bool {
    has_ext(path, &BUNDLE_EXTENSIONS)
}

fn file_name_of(path: &Path) -> String {
    path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()
}

/// Expand files and folders (recursively) into the files that pass `accept`.
fn collect_files(paths: &[PathBuf], accept: fn(&Path) -> bool) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize, accept: fn(&Path) -> bool) {
        if depth > 8 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out, depth + 1, accept);
            } else if accept(&p) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out, 0, accept);
        } else if accept(p) {
            out.push(p.clone());
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Track files a cue sheet names, resolved next to the cue. Reads `FILE "x.bin" BINARY` lines.
pub(crate) fn cue_tracks(cue: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(cue) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let dir = cue.parent().unwrap_or(Path::new(".")).to_path_buf();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            if !line.get(..5)?.eq_ignore_ascii_case("FILE ") {
                return None;
            }
            let rest = line[5..].trim();
            let name = if let Some(quoted) = rest.strip_prefix('"') {
                quoted[..quoted.find('"')?].to_string()
            } else {
                rest.split_whitespace().next()?.to_string()
            };
            Some(dir.join(name))
        })
        .collect()
}

/// Same file, compared the way Windows does (case-insensitive name in the same folder).
fn same_file(a: &Path, b: &Path) -> bool {
    a.parent() == b.parent() && file_name_of(a).eq_ignore_ascii_case(&file_name_of(b))
}

/// Cue sheets beside a BIN that name it.
fn owning_cues(bin: &Path) -> Vec<PathBuf> {
    let dir = bin.parent().unwrap_or(Path::new(".")).to_path_buf();
    let Ok(entries) = std::fs::read_dir(&dir) else { return Vec::new() };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| has_ext(p, &["cue"]) && cue_tracks(p).iter().any(|t| same_file(t, bin)))
        .collect()
}

/// Expand picks into importable disc images. A BIN that a cue sheet names is left to the
/// cue (it is copied along with it). A BIN picked alone goes to its cue sheet when one exists.
pub fn collect_rom_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let found = collect_files(paths, is_disc);
    let claimed: Vec<PathBuf> = found
        .iter()
        .filter(|p| has_ext(p, &["cue"]))
        .flat_map(|cue| cue_tracks(cue))
        .collect();
    let mut out: Vec<PathBuf> = Vec::new();
    for p in found {
        if has_ext(&p, &["bin"]) {
            if claimed.iter().any(|t| same_file(t, &p)) {
                continue;
            }
            if let Some(cue) = owning_cues(&p).into_iter().next() {
                out.push(cue);
                continue;
            }
        }
        out.push(p);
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
pub(crate) fn title_from_path(path: &Path) -> String {
    let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let cleaned = stem.replace('_', " ").replace('.', " ");
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() { "Unknown Game".into() } else { cleaned }
}

/// The emulator that runs a platform's games.
fn emulator_for(platform: &str) -> &'static str {
    match platform {
        "PSP" => "ppsspp",
        "3DS" => "azahar",
        "PS1" => "duckstation",
        "GC" => "dolphin",
        "Android" => "tinydroid",
        _ => "pcsx2",
    }
}

/// When a PS1 or PS2 disc says it belongs to another platform than the game's, store what the
/// disc says. The file stays where it is. Returns whether the game changed.
pub fn correct_platform(game: &mut Game, conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    match platform_on_disc(game) {
        Some(platform) => store_platform(game, platform, conn),
        None => Ok(false),
    }
}

/// The platform the disc names, when it is not the one the game is stored under.
pub fn platform_on_disc(game: &Game) -> Option<&'static str> {
    if !matches!(game.platform.as_str(), "PS1" | "PS2" | "PSP") {
        return None;
    }
    let info = read_playstation_disc(Path::new(&game.rom_path))?;
    (info.platform != game.platform).then_some(info.platform)
}

/// Store a game under another platform, with the emulator that runs it.
pub fn store_platform(game: &mut Game, platform: &str, conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    let emulator = emulator_for(platform);
    let changed = database::update_platform(conn, &game.id, platform, emulator)? > 0;
    if changed {
        game.platform = platform.to_string();
        game.emulator_id = emulator.to_string();
    }
    Ok(changed)
}

/// Guess the platform when the disc itself does not say.
fn guess_platform(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let hint = path.to_string_lossy().to_ascii_lowercase();
    if GC_EXTENSIONS.iter().any(|x| *x == ext) || hint.contains("gamecube") || hint.contains("dolphin") {
        return "GC";
    }
    if ext == "cso" || ext == "pbp" || hint.contains("psp") {
        return "PSP";
    }
    if hint.contains("ps1") || hint.contains("psx") || hint.contains("playstation 1") || hint.contains("duckstation") {
        return "PS1";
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

/// Copy a file into the Nano library folder and return the copy's path.
/// A file already there with the same size is reused; a different file with the
/// same name gets a short hash added to its name, so nothing is overwritten.
fn copy_into_library(source: &Path, dest_dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dest_dir)?;
    let file_name = source
        .file_name()
        .map(|f| f.to_os_string())
        .unwrap_or_else(|| "game.rom".into());
    let mut dest = dest_dir.join(&file_name);
    let src_len = std::fs::metadata(source)?.len();
    if dest.exists() {
        if std::fs::metadata(&dest)?.len() == src_len {
            return Ok(dest);
        }
        let path = Path::new(&file_name);
        let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        dest = dest_dir.join(format!("{stem}-{}{ext}", short_hash(&source.to_string_lossy())));
    }
    // Write through a temporary file in the same folder and rename only after
    // the whole copy succeeds. A failed copy never leaves a half-written game
    // under its final name.
    let temp_name = format!(
        ".{}.{}.{}.part",
        dest.file_name().map(|f| f.to_string_lossy()).unwrap_or_default(),
        short_hash(&source.to_string_lossy()),
        std::process::id()
    );
    let temp = dest_dir.join(temp_name);
    if let Err(e) = std::fs::copy(source, &temp) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&temp, &dest) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok(dest)
}

/// Unpack an archive into `dest`. Zip keeps only disc images (and their BIN tracks);
/// 7z is unpacked whole and filtered afterwards.
fn extract_archive(archive: &Path, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| format!("could not unpack: {e}"))?;
    if has_ext(archive, &["7z"]) {
        return sevenz_rust::decompress_file(archive, dest).map_err(|e| format!("could not unpack: {e}"));
    }
    let file = std::fs::File::open(archive).map_err(|e| format!("could not open: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("not a valid zip: {e}"))?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("could not unpack: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        // enclosed_name rejects paths that try to escape the folder.
        let Some(rel) = entry.enclosed_name() else { continue };
        if !is_disc(&rel) {
            continue;
        }
        let out = dest.join(&rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("could not unpack: {e}"))?;
        }
        let mut f = std::fs::File::create(&out).map_err(|e| format!("could not unpack: {e}"))?;
        std::io::copy(&mut entry, &mut f).map_err(|e| format!("could not unpack: {e}"))?;
    }
    Ok(())
}

/// Peek disc filenames inside a `.zip` archive without extracting anything.
/// Returns `Ok(disc_names)` for valid zips, or `Err(())` if the archive cannot be opened/parsed.
fn zip_disc_filenames(archive: &Path) -> Result<Vec<String>, ()> {
    let file = std::fs::File::open(archive).map_err(|_| ())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| ())?;
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let Ok(entry) = zip.by_index(i) else { continue };
        if entry.is_dir() {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else { continue };
        if is_disc(&rel) {
            names.push(file_name_of(&rel));
        }
    }
    Ok(names)
}

/// Register every game file in `paths` (files or folders). Safe to call with one file.
#[allow(dead_code)]
pub fn add_games(paths: &[PathBuf], conn: &rusqlite::Connection, data_dir: &Path) -> AddReport {
    add_games_with(paths, conn, data_dir, |_, _, _| {})
}

/// Copy one disc image (or cue sheet with its tracks) into the library and queue it for
/// batch DB insertion. Duplicate detection runs in two fast stages:
/// 1. Normalized `rom_path` / filename check against `lookup` (before hashing or copying).
/// 2. Streamed `md5` hash check against `lookup.md5s` (before copying or network lookups).
fn import_disc(
    file: &Path,
    lookup: &mut database::ImportLookup,
    pending: &mut Vec<(Game, Option<String>)>,
    data_dir: &Path,
    report: &mut AddReport,
) {
    let name = file_name_of(file);
    // Stage 1: instant normalized path / filename check before any hashing or copying.
    if lookup.has_path_or_filename(file) {
        report.already_present += 1;
        return;
    }

    // Stage 2: streamed MD5 hash check before copying, bundling, or metadata fetches.
    let rom_md5 = crate::rom::md5::md5_file(file).ok();
    if let Some(ref md5_hex) = rom_md5 {
        if lookup.has_md5(md5_hex) {
            report.already_present += 1;
            return;
        }
    }

    let is_3ds = has_ext(file, &N3DS_EXTENSIONS);
    let is_gc = has_ext(file, &GC_EXTENSIONS);
    let is_android = has_ext(file, &ANDROID_EXTENSIONS);
    let identified = if is_3ds || is_gc || is_android { None } else { identify_disc(file) };
    let (serial, platform) = match identified {
        Some(DiscInfo { serial, platform }) => (serial.or_else(|| serial_from_filename(file)), platform),
        None if is_3ds => (None, "3DS"),
        None if is_gc => (None, "GC"),
        None if is_android => (None, "Android"),
        None => {
            let serial = serial_from_filename(file);
            let known = serial.as_deref().and_then(platform_of_serial);
            let platform = known.unwrap_or_else(|| guess_platform(file));
            (serial, platform)
        }
    };
    // Copy the game into data/roms/<platform>/ so the library folder holds it.
    let dest_dir = data_dir.join("roms").join(platform);
    let planned = dest_dir.join(&name);
    if lookup.has_path_or_filename(&planned) {
        report.already_present += 1;
        return;
    }
    // A cue sheet brings its BIN tracks along. Check they all exist before copying anything.
    let tracks = if has_ext(file, &["cue"]) { cue_tracks(file) } else { Vec::new() };
    if let Some(missing) = tracks.iter().find(|t| !t.is_file()) {
        report.failed.push(format!("{name}: missing track file {}", file_name_of(missing)));
        return;
    }
    let rom_path = match copy_into_library(file, &dest_dir) {
        Ok(dest) => dest.to_string_lossy().to_string(),
        Err(e) => {
            report.failed.push(format!("{name}: could not copy into library: {e}"));
            return;
        }
    };
    for track in &tracks {
        if let Err(e) = copy_into_library(track, &dest_dir) {
            report.failed.push(format!("{name}: could not copy track {}: {e}", file_name_of(track)));
            return;
        }
    }
    let mut id = serial.unwrap_or_else(|| format!("FILE-{}", short_hash(&rom_path)));
    if lookup.ids.contains(&id) {
        // Same serial from a second copy (other region or dump): keep both.
        id = format!("{id}-{}", short_hash(&rom_path));
    }
    let emulator_id = emulator_for(platform);
    let game = Game {
        id: id.clone(),
        igdb_id: None,
        title: title_from_path(file),
        summary: None,
        genres: Vec::new(),
        release_year: None,
        rating: None,
        platform: platform.to_string(),
        rom_path: rom_path.clone(),
        emulator_id: emulator_id.to_string(),
        cover_path: None,
        backdrop_path: None,
        is_favorite: false,
        playtime_seconds: 0,
        last_played_at: None,
    };
    // Update the in-memory lookup sets right away so duplicates within the same batch are skipped.
    lookup.record(&id, &rom_path, rom_md5.as_deref());
    pending.push((game, rom_md5));
}

/// Unpack an archive into a temp folder under data/, import the discs inside, then remove it.
/// For `.zip` archives, entry filenames are checked before extraction to skip already-imported archives.
fn import_archive(
    archive: &Path,
    lookup: &mut database::ImportLookup,
    pending: &mut Vec<(Game, Option<String>)>,
    data_dir: &Path,
    report: &mut AddReport,
) {
    let name = file_name_of(archive);
    if has_ext(archive, &["zip"]) {
        if let Ok(entries) = zip_disc_filenames(archive) {
            if !entries.is_empty() && entries.iter().all(|f| lookup.has_filename(f)) {
                report.already_present += entries.len();
                return;
            }
        }
    }
    let import_root = data_dir.join("import-tmp");
    // Named by the archive path, so a repeat import reuses the same temp folder name.
    let work = import_root.join(short_hash(&archive.to_string_lossy()));
    let _ = std::fs::remove_dir_all(&work);
    if let Err(e) = extract_archive(archive, &work) {
        report.failed.push(format!("{name}: {e}"));
    } else {
        let discs = collect_rom_files(std::slice::from_ref(&work));
        if discs.is_empty() {
            report.failed.push(format!("{name}: no game images inside"));
        }
        for disc in &discs {
            import_disc(disc, lookup, pending, data_dir, report);
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir(&import_root);
}

/// Import a .nanopack bundle through the bundle reader, checking duplicates before extracting.
fn import_bundle(
    bundle_path: &Path,
    conn: &rusqlite::Connection,
    lookup: &mut database::ImportLookup,
    data_dir: &Path,
    report: &mut AddReport,
) {
    if let Ok((manifest, rom_filename)) = NanopackBundle::peek_manifest(bundle_path) {
        let dup_name = rom_filename.as_deref().map(|f| lookup.has_filename(f)).unwrap_or(false);
        if dup_name || lookup.ids.contains(&manifest.game_id) {
            report.already_present += 1;
            return;
        }
    }
    match NanopackBundle::import(bundle_path, conn, data_dir) {
        Ok(bundle) => {
            let rom_str = bundle.rom_path.to_string_lossy().into_owned();
            let md5_hex = crate::rom::md5::md5_file(&bundle.rom_path).ok();
            lookup.record(&bundle.manifest.game_id, &rom_str, md5_hex.as_deref());
            report.added += 1;
            report.added_ids.push(bundle.manifest.game_id.clone());
        }
        Err(e) => report.failed.push(format!("{}: {e}", file_name_of(bundle_path))),
    }
}

/// Run one picked item so that an unexpected error only marks that item as failed.
/// The rest of the batch keeps going and its progress keeps moving.
fn import_step(report: &mut AddReport, label: &str, op: impl FnOnce(&mut AddReport)) {
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| op(report)));
    if outcome.is_err() {
        report.failed.push(format!("{label}: could not be added (unexpected error)"));
    }
}

/// Like [`add_games`], and calls `progress(done, total, current_file)` as it goes.
/// Loads existing path, filename, and MD5 lookup sets up front for early duplicate detection,
/// and commits all newly imported rows in a single SQLite transaction.
pub fn add_games_with(
    paths: &[PathBuf],
    conn: &rusqlite::Connection,
    data_dir: &Path,
    progress: impl Fn(usize, usize, &str),
) -> AddReport {
    let mut report = AddReport::default();
    for p in paths {
        if p.is_file() && !is_supported(p) {
            report.failed.push(format!("{}: not a supported game file", file_name_of(p)));
        }
    }
    let discs = collect_rom_files(paths);
    let archives = collect_files(paths, is_archive);
    let bundles = collect_files(paths, is_bundle);
    let total = discs.len() + archives.len() + bundles.len();
    if total == 0 {
        report.failed.push(format!("no game files found ({})", ROM_EXTENSIONS.join(", ")));
        return report;
    }
    if let Err(e) = database::ensure_emulators(conn, &crate::emulator::registry::default_profiles()) {
        report.failed.push(format!("database: {e}"));
        return report;
    }
    let mut lookup = match database::ImportLookup::load(conn) {
        Ok(l) => l,
        Err(e) => {
            report.failed.push(format!("database: {e}"));
            return report;
        }
    };
    let mut pending_inserts: Vec<(Game, Option<String>)> = Vec::new();
    progress(0, total, "");
    let mut done = 0;
    for disc in &discs {
        let name = file_name_of(disc);
        progress(done, total, &name);
        import_step(&mut report, &name, |report| {
            import_disc(disc, &mut lookup, &mut pending_inserts, data_dir, report);
        });
        done += 1;
    }
    for archive in &archives {
        let name = file_name_of(archive);
        progress(done, total, &name);
        import_step(&mut report, &name, |report| {
            import_archive(archive, &mut lookup, &mut pending_inserts, data_dir, report);
        });
        done += 1;
    }
    for bundle in &bundles {
        let name = file_name_of(bundle);
        progress(done, total, &name);
        import_step(&mut report, &name, |report| {
            import_bundle(bundle, conn, &mut lookup, data_dir, report);
        });
        done += 1;
    }
    if !pending_inserts.is_empty() {
        match database::insert_games_batch(conn, &pending_inserts) {
            Ok((added_ids, failed)) => {
                report.added += added_ids.len();
                report.added_ids.extend(added_ids);
                for (title, err) in failed {
                    report.failed.push(format!("{title}: {err}"));
                }
            }
            Err(e) => report.failed.push(format!("database transaction: {e}")),
        }
    }
    let _ = std::fs::remove_dir(data_dir.join("import-tmp"));
    report
}

/// Total size on disk of a game's files, in bytes. A disc image counts itself; a
/// `.cue` sheet counts its referenced tracks, or every disc-like file beside it when the
/// track list cannot be read. Returns `None` when the path no longer exists.
pub fn rom_size_bytes(rom_path: &str) -> Option<u64> {
    let path = Path::new(rom_path);
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        let mut total = meta.len();
        if has_ext(path, &["cue"]) {
            let tracks = cue_tracks(path);
            if tracks.is_empty() {
                let dir = path.parent().unwrap_or_else(|| Path::new("."));
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for e in entries.flatten() {
                        let p = e.path();
                        if p != path && has_ext(&p, &["bin", "img", "wav", "raw"]) {
                            if let Ok(m) = e.metadata() {
                                total += m.len();
                            }
                        }
                    }
                }
            } else {
                for t in tracks {
                    if t != path {
                        if let Ok(m) = std::fs::metadata(&t) {
                            total += m.len();
                        }
                    }
                }
            }
        }
        Some(total)
    } else if meta.is_dir() {
        let mut total = 0u64;
        let mut stack = vec![path.to_path_buf()];
        while let Some(dir) = stack.pop() {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if let Ok(m) = e.metadata() {
                        total += m.len();
                    }
                }
            }
        }
        Some(total)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rom_size_sums_cue_tracks() {
        let dir = std::env::temp_dir().join(format!("nano-size-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cue = dir.join("Size.cue");
        let bin = dir.join("Size.bin");
        std::fs::write(&cue, "FILE \"Size.bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n").unwrap();
        std::fs::write(&bin, vec![0u8; 4096]).unwrap();
        let total = rom_size_bytes(cue.to_str().unwrap()).unwrap();
        assert_eq!(total, 4096 + std::fs::metadata(&cue).unwrap().len());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(rom_size_bytes("/definitely/not/here.iso").is_none());
    }

    use super::*;

    #[test]
    fn title_is_cleaned() {
        assert_eq!(title_from_path(Path::new("/x/God_of_War_(USA).iso")), "God of War (USA)");
    }

    #[test]
    fn rom_extensions_match_case_insensitively() {
        assert!(is_supported(Path::new("a.ISO")));
        assert!(is_supported(Path::new("a.nanopack")));
        assert!(!is_supported(Path::new("a.txt")));
    }

    #[test]
    fn cue_tracks_parse_quoted_and_plain_names() {
        let dir = std::env::temp_dir().join(format!("nano-cue-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cue = dir.join("Game.cue");
        std::fs::write(
            &cue,
            "FILE \"Game (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\nfile track2.bin BINARY\r\n",
        )
        .unwrap();
        let tracks = cue_tracks(&cue);
        assert_eq!(tracks, vec![dir.join("Game (Track 1).bin"), dir.join("track2.bin")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod copy_tests {
    use super::*;

    #[test]
    fn copies_into_library_and_never_overwrites() {
        let root = std::env::temp_dir().join(format!("nano-copy-test-{}", std::process::id()));
        let src_dir = root.join("src");
        let lib_dir = root.join("lib");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("Game.iso");
        std::fs::write(&src, b"first").unwrap();

        let dest = copy_into_library(&src, &lib_dir).unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"first");
        assert_eq!(dest, lib_dir.join("Game.iso"));

        // Same name and size: reuse the existing copy.
        assert_eq!(copy_into_library(&src, &lib_dir).unwrap(), dest);

        // Same name, different content: keep the old copy, write the new one beside it.
        let other_dir = root.join("other");
        std::fs::create_dir_all(&other_dir).unwrap();
        let other = other_dir.join("Game.iso");
        std::fs::write(&other, b"different size").unwrap();
        let second = copy_into_library(&other, &lib_dir).unwrap();
        assert_ne!(second, dest);
        assert_eq!(std::fs::read(&dest).unwrap(), b"first");
        assert_eq!(std::fs::read(&second).unwrap(), b"different size");

        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod import_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn imports_3ds_files_as_azahar_games() {
        let root = std::env::temp_dir().join(format!("nano-3ds-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let picks = root.join("picks");
        std::fs::create_dir_all(&picks).unwrap();
        std::fs::write(picks.join("Zelda.3ds"), b"zelda-rom").unwrap();
        std::fs::write(picks.join("Mario.CIA"), b"mario-rom").unwrap();
        let conn = database::open(":memory:").unwrap();
        let report = add_games_with(&[picks], &conn, &root.join("data"), |_, _, _| {});
        assert_eq!(report.added, 2, "failed: {:?}", report.failed);
        let games = database::load_games(&conn, None).unwrap();
        assert!(games.iter().all(|g| g.platform == "3DS" && g.emulator_id == "azahar"));
        assert!(root.join("data/roms/3DS/Zelda.3ds").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn ps1_discs_are_recognized_without_a_hint_in_their_name() {
        use crate::rom::disc::tests::{iso, raw};
        let root = std::env::temp_dir().join(format!("nano-disc1-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let picks = root.join("picks");
        std::fs::create_dir_all(&picks).unwrap();
        let cnf = |line: &str| iso("SYSTEM.CNF;1", line.as_bytes());
        std::fs::write(picks.join("Racer.cue"), "FILE \"Racer (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\nFILE \"Racer (Track 2).bin\" BINARY\n").unwrap();
        std::fs::write(picks.join("Racer (Track 1).bin"), raw(&cnf("BOOT = cdrom:\\SCUS_941.63;1"), 2352, 24)).unwrap();
        std::fs::write(picks.join("Racer (Track 2).bin"), b"music").unwrap();
        std::fs::write(picks.join("Lone.bin"), raw(&cnf("BOOT = cdrom:\\SLES_029.65;1"), 2352, 24)).unwrap();
        // The disc wins over a misleading name, in both directions.
        std::fs::write(picks.join("Small PS2.iso"), cnf("BOOT = cdrom:\\SLUS_005.94;1")).unwrap();
        std::fs::write(picks.join("Like PSX.iso"), cnf("BOOT2 = cdrom0:\\SLUS_203.12;1")).unwrap();
        // Unreadable, but the serial in the name tells.
        std::fs::write(picks.join("Odd [SLPS-00700].chd"), b"unreadable one").unwrap();
        std::fs::write(picks.join("Odd [SLPS-25050].chd"), b"unreadable two").unwrap();

        let conn = database::open(":memory:").unwrap();
        let report = add_games_with(&[picks], &conn, &root.join("data"), |_, _, _| {});
        assert_eq!(report.added, 6, "failed: {:?}", report.failed);
        let mut games: Vec<_> = database::load_games(&conn, None)
            .unwrap()
            .into_iter()
            .map(|g| (g.id, g.platform, g.emulator_id))
            .collect();
        games.sort();
        let row = |id: &str, platform: &str, emulator: &str| (id.to_string(), platform.to_string(), emulator.to_string());
        assert_eq!(
            games,
            vec![
                row("SCUS-94163", "PS1", "duckstation"),
                row("SLES-02965", "PS1", "duckstation"),
                row("SLPS-00700", "PS1", "duckstation"),
                row("SLPS-25050", "PS2", "pcsx2"),
                row("SLUS-00594", "PS1", "duckstation"),
                row("SLUS-20312", "PS2", "pcsx2"),
            ]
        );
        assert!(root.join("data/roms/PS1/Racer (Track 2).bin").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn games_stored_under_the_wrong_console_are_corrected_in_place() {
        use crate::rom::disc::tests::iso;
        let root = std::env::temp_dir().join(format!("nano-repair-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let picks = root.join("picks");
        std::fs::create_dir_all(&picks).unwrap();
        std::fs::write(picks.join("One.iso"), iso("SYSTEM.CNF;1", b"BOOT = cdrom:\\SLUS_005.94;1")).unwrap();
        std::fs::write(picks.join("Two.iso"), iso("SYSTEM.CNF;1", b"BOOT2 = cdrom0:\\SLUS_203.12;1")).unwrap();
        std::fs::write(picks.join("Unknown PS2.chd"), b"unreadable").unwrap();
        let conn = database::open(":memory:").unwrap();
        assert_eq!(add_games_with(&[picks], &conn, &root.join("data"), |_, _, _| {}).added, 3);
        // What older versions stored.
        conn.execute("UPDATE games SET platform = 'PS2', emulator_id = 'pcsx2', playtime_seconds = 90", []).unwrap();

        let mut changed = Vec::new();
        for mut game in database::load_games(&conn, None).unwrap() {
            let path = game.rom_path.clone();
            if correct_platform(&mut game, &conn).unwrap() {
                changed.push(game.id.clone());
            }
            assert_eq!(game.rom_path, path);
        }
        assert_eq!(changed, vec!["SLUS-00594".to_string()]);
        let ps1 = database::load_games(&conn, Some("PS1")).unwrap();
        assert_eq!(ps1.len(), 1);
        assert_eq!((ps1[0].emulator_id.as_str(), ps1[0].playtime_seconds), ("duckstation", 90));
        assert!(Path::new(&ps1[0].rom_path).is_file());
        assert_eq!(database::load_games(&conn, Some("PS2")).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn imports_apk_files_as_tinydroid_games() {
        let root = std::env::temp_dir().join(format!("nano-apk-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let picks = root.join("picks");
        std::fs::create_dir_all(&picks).unwrap();
        // Names that hint at another console must not win over the file type.
        std::fs::write(picks.join("Puzzle_PSP.apk"), b"puzzle-app").unwrap();
        std::fs::write(picks.join("SLUS-20312.APK"), b"other-app").unwrap();
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(picks.join("pack.zip")).unwrap());
            zip.start_file("Zipped.apk", zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(b"zipped-app").unwrap();
            zip.finish().unwrap();
        }
        let conn = database::open(":memory:").unwrap();
        let report = add_games_with(&[picks], &conn, &root.join("data"), |_, _, _| {});
        assert_eq!(report.added, 3, "failed: {:?}", report.failed);
        let games = database::load_games(&conn, Some("Android")).unwrap();
        assert_eq!(games.len(), 3);
        assert!(games.iter().all(|g| g.emulator_id == "tinydroid"));
        assert!(games.iter().any(|g| g.title == "Puzzle PSP"));
        assert!(root.join("data/roms/Android/Zipped.apk").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn imports_cue_with_tracks_zip_contents_and_reports_unsupported_picks() {
        let root = std::env::temp_dir().join(format!("nano-import-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let picks = root.join("picks");
        let data = root.join("data");
        std::fs::create_dir_all(&picks).unwrap();

        // A cue sheet with its BIN track: only the cue should be registered.
        std::fs::write(picks.join("Game.cue"), "FILE \"Game (Track 1).bin\" BINARY\n").unwrap();
        std::fs::write(picks.join("Game (Track 1).bin"), b"track").unwrap();
        // A plain ISO.
        std::fs::write(picks.join("Other.iso"), b"iso").unwrap();
        // A zip holding one ISO and a text file.
        let zip_path = picks.join("pack.zip");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("Inner.iso", opts).unwrap();
            zip.write_all(b"inner").unwrap();
            zip.start_file("readme.txt", opts).unwrap();
            zip.write_all(b"text").unwrap();
            zip.finish().unwrap();
        }
        // A file type Nano cannot read, picked directly.
        let junk = root.join("notes.doc");
        std::fs::write(&junk, b"doc").unwrap();

        let conn = database::open(":memory:").unwrap();
        let report = add_games_with(&[picks.clone(), junk], &conn, &data, |_, _, _| {});
        assert_eq!(report.added, 3, "failed: {:?}", report.failed);
        assert!(report.failed.iter().any(|f| f.contains("notes.doc: not a supported game file")));
        assert!(data.join("roms").join("PS2").join("Game (Track 1).bin").is_file()
            || data.join("roms").join("PSP").join("Game (Track 1).bin").is_file());
        assert!(!data.join("import-tmp").exists());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_copies_and_bad_archives_do_not_stop_other_games_or_progress() {
        let root = std::env::temp_dir().join(format!("nano-batch-failure-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let picks = root.join("picks");
        let data = root.join("data");
        std::fs::create_dir_all(&picks).unwrap();
        std::fs::create_dir_all(data.join("roms")).unwrap();

        // A plain file where the PS2 library folder should be makes that copy fail.
        std::fs::write(data.join("roms").join("PS2"), b"blocked").unwrap();
        std::fs::write(picks.join("Broken PS2.chd"), b"fake chd").unwrap();
        std::fs::write(picks.join("Good PSP.iso"), b"fake iso").unwrap();
        std::fs::write(picks.join("Corrupt.zip"), b"this is not a zip").unwrap();

        let conn = database::open(":memory:").unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(usize, usize, String)>::new()));
        let report = add_games_with(std::slice::from_ref(&picks), &conn, &data, {
            let seen = seen.clone();
            move |done, total, name| {
                seen.lock().unwrap().push((done, total, name.to_string()));
            }
        });

        assert_eq!(report.added, 1, "failed: {:?}", report.failed);
        assert_eq!(report.failed.len(), 2, "failed: {:?}", report.failed);
        assert!(report.failed.iter().any(|f| f.contains("Broken PS2.chd")));
        assert!(report.failed.iter().any(|f| f.contains("Corrupt.zip")));

        let calls = seen.lock().unwrap();
        assert_eq!(calls.first().map(|c| c.1), Some(3));
        let names: Vec<&str> = calls.iter().map(|c| c.2.as_str()).collect();
        assert_eq!(names, vec!["", "Broken PS2.chd", "Good PSP.iso", "Corrupt.zip"]);
        let done_counts: Vec<usize> = calls.iter().map(|c| c.0).collect();
        assert_eq!(done_counts, vec![0, 0, 1, 2]);

        // The good game still arrived, and no partial copy was left beside it.
        assert!(data.join("roms").join("PSP").join("Good PSP.iso").is_file());
        let psp_files: Vec<String> = std::fs::read_dir(data.join("roms").join("PSP"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(psp_files, vec!["Good PSP.iso".to_string()]);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn one_panicking_item_is_reported_and_the_batch_keeps_going() {
        let mut report = AddReport::default();
        import_step(&mut report, "Bad.iso", |_| panic!("simulated parser failure"));
        import_step(&mut report, "Good.iso", |report| report.added += 1);
        assert_eq!(report.added, 1);
        assert_eq!(report.failed.len(), 1);
        assert!(report.failed[0].contains("Bad.iso"));
    }

    #[test]
    fn early_duplicate_detection_skips_path_filename_md5_and_zip() {
        let root = std::env::temp_dir().join(format!("nano-dedup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let picks1 = root.join("picks1");
        let picks2 = root.join("picks2");
        let data = root.join("data");
        std::fs::create_dir_all(&picks1).unwrap();
        std::fs::create_dir_all(&picks2).unwrap();

        let conn = database::open(":memory:").unwrap();

        // First import: two distinct games.
        std::fs::write(picks1.join("Alpha.iso"), b"unique-alpha-bytes").unwrap();
        std::fs::write(picks1.join("AlphaCopySameBatch.iso"), b"unique-alpha-bytes").unwrap();
        std::fs::write(picks1.join("Beta.3ds"), b"unique-beta-bytes").unwrap();
        let r1 = add_games_with(&[picks1.clone()], &conn, &data, |_, _, _| {});
        assert_eq!(r1.added, 2, "failed: {:?}", r1.failed);
        assert_eq!(r1.already_present, 1, "same-batch MD5 duplicate should be skipped");
        assert!(r1.summary().contains("1 duplicate(s) skipped"));

        // Second import: same path, same filename (different bytes), same MD5 (different filename),
        // and a zip containing an already-imported filename.
        std::fs::write(picks2.join("ALPHA.ISO"), b"different-bytes-same-name").unwrap();
        std::fs::write(picks2.join("RenamedBeta.3ds"), b"unique-beta-bytes").unwrap();
        let dup_zip = picks2.join("dup.zip");
        {
            let mut zip = zip::ZipWriter::new(std::fs::File::create(&dup_zip).unwrap());
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("Alpha.iso", opts).unwrap();
            zip.write_all(b"zipped-alpha").unwrap();
            zip.finish().unwrap();
        }
        let r2 = add_games_with(
            &[picks1.join("Alpha.iso"), picks2.join("ALPHA.ISO"), picks2.join("RenamedBeta.3ds"), dup_zip],
            &conn,
            &data,
            |_, _, _| {},
        );
        assert_eq!(r2.added, 0);
        assert!(r2.added_ids.is_empty(), "duplicates must not trigger metadata fetches");
        assert_eq!(r2.already_present, 4);
        assert!(r2.summary().contains("4 duplicate(s) skipped"));
        assert!(!data.join("roms/3DS/RenamedBeta.3ds").exists(), "MD5 duplicate should not be copied");

        let _ = std::fs::remove_dir_all(&root);
    }
}
