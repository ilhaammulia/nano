//! In-app file browser: controller-navigable folder picker for adding games.
//! Shows drives, folders and game files (.iso, .chd, .cso, .bin, .cue, .zip, .7z, .nanopack).
//! **A** open folder / pick file, **X** add whole folder, **Y** toggle multi-select,
//! **B** up one level.

use crate::ui::components::buttons::{hex, row_button};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, AnyElement, FontWeight};
use std::path::{Path, PathBuf};

type Colors = crate::ui::theme::SemanticColorTokens;

/// Extensions treated as game files. Shared with the importer so the picker and import never disagree.
const GAME_EXTS: &[&str] = &crate::rom::library::ROM_EXTENSIONS;

/// One entry in the file browser.
#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub is_game: bool,
}

/// State for the file browser.
#[derive(Debug, Clone)]
pub struct FileBrowserState {
    pub current_dir: PathBuf,
    pub entries: Vec<FileEntry>,
    pub focused: usize,
    pub selected: Vec<PathBuf>,
    pub status: String,
    pub show_root: bool,
}

impl Default for FileBrowserState {
    fn default() -> Self {
        Self {
            current_dir: std::env::current_dir().unwrap_or_default(),
            entries: Vec::new(),
            focused: 0,
            selected: Vec::new(),
            status: String::new(),
            show_root: true,
        }
    }
}

impl FileBrowserState {
    /// Scan the current directory and populate entries.
    pub fn refresh(&mut self) {
        self.entries = scan_dir(&self.current_dir);
        if self.focused >= self.entries.len() {
            self.focused = self.entries.len().saturating_sub(1);
        }
        self.status = format!("{} items", self.entries.len());
    }

    /// Move focus up/down (wraps).
    pub fn move_focus(&mut self, delta: isize) {
        let n = self.entries.len();
        if n == 0 {
            return;
        }
        self.focused = (self.focused as isize + delta).rem_euclid(n as isize) as usize;
    }

    /// Toggle selection of the focused entry.
    pub fn toggle_select(&mut self) {
        if let Some(entry) = self.entries.get(self.focused) {
            let path = entry.path.clone();
            if self.selected.contains(&path) {
                self.selected.retain(|p| p != &path);
            } else {
                self.selected.push(path);
            }
        }
    }

    /// Select all game files in the current directory.
    pub fn select_all_games(&mut self) {
        self.selected = self.entries
            .iter()
            .filter(|e| e.is_game)
            .map(|e| e.path.clone())
            .collect();
    }

    /// Go up one directory level.
    pub fn go_up(&mut self) -> bool {
        if let Some(parent) = self.current_dir.parent() {
            self.current_dir = parent.to_path_buf();
            self.refresh();
            true
        } else {
            false
        }
    }

    /// The focused entry, if any.
    pub fn focused_entry(&self) -> Option<&FileEntry> {
        self.entries.get(self.focused)
    }
}

fn is_game_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| GAME_EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
        .unwrap_or(false)
}

fn scan_dir(dir: &Path) -> Vec<FileEntry> {
    let mut entries: Vec<FileEntry> = Vec::new();

    // Add ".." entry when not at root.
    if let Some(parent) = dir.parent() {
        if parent != dir {
            entries.push(FileEntry {
                path: parent.to_path_buf(),
                name: "..".to_string(),
                is_dir: true,
                is_game: false,
            });
        }
    }

    #[cfg(windows)]
    if dir.parent().is_none() {
        for letter in b'A'..=b'Z' {
            let root = PathBuf::from(format!("{}:\\", letter as char));
            if root.exists() && root != dir {
                entries.push(FileEntry {
                    path: root.clone(),
                    name: format!("{}:\\", letter as char),
                    is_dir: true,
                    is_game: false,
                });
            }
        }
    }

    let dir_entries: Vec<_> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let mut dirs: Vec<FileEntry> = Vec::new();
    let mut games: Vec<FileEntry> = Vec::new();
    let mut others: Vec<FileEntry> = Vec::new();

    for path in dir_entries {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            dirs.push(FileEntry { path, name, is_dir: true, is_game: false });
        } else if is_game_file(&path) {
            games.push(FileEntry { path, name, is_dir: false, is_game: true });
        } else {
            others.push(FileEntry { path, name, is_dir: false, is_game: false });
        }
    }

    // Sort each group alphabetically.
    dirs.sort_by(|a, b| a.name.cmp(&b.name));
    games.sort_by(|a, b| a.name.cmp(&b.name));
    others.sort_by(|a, b| a.name.cmp(&b.name));

    entries.extend(dirs);
    entries.extend(games);
    entries.extend(others);
    entries
}

