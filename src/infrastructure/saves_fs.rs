//! Filesystem adapter for discovering, backing up, and opening emulator saves.

use crate::domain::models::Game;
use crate::domain::save::{matches_game, SaveGroup, SaveItem};
use crate::emulator::installer;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Folder next to the emulator exe, or the emulator's own per-user folder as a fallback.
fn pick_dir(portable: Option<PathBuf>, fallbacks: Vec<PathBuf>) -> Option<PathBuf> {
    if let Some(p) = portable.filter(|p| p.is_dir()) {
        return Some(p);
    }
    fallbacks.into_iter().find(|p| p.is_dir())
}

fn pcsx2_dir(sub: &str) -> Option<PathBuf> {
    let exe_dir = installer::installed_exe("pcsx2").and_then(|e| e.parent().map(Path::to_path_buf));
    let h = home();
    let mut fb = Vec::new();
    if let Some(h) = &h {
        fb.push(h.join("Documents").join("PCSX2").join(sub));
        fb.push(h.join(".config").join("PCSX2").join(sub));
        fb.push(h.join("Library/Application Support/PCSX2").join(sub));
    }
    pick_dir(exe_dir.map(|d| d.join(sub)), fb)
}

fn duckstation_dir(sub: &str) -> Option<PathBuf> {
    let exe_dir = installer::installed_exe("duckstation").and_then(|e| e.parent().map(Path::to_path_buf));
    let h = home();
    let mut fb = Vec::new();
    if let Some(h) = &h {
        fb.push(h.join("AppData").join("Local").join("DuckStation").join(sub));
        fb.push(h.join("Documents").join("DuckStation").join(sub));
        fb.push(h.join(".local").join("share").join("duckstation").join(sub));
        fb.push(h.join(".var/app/org.duckstation.DuckStation/data/duckstation").join(sub));
        fb.push(h.join("Library/Application Support/DuckStation").join(sub));
    }
    pick_dir(exe_dir.map(|d| d.join(sub)), fb)
}

fn dolphin_dir(sub: &str) -> Option<PathBuf> {
    let exe_dir = installer::installed_exe("dolphin").and_then(|e| e.parent().map(Path::to_path_buf));
    let h = home();
    let mut fb = Vec::new();
    if let Some(h) = &h {
        fb.push(h.join("AppData").join("Roaming").join("Dolphin Emulator").join(sub));
        fb.push(h.join("Documents").join("Dolphin Emulator").join(sub));
        fb.push(h.join(".local").join("share").join("dolphin-emu").join(sub));
        fb.push(h.join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu").join(sub));
        fb.push(h.join("Library/Application Support/Dolphin").join(sub));
    }
    pick_dir(exe_dir.map(|d| d.join("User").join(sub)), fb)
}

fn ppsspp_root() -> Option<PathBuf> {
    let exe_dir = installer::installed_exe("ppsspp").and_then(|e| e.parent().map(Path::to_path_buf));
    let mut candidates = Vec::new();
    if let Some(d) = exe_dir {
        candidates.push(d.join("memstick"));
        candidates.push(d);
    }
    if let Some(h) = home() {
        candidates.push(h.join("Documents").join("PPSSPP").join("memstick"));
        candidates.push(h.join("Documents").join("PPSSPP"));
        candidates.push(h.join(".config").join("ppsspp"));
        candidates.push(h.join(".local").join("share").join("ppsspp"));
        candidates.push(h.join(".var/app/org.ppsspp.PPSSPP/config/ppsspp"));
        candidates.push(h.join("Library/Application Support/PPSSPP"));
    }
    // Prefer a directory that actually contains a `PSP` folder over an empty parent folder.
    if let Some(p) = candidates.iter().find(|p| p.join("PSP").is_dir()) {
        return Some(p.clone());
    }
    candidates.into_iter().find(|p| p.is_dir())
}

/// Azahar's user folder: `user/` beside the program (portable), else the per-user folder.
/// Folders left by Citra (which Azahar continues) are used when Azahar has none yet.
fn citra_root() -> Option<PathBuf> {
    let exe_dir = installer::installed_exe("azahar").and_then(|e| e.parent().map(Path::to_path_buf));
    let h = home();
    let mut fb = Vec::new();
    if let Some(h) = &h {
        fb.push(h.join("AppData").join("Roaming").join("Azahar"));
        fb.push(h.join(".local").join("share").join("azahar-emu"));
        fb.push(h.join("Library/Application Support/Azahar"));
        fb.push(h.join("AppData").join("Roaming").join("Citra"));
        fb.push(h.join(".local").join("share").join("citra-emu"));
        fb.push(h.join("Library/Application Support/Citra"));
    }
    pick_dir(exe_dir.map(|d| d.join("user")), fb)
}

/// Where a 3DS game's save folders live: `sdmc/Nintendo 3DS/<id0>/<id1>/title/00040000`.
/// The two id folders are random-looking; take the first pair that holds titles.
fn citra_title_dir(root: &Path) -> Option<PathBuf> {
    let base = root.join("sdmc").join("Nintendo 3DS");
    for id0 in fs::read_dir(&base).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
        for id1 in fs::read_dir(&id0).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            let t = id1.join("title").join("00040000");
            if t.is_dir() {
                return Some(t);
            }
        }
    }
    None
}

