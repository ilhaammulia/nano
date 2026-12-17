//! Saves: PS2 memory cards, PS2 save states, PSP memory stick saves and PSP save states.
//! Grouped per game: each registered game shows its memory cards, save states and
//! backups together. Unregistered saves fall under "Other saves".

use crate::core::database;
use crate::core::models::Game;
use crate::emulator::installer;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveAction {
    /// Show a folder in the file manager.
    Open(PathBuf),
    /// Copy a save into data/backups.
    Backup(PathBuf),
    /// Sync every save with the Nano server.
    Sync,
    /// Open the sign-in screen.
    Account,
    /// Forget the signed-in account on this device.
    SignOut,
    /// A heading row: nothing to run.
    None,
    Back,
}

pub struct SaveRow {
    pub action: SaveAction,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct SavesState {
    pub focused: usize,
    pub status: String,
    pub rows: Vec<SaveRow>,
    pub games: Vec<Game>,
}

impl std::fmt::Debug for SaveRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label)
    }
}
impl Clone for SaveRow {
    fn clone(&self) -> Self {
        Self { action: self.action.clone(), label: self.label.clone(), detail: self.detail.clone() }
    }
}

impl SavesState {
    pub fn move_focus(&mut self, delta: isize) {
        let n = self.rows.len() as isize;
        if n > 0 {
            self.focused = (self.focused as isize + delta).rem_euclid(n) as usize;
        }
    }

    /// Load games from the db and rebuild the save rows grouped per game.
    pub fn refresh(&mut self, db: &Connection, backups: &Path, account: Option<&str>) {
        self.games = database::load_games(db, None).unwrap_or_default();
        self.rows = scan_grouped(db, backups, account);
        if self.focused >= self.rows.len() {
            self.focused = 0;
        }
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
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

fn ppsspp_root() -> Option<PathBuf> {
    let exe_dir = installer::installed_exe("ppsspp").and_then(|e| e.parent().map(Path::to_path_buf));
    let h = home();
    let mut fb = Vec::new();
    if let Some(h) = &h {
        fb.push(h.join("Documents").join("PPSSPP"));
        fb.push(h.join(".config").join("ppsspp"));
        fb.push(h.join("Library/Application Support/PPSSPP"));
    }
    pick_dir(exe_dir.map(|d| d.join("memstick")), fb)
}

fn size_of(p: &Path) -> u64 {
    match fs::metadata(p) {
        Ok(m) if m.is_file() => m.len(),
        Ok(m) if m.is_dir() => fs::read_dir(p)
            .map(|rd| rd.flatten().map(|e| size_of(&e.path())).sum())
            .unwrap_or(0),
        _ => 0,
    }
}

pub(crate) fn newest(p: &Path) -> Option<SystemTime> {
    let own = fs::metadata(p).and_then(|m| m.modified()).ok();
    if p.is_dir() {
        let inner = fs::read_dir(p).ok()?.flatten().filter_map(|e| newest(&e.path())).max();
        return inner.or(own).max(own);
    }
    own
}

/// Cheap "did any save change" fingerprint: number of saves and the newest change time.
pub fn stamp() -> (usize, Option<SystemTime>) {
    let all = items();
    (all.len(), all.iter().filter_map(|i| newest(&i.path)).max())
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
    let Some(t) = t else { return "unknown date".into() };
    let secs = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    match secs {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", secs / 60),
        3600..=86399 => format!("{} h ago", secs / 3600),
        _ => format!("{} days ago", secs / 86400),
    }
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
    p.extension().and_then(|e| e.to_str()).map(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x))).unwrap_or(false)
}

