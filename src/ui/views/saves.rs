//! Saves: PS2 memory cards, PS2 save states, PSP memory stick saves and PSP save states.
//! Lists what the emulators have written, opens their folders and makes backups.

use crate::emulator::installer;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::{footer, screen_header, status_line};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px};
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
    pub fn refresh(&mut self, backups: &Path, account: Option<&str>) {
        self.rows = scan(backups, account);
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
}

/// Every save found on this computer.
pub fn items() -> Vec<SaveItem> {
    let mut out = Vec::new();
    for g in groups() {
        let Some(d) = &g.dir else { continue };
        for (p, _) in entries(d, g.keep) {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            out.push(SaveItem { kind: g.kind, name, is_dir: p.is_dir(), path: p });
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

/// Every save Nano can find, with folder shortcuts first. `account` is the signed-in
/// username (empty string when signed in without a name), or None when not connected.
pub fn scan(backups: &Path, account: Option<&str>) -> Vec<SaveRow> {
    let mut rows = Vec::new();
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
    for g in &gs {
        if let Some(d) = &g.dir {
            rows.push(SaveRow {
                action: SaveAction::Open(d.clone()),
                label: format!("Open {} folder", g.label),
                detail: d.display().to_string(),
            });
        }
    }
    rows.push(SaveRow {
        action: SaveAction::Open(backups.to_path_buf()),
        label: "Open backups folder".into(),
        detail: backups.display().to_string(),
    });
    for g in &gs {
        let Some(d) = &g.dir else { continue };
        for (p, t) in entries(d, g.keep) {
            let file = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            rows.push(SaveRow {
                action: SaveAction::Backup(p.clone()),
                label: format!("{}: {file}", g.label),
                detail: format!("{}  -  changed {}  -  press to back up", human_size(size_of(&p)), ago(t)),
            });
        }
    }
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

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .px_8()
                .pt_6()
                .child(screen_header("Saves", c, cx))
                .child(
                    div()
                        .pb_2()
                        .text_color(hex(&c.text_secondary))
                        .child("PS2 memory cards and save states, PSP memory stick saves and save states."),
                )
                .child(
                    div()
                        .id("saves-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .w(px(760.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(rows),
                )
                .when(empty, |d| {
                    d.child(div().pt_4().text_color(hex(&c.text_secondary)).child(
                        "No saves yet. Play a game in PCSX2 or PPSSPP and its memory card or save states will show up here.",
                    ))
                })
                .child(status_line(&state.status, c)),
        )
        .child(footer(&[("A", "Open / back up"), ("B", "Back"), ("↑↓", "Navigate")], c))
}