pub fn size_of(p: &Path) -> u64 {
    match fs::metadata(p) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() => fs::read_dir(p)
            .map(|rd| rd.flatten().map(|e| size_of(&e.path())).sum())
            .unwrap_or(0),
        _ => 0,
    }
}

pub fn newest(p: &Path) -> Option<SystemTime> {
    let own = fs::metadata(p).and_then(|m| m.modified()).ok();
    if p.is_dir() {
        let inner = fs::read_dir(p)
            .ok()?
            .flatten()
            .filter_map(|e| newest(&e.path()))
            .max();
        return inner.or(own).max(own);
    }
    own
}

/// Cheap "did any save change" fingerprint: number of saves and the newest change time.
pub fn stamp() -> (usize, Option<SystemTime>) {
    let all = items();
    (all.len(), all.iter().filter_map(|i| newest(&i.path)).max())
}

/// Existing save directories across all supported emulators, for OS file watching.
pub fn watch_dirs() -> Vec<PathBuf> {
    groups().into_iter().filter_map(|g| g.dir).collect()
}

/// Entries of `dir` (files or folders) whose name passes `keep`, newest first.
fn entries(dir: &Path, keep: impl Fn(&Path) -> bool) -> Vec<(PathBuf, Option<SystemTime>)> {
    let mut v: Vec<_> = fs::read_dir(dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| keep(p)).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let t = newest(&p);
            (p, t)
        })
        .collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(100);
    v
}

fn ext_is(p: &Path, exts: &[&str]) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))
        .unwrap_or(false)
}

/// One kind of save: where it lives and which entries in that folder count.
struct Group {
    kind: &'static str,
    dir: Option<PathBuf>,
    keep: fn(&Path) -> bool,
}

fn groups() -> Vec<Group> {
    let psp = ppsspp_root();
    let citra = citra_root();
    vec![
        Group {
            kind: "ps1-memcards",
            dir: duckstation_dir("memcards"),
            keep: |p| p.is_file() && ext_is(p, &["mcd", "mcr", "bin"]),
        },
        Group {
            kind: "ps1-states",
            dir: duckstation_dir("savestates"),
            keep: |p| ext_is(p, &["sav"]),
        },
        Group {
            kind: "ps2-memcards",
            dir: pcsx2_dir("memcards"),
            keep: |p| p.is_dir() || ext_is(p, &["ps2", "mc2"]),
        },
        Group {
            kind: "ps2-states",
            dir: pcsx2_dir("sstates"),
            keep: |p| ext_is(p, &["p2s"]),
        },
        Group {
            kind: "psp-saves",
            dir: psp.as_ref().map(|r| r.join("PSP").join("SAVEDATA")),
            keep: |p| p.is_dir(),
        },
        Group {
            kind: "psp-states",
            dir: psp.as_ref().map(|r| r.join("PSP").join("PPSSPP_STATE")),
            keep: |p| ext_is(p, &["ppst"]),
        },
        Group {
            kind: "gc-memcards",
            dir: dolphin_dir("GC"),
            keep: |p| p.is_dir() || ext_is(p, &["raw", "gcp", "gci"]),
        },
        Group {
            kind: "gc-states",
            dir: dolphin_dir("StateSaves"),
            keep: |p| ext_is(p, &["sav", "s01", "s02", "s03", "s04", "s05", "s06", "s07", "s08", "s09", "s10"]),
        },
        Group {
            kind: "3ds-saves",
            dir: citra.as_ref().and_then(|r| citra_title_dir(r)),
            keep: |p| p.is_dir(),
        },
        Group {
            kind: "3ds-states",
            dir: citra.as_ref().map(|r| r.join("states")),
            keep: |p| ext_is(p, &["cst"]),
        },
    ]
}