/// Normalize a name for matching: lowercase, strip dashes and underscores.
fn norm(name: &str) -> String {
    name.chars()
        .filter(|c| *c != '-' && *c != '_' && *c != ' ')
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Whether a save name matches a game's disc serial / id.
fn matches_game(save_name: &str, game: &Game) -> bool {
    let s = norm(save_name);
    let id = norm(&game.id);
    let title = norm(&game.title);
    !id.is_empty() && (s.contains(&id) || id.contains(&s) || (!title.is_empty() && (s.contains(&title) || title.contains(&s))))
}

/// One kind of save: where it lives and which entries in that folder count.
struct Group {
    kind: &'static str,
    label: &'static str,
    dir: Option<PathBuf>,
    keep: fn(&Path) -> bool,
}

fn groups() -> Vec<Group> {
    let psp = ppsspp_root();
    vec![
        Group {
            kind: "ps2-memcards",
            label: "PS2 memory card",
            dir: pcsx2_dir("memcards"),
            keep: |p| p.is_dir() || ext_is(p, &["ps2", "mc2"]),
        },
        Group { kind: "ps2-states", label: "PS2 save state", dir: pcsx2_dir("sstates"), keep: |p| ext_is(p, &["p2s"]) },
        Group {
            kind: "psp-saves",
            label: "PSP save",
            dir: psp.as_ref().map(|r| r.join("PSP").join("SAVEDATA")),
            keep: |p| p.is_dir(),
        },
        Group {
            kind: "psp-states",
            label: "PSP save state",
            dir: psp.as_ref().map(|r| r.join("PSP").join("PPSSPP_STATE")),
            keep: |p| ext_is(p, &["ppst"]),
        },
    ]
}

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

/// Every save found on this computer, optionally matched to games.
pub fn items() -> Vec<SaveItem> {
    let mut out = Vec::new();
    for g in groups() {
        let Some(d) = &g.dir else { continue };
        for (p, _) in entries(d, g.keep) {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            out.push(SaveItem { kind: g.kind, name, is_dir: p.is_dir(), path: p, game_id: None });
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
        "ps2-memcards" => ("pcsx2", PathBuf::from("memcards")),
        "ps2-states" => ("pcsx2", PathBuf::from("sstates")),
        "psp-saves" => ("ppsspp", PathBuf::from("memstick/PSP/SAVEDATA")),
        "psp-states" => ("ppsspp", PathBuf::from("memstick/PSP/PPSSPP_STATE")),
        _ => return None,
    };
    let exe_dir = installer::installed_exe(id)?.parent()?.to_path_buf();
    Some(exe_dir.join(sub))
}

/// One game plus its saves, or "Other saves" for unmatched saves.
#[derive(Debug, Clone)]
pub struct SaveGroup {
    pub game: Option<Game>,
    pub saves: Vec<SaveItem>,
}

/// Every save Nano can find, grouped per game. `account` is the signed-in
/// username (empty string when signed in without a name), or None when not connected.
pub fn scan_grouped(db: &Connection, backups: &Path, account: Option<&str>) -> Vec<SaveRow> {
    let mut rows = Vec::new();

    // Cloud account rows.
    match account {
        Some(name) => {
            rows.push(SaveRow {
                action: SaveAction::Sync,
                label: "Sync saves now".into(),
                detail: format!("Signed in{}. Upload new saves, download newer ones", if name.is_empty() { String::new() } else { format!(" as {name}") }),
            });
            rows.push(SaveRow {
                action: SaveAction::Account,
                label: "Change cloud account".into(),
                detail: "Switch server or user".into(),
            });
            rows.push(SaveRow {
                action: SaveAction::SignOut,
                label: "Sign out".into(),
                detail: "Stop syncing on this device (saves stay)".into(),
            });
        }
        None => rows.push(SaveRow {
            action: SaveAction::Account,
            label: "Sign in to cloud saves".into(),
            detail: "Use your Nano server to keep saves in sync between devices".into(),
        }),
    }

    let gs = groups();
    // Collect all save items and match them to games.
    let mut all_items: Vec<SaveItem> = Vec::new();
    for g in &gs {
        if let Some(d) = &g.dir {
            for (p, _) in entries(d, g.keep) {
                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let mut item = SaveItem { kind: g.kind, name, is_dir: p.is_dir(), path: p, game_id: None };
                // Match against games loaded from db.
                if let Ok(games) = database::load_games(db, None) {
                    for game in &games {
                        if matches_game(&item.name, game) {
                            item.game_id = Some(game.id.clone());
                            break;
                        }
                    }
                }
                all_items.push(item);
            }
        }
    }

    // Group items by game.
    let mut game_groups: Vec<(Game, Vec<SaveItem>)> = Vec::new();
    let mut other: Vec<SaveItem> = Vec::new();
    if let Ok(games) = database::load_games(db, None) {
        for game in &games {
            let game_saves: Vec<SaveItem> = all_items.iter()
                .filter(|i| i.game_id.as_deref() == Some(&game.id))
                .cloned()
                .collect();
            if !game_saves.is_empty() {
                game_groups.push((game.clone(), game_saves));
            }
        }
    }
    // Items not matched to any game go to "other".
    if let Ok(games) = database::load_games(db, None) {
        let game_ids: Vec<String> = games.iter().map(|g| g.id.clone()).collect();
        for item in &all_items {
            if item.game_id.is_none() || !game_ids.iter().any(|id| id == item.game_id.as_ref().unwrap()) {
                other.push(item.clone());
            }
        }
    } else {
        other = all_items;
    }

    // Folder shortcuts (one per group dir).
    for g in &gs {
        if let Some(d) = &g.dir {
            rows.push(SaveRow {
                action: SaveAction::Open(d.clone()),
                label: format!("Open {} folder", g.label),
                detail: d.display().to_string(),
            });
        }
    }

    // Per-game groups.
    for (game, saves) in &game_groups {
        rows.push(SaveRow {
            action: saves
                .first()
                .and_then(|s| s.path.parent().map(|p| SaveAction::Open(p.to_path_buf())))
                .unwrap_or(SaveAction::None),
            label: format!("{} ({})", game.title, game.platform),
            detail: format!("{} save file{}", saves.len(), if saves.len() == 1 { "" } else { "s" }),
        });
        for save in saves {
            rows.push(SaveRow {
                action: SaveAction::Backup(save.path.clone()),
                label: format!("  {}", save.name),
                detail: format!("{}  -  changed {}  -  press to back up", human_size(size_of(&save.path)), ago(newest(&save.path))),
            });
        }
    }

    // Other saves (unmatched).
    if !other.is_empty() {
        rows.push(SaveRow {
            action: SaveAction::None,
            label: "Other saves".into(),
            detail: format!("{} save file{} not matched to a registered game", other.len(), if other.len() == 1 { "" } else { "s" }),
        });
        for save in &other {
            rows.push(SaveRow {
                action: SaveAction::Backup(save.path.clone()),
                label: format!("  {}", save.name),
                detail: format!("{}  -  changed {}  -  press to back up", human_size(size_of(&save.path)), ago(newest(&save.path))),
            });
        }
    }

    rows.push(SaveRow {
        action: SaveAction::Open(backups.to_path_buf()),
        label: "Open backups folder".into(),
        detail: backups.display().to_string(),
    });
    rows.push(SaveRow { action: SaveAction::Back, label: "Back".into(), detail: String::new() });
    rows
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
    let dest = backups.join(stamp.to_string()).join(src.file_name().unwrap_or_default());
    copy_all(src, &dest)?;
    Ok(dest)
}

/// Show a folder in the system file manager.
pub fn open_folder(path: &Path) -> std::io::Result<()> {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener).arg(path).spawn().map(|_| ())
}

pub fn saves_view(
    state: &SavesState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let rows: Vec<_> = state
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            row_button(("save-row", i), row.label.clone(), row.detail.clone(), i == state.focused, c, cx)
                .on_click(cx.listener(move |this, _, _, cx| this.save_click(i, cx)))
        })
        .collect();
    let empty = state.rows.len() <= 1;

    page(
        "Saves",
        &state.status,
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .pb_3()
                    .text_size(gpui_kit::rems(18. / 16.))
                    .text_color(hex(&c.text_secondary))
                    .child("Saves grouped per game. Open a folder to manage files, or press A to back up a save."),
            )
            .child(
                div()
                    .id("saves-list")
                    .track_scroll(&crate::ui::components::motion::follow_scroll("saves", state.focused))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .w_full().max_w(px(760.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(rows),
            )
            .when(empty, |d| {
                d.child(div().pt_4().text_color(hex(&c.text_secondary)).child(
                    "No saves yet. Play a game in PCSX2 or PPSSPP and its memory card or save states will show up here.",
                ))
            }),
        c,
        cx,
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::human_size;

    #[test]
    fn human_size_units() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