impl FileBrowserState {
    /// Pick a drive root (Windows drive letters or "/" on Unix).
    pub fn pick_root(&mut self) {
        #[cfg(windows)]
        {
            for letter in b'A'..=b'Z' {
                let path = PathBuf::from(format!("{}:\\", letter as char));
                if path.exists() {
                    self.current_dir = path;
                    self.refresh();
                    return;
                }
            }
        }
        #[cfg(not(windows))]
        {
            self.current_dir = PathBuf::from("/");
            self.refresh();
        }
    }
}

use std::fs;

/// Render the file browser as a fullscreen panel.
pub fn file_browser_view(
    state: &FileBrowserState,
    c: &Colors,
    cx: &mut gpui_kit::Context<NanoShell>,
) -> AnyElement {
    let entries: Vec<_> = state
        .entries
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let focused = state.focused == i;
            let selected = state.selected.contains(&entry.path);
            let label = if entry.is_dir {
                format!("[{}]", entry.name)
            } else if entry.is_game {
                entry.name.clone()
            } else {
                format!("{}  ·  file", entry.name)
            };
            let detail = entry.path.display().to_string();
            let label = if selected { format!("[x]  {label}") } else { label };
            row_button(
                "file-browser",
                i,
                ("fb", i),
                label,
                detail,
                focused,
                c,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.file_browser_click(i, cx);
            }))
            .into_any_element()
        })
        .collect();

    let empty = state.entries.is_empty();

    let can_go_up = state.current_dir.parent().is_some_and(|p| p != state.current_dir);
    let path_bar = div()
        .id("fb-path")
        .w_full()
        .h(px(48.))
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_4()
        .mb_3()
        .rounded(px(10.))
        .bg(hex(&c.bg_surface))
        .border_1()
        .border_color(hex(&c.line()))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(gpui_kit::rems(20. / 16.))
                .text_color(hex(&c.text_primary))
                .child(state.current_dir.display().to_string()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .when(can_go_up, |d| {
                    d.child(
                        crate::ui::components::buttons::pill_button("fb-up", "Up (..)", false, c, cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.file_browser_state.go_up();
                                cx.notify();
                            })),
                    )
                })
                .child(
                    crate::ui::components::buttons::pill_button("fb-drives", "Drives", false, c, cx)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.file_browser_state.pick_root();
                            cx.notify();
                        })),
                ),
        );

    let list = if empty {
        div()
            .id("fb-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .pt_4()
                    .text_color(hex(&c.text_secondary))
                    .child("No files or folders here."),
            )
            .into_any_element()
    } else {
        div()
            .id("fb-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&crate::ui::components::motion::follow_scroll("file-browser", state.focused))
            .flex()
            .flex_col()
            .gap_2()
            .children(entries)
            .into_any_element()
    };

    let bar = crate::ui::components::buttons::bar_bg(c);
    div()
        .id("file-browser")
        .occlude()
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .flex_none()
                .px_8()
                .pt_6()
                .pb_5()
                .bg(hex(&crate::ui::components::buttons::zone_top(c)))
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(gpui_kit::rems(38. / 16.))
                        .text_color(hex(&c.text_primary))
                        .child("Add Games"),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(18. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child("Select game files or folders to add to your library."),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .px_8()
                .pt_5()
                .flex()
                .flex_col()
                .child(path_bar)
                .child(list)
                .when(empty, |d| {
                    d.child(
                        div()
                            .pt_4()
                            .text_color(hex(&c.text_secondary))
                            .child("Navigate with D-pad. A to open/pick, B to go up."),
                    )
                }),
        )
        .child(
            div()
                .h(px(60.))
                .px_6()
                .bg(hex(&bar))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(gpui_kit::rems(18. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child(format!("SELECTED: {}", state.selected.len())),
                )
                .child(
                    crate::ui::components::buttons::primary_button(
                        "fb-add",
                        format!("Add {} game{}", state.selected.len(), if state.selected.len() == 1 { "" } else { "s" }),
                        c,
                        cx,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.file_browser_add(cx))),
                )
                .child(crate::ui::components::steam::hint_row_tight(
                    &[("A", "Pick"), ("X", "All"), ("Y", "Select"), ("B", "Back")],
                    c,
                )),
        )
        .into_any_element()
}