/// Every save found on this computer, optionally matched to games.
pub fn items() -> Vec<SaveItem> {
    let mut out = Vec::new();
    for g in groups() {
        let Some(d) = &g.dir else { continue };
        for (p, _) in entries(d, g.keep) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            out.push(SaveItem {
                kind: g.kind,
                name,
                is_dir: p.is_dir(),
                path: p,
                game_id: None,
            });
        }
    }
    out
}

/// Where a downloaded save of `kind` should go on this computer. None when the emulator
/// that owns it is not installed.
pub fn target_dir(kind: &str) -> Option<PathBuf> {
    let g = groups().into_iter().find(|g| g.kind == kind)?;
    if let Some(d) = g.dir {
        return Some(d);
    }
    let (id, sub): (&str, PathBuf) = match kind {
        "ps1-memcards" => ("duckstation", PathBuf::from("memcards")),
        "ps1-states" => ("duckstation", PathBuf::from("savestates")),
        "ps2-memcards" => ("pcsx2", PathBuf::from("memcards")),
        "ps2-states" => ("pcsx2", PathBuf::from("sstates")),
        "psp-saves" => ("ppsspp", PathBuf::from("memstick/PSP/SAVEDATA")),
        "psp-states" => ("ppsspp", PathBuf::from("memstick/PSP/PPSSPP_STATE")),
        "gc-memcards" => ("dolphin", PathBuf::from("User/GC")),
        "gc-states" => ("dolphin", PathBuf::from("User/StateSaves")),
        "3ds-saves" => (
            "azahar",
            PathBuf::from("user/sdmc/Nintendo 3DS/00000000000000000000000000000000/00000000000000000000000000000000/title/00040000"),
        ),
        "3ds-states" => ("azahar", PathBuf::from("user/states")),
        _ => return None,
    };
    let exe_dir = installer::installed_exe(id)?.parent()?.to_path_buf();
    Some(exe_dir.join(sub))
}

/// Whether a save item should be bundled together with other items of the same kind
/// (currently PCSX2 memory cards `.ps2` / `.mc2`).
pub fn is_combined_ps2_memcard(item: &SaveItem) -> bool {
    item.kind == "ps2-memcards" && !item.is_dir && ext_is(&item.path, &["ps2", "mc2"])
}

/// Every save Nano can find, grouped per game. Games without saves are left out;
/// combined PCSX2 `.ps2` memory cards form one shared group; every save that matches
/// no registered game forms one trailing group with `game: None`.
pub fn scan_groups(games: &[Game]) -> Vec<SaveGroup> {
    let mut all_items: Vec<SaveItem> = Vec::new();
    for g in &groups() {
        let Some(d) = &g.dir else { continue };
        for (p, _) in entries(d, g.keep) {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let mut item = SaveItem {
                kind: g.kind,
                name,
                is_dir: p.is_dir(),
                path: p,
                game_id: None,
            };
            if is_combined_ps2_memcard(&item) {
                item.game_id = Some("pcsx2-shared".to_string());
                all_items.push(item);
                continue;
            }
            let save_serial = crate::domain::save::extract_serial_norm(&item.name);
            let serial_candidates: Vec<&Game> = save_serial
                .as_ref()
                .map(|serial| {
                    games
                        .iter()
                        .filter(|g| crate::domain::save::game_serial(g).as_ref() == Some(serial))
                        .collect()
                })
                .unwrap_or_default();
            let candidates = if serial_candidates.is_empty() {
                games.iter().collect::<Vec<_>>()
            } else {
                serial_candidates
            };
            for game in candidates {
                if matches_game(&item.name, game) {
                    item.game_id = Some(game.id.clone());
                    break;
                }
            }
            all_items.push(item);
        }
    }

    let mut out: Vec<SaveGroup> = Vec::new();
    let mut matched = vec![false; all_items.len()];
    for game in games {
        let mut saves = Vec::new();
        for (i, item) in all_items.iter().enumerate() {
            if item.game_id.as_deref() == Some(game.id.as_str()) {
                matched[i] = true;
                saves.push(item.clone());
            }
        }
        if !saves.is_empty() {
            out.push(SaveGroup {
                game: Some(game.clone()),
                saves,
            });
        }
    }

    let mut shared_ps2: Vec<SaveItem> = Vec::new();
    for (i, item) in all_items.iter().enumerate() {
        if !matched[i] && item.game_id.as_deref() == Some("pcsx2-shared") {
            matched[i] = true;
            shared_ps2.push(item.clone());
        }
    }
    if !shared_ps2.is_empty() {
        out.push(SaveGroup {
            game: None,
            saves: shared_ps2,
        });
    }

    // Group remaining unmatched saves by game serial so supported per-game saves (PSP/3DS/PS2 states)
    // still get their own card instead of all collapsing into one "Other saves" bucket.
    let mut by_serial: std::collections::BTreeMap<String, Vec<SaveItem>> = std::collections::BTreeMap::new();
    let mut other: Vec<SaveItem> = Vec::new();
    for (i, item) in all_items.into_iter().enumerate() {
        if matched[i] {
            continue;
        }
        if item.kind != "ps2-memcards" {
            if let Some(serial) = crate::domain::save::extract_serial_norm(&item.name) {
                by_serial.entry(serial).or_default().push(item);
                continue;
            }
        }
        other.push(item);
    }
    for (_, saves) in by_serial {
        out.push(SaveGroup {
            game: None,
            saves,
        });
    }
    if !other.is_empty() {
        out.push(SaveGroup {
            game: None,
            saves: other,
        });
    }
    out
}

fn copy_all(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() {
            copy_all(&e.path(), &to.join(e.file_name()))?;
        }
    } else {
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(from, to)?;
    }
    Ok(())
}

/// Copy `src` into `backups/<timestamp>/`. Returns the new location.
pub fn backup(src: &Path, backups: &Path) -> std::io::Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dest = backups
        .join(stamp.to_string())
        .join(src.file_name().unwrap_or_default());
    copy_all(src, &dest)?;
    Ok(dest)
}

/// Convert a path to an absolute path, stripping Windows' extended-length `\\?\` prefix
/// which `explorer.exe` rejects.
fn abs_clean(path: &Path) -> PathBuf {
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    #[cfg(windows)]
    {
        let s = abs.to_string_lossy();
        if let Some(stripped) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(stripped);
        }
    }
    abs
}

/// Percent-encode a filesystem path for a `file://` URI (preserves `/`).
#[cfg(not(any(windows, target_os = "macos")))]
fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for &b in path.to_string_lossy().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Show a folder in the system file manager.
pub fn open_folder(path: &Path) -> std::io::Result<()> {
    let abs = abs_clean(path);
    #[cfg(windows)]
    {
        let win = abs.to_string_lossy().replace('/', "\\");
        return std::process::Command::new("explorer")
            .arg(win)
            .spawn()
            .map(|_| ());
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open")
            .arg(&abs)
            .spawn()
            .map(|_| ());
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&abs)
            .spawn()
            .map(|_| ())
    }
}

/// Show a file in the system file manager with the file itself selected.
/// Falls back to opening its folder when selecting is not possible.
pub fn reveal_file(path: &Path) -> std::io::Result<()> {
    if !path.is_file() {
        return open_folder(path.parent().filter(|p| p.exists()).unwrap_or(path));
    }
    let abs = abs_clean(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer requires `/select,"C:\path with spaces\file.iso"` — quoting the whole
        // `/select,...` argument (as Command::arg does when spaces exist) breaks selection
        // and opens Documents instead.
        let win = abs.to_string_lossy().replace('/', "\\");
        return std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{win}\""))
            .spawn()
            .map(|_| ());
    }
    #[cfg(target_os = "macos")]
    {
        return std::process::Command::new("open")
            .arg("-R")
            .arg(&abs)
            .spawn()
            .map(|_| ());
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // Linux: ask the file manager over D-Bus to select the file.
        let uri = file_uri(&abs);
        let ok = std::process::Command::new("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.FileManager1",
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1.ShowItems",
            ])
            .arg(format!("array:string:{uri}"))
            .arg("string:")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            return Ok(());
        }
        open_folder(abs.parent().unwrap_or(&abs))
    }
}
