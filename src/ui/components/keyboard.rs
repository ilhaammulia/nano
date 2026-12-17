//! On-screen keyboard: controller-navigable grid for text entry without a physical
//! keyboard. Navigate with D-pad / left stick, **A** types, **B** backspace, **Y** space,
//! **X** shift, **Start** done, **LB/RB** move cursor.

use crate::ui::components::buttons::hex;
use crate::ui::focus::MoveDir;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::{div, px, AnyElement, SharedString};

type Colors = crate::ui::theme::SemanticColorTokens;

/// Lowercase letter grid, row by row.
const KEYS_LOWER: &[&str] = &[
    "q", "w", "e", "r", "t", "y", "u", "i", "o", "p",
    "a", "s", "d", "f", "g", "h", "j", "k", "l",
    "z", "x", "c", "v", "b", "n", "m",
];

/// Uppercase letter grid, same positions.
const KEYS_UPPER: &[&str] = &[
    "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P",
    "A", "S", "D", "F", "G", "H", "J", "K", "L",
    "Z", "X", "C", "V", "B", "N", "M",
];

/// Symbol / number row.
const SYMBOL_KEYS: &[&str] = &[
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0",
    ".", ",", "@", ":", "/", "-",
];

/// Special action keys on the bottom row.
const SPECIAL_KEYS: &[(&str, &str)] = &[
    (" ", "space"),
    ("⇧", "shift"),
    ("⌫", "back"),
    ("⏎", "done"),
];

/// Cumulative key counts per row: [10, 19, 26, 40, 44].
const ROW_END: &[usize] = &[10, 19, 26, 40, 44];

/// State of the on-screen keyboard.
#[derive(Debug, Clone, Default)]
pub struct KeyboardState {
    /// Text being edited.
    pub text: String,
    /// Byte cursor position within `text`.
    pub cursor: usize,
    /// Whether letters are uppercase.
    pub shift: bool,
    /// Index of the focused key (0..44).
    pub focused: usize,
}

impl KeyboardState {
    /// Total number of keys.
    pub fn key_count(&self) -> usize {
        ROW_END[ROW_END.len() - 1]
    }

    /// Row index (0-based) of a key.
    pub fn key_row(index: usize) -> usize {
        match index {
            0..=9 => 0,
            10..=18 => 1,
            19..=25 => 2,
            26..=39 => 3,
            _ => 4,
        }
    }

    /// Column index (0-based) within the key's row.
    pub fn key_col(index: usize) -> usize {
        let row_start = match index {
            0..=9 => 0,
            10..=18 => 10,
            19..=25 => 19,
            26..=39 => 26,
            _ => 40,
        };
        index - row_start
    }

    /// Number of keys in a given row.
    pub fn row_len(row: usize) -> usize {
        match row {
            0 => 10,
            1 => 9,
            2 => 7,
            3 => 14,
            _ => 4,
        }
    }

    /// The label of the key at `index`.
    pub fn key_label(&self, index: usize) -> String {
        if index < 26 {
            if self.shift {
                KEYS_UPPER[index].to_string()
            } else {
                KEYS_LOWER[index].to_string()
            }
        } else if index < 40 {
            SYMBOL_KEYS[index - 26].to_string()
        } else {
            SPECIAL_KEYS[index - 40].0.to_string()
        }
    }

    /// Insert a character at the cursor and advance.
    pub fn insert(&mut self, ch: char) {
        self.text.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    /// Delete the character before the cursor.
    pub fn backspace(&mut self) {
        if self.cursor > 0 && !self.text.is_empty() {
            let byte = self.cursor;
            let new_cursor = self.text[..byte]
                .char_indices()
                .rev()
                .nth(1)
                .map(|(i, _)| i)
                .unwrap_or(0);
            self.text.drain(new_cursor..byte);
            self.cursor = new_cursor;
        }
    }

    /// Move cursor left by one char.
    pub fn cursor_left(&mut self) {
        if self.cursor > 0 {
            self.cursor = self.text[..self.cursor]
                .char_indices()
                .rev()
                .nth(1)
                .map(|(i, _)| i)
                .unwrap_or(0);
        }
    }

    /// Move cursor right by one char.
    pub fn cursor_right(&mut self) {
        if self.cursor < self.text.chars().count() {
            self.cursor = self.text[self.cursor..]
                .char_indices()
                .nth(1)
                .map(|(i, _)| self.cursor + i)
                .unwrap_or(self.text.len());
        }
    }

    /// Move focus in a direction within the keyboard grid.
    pub fn move_focus(&mut self, dir: MoveDir) {
        let n = self.key_count();
        if n == 0 {
            return;
        }
        let row = Self::key_row(self.focused);
        let col = Self::key_col(self.focused);
        let row_len = Self::row_len(row);
        let row_start = self.focused - col;

        let target = match dir {
            MoveDir::Left if col > 0 => self.focused - 1,
            MoveDir::Right if col < row_len - 1 => self.focused + 1,
            MoveDir::Up if row > 0 => {
                let prev_row = row - 1;
                let prev_row_start = row_start - Self::row_len(prev_row);
                let new_col = col.min(Self::row_len(prev_row) - 1);
                prev_row_start + new_col
            }
            MoveDir::Down if row < 4 => {
                let next_row = row + 1;
                let next_row_start = row_start + row_len;
                let new_col = col.min(Self::row_len(next_row) - 1);
                next_row_start + new_col
            }
            _ => self.focused,
        };
        self.focused = target.min(n - 1);
    }

    /// Activate the focused key. Returns the action the shell should take.
    pub fn activate(&mut self) -> Option<KeyboardAction> {
        let label = self.key_label(self.focused);
        match label.as_str() {
            "⇧" => {
                self.shift = !self.shift;
                Some(KeyboardAction::ShiftToggled)
            }
            "⌫" => {
                self.backspace();
                Some(KeyboardAction::Backspace)
            }
            "⏎" => Some(KeyboardAction::Done),
            " " => {
                self.insert(' ');
                Some(KeyboardAction::Typed(' '))
            }
            _ => {
                let ch = label.chars().next().unwrap_or(' ');
                self.insert(ch);
                Some(KeyboardAction::Typed(ch))
            }
        }
    }
}

/// What activating a key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardAction {
    Typed(char),
    Backspace,
    ShiftToggled,
    Done,
}

/// Render the on-screen keyboard as an overlay panel.
pub fn keyboard_view(
    state: &KeyboardState,
    c: &Colors,
    cx: &mut gpui_kit::Context<NanoShell>,
) -> AnyElement {
    let letters = if state.shift { KEYS_UPPER } else { KEYS_LOWER };

    // Build each row independently (AnyElement is not Clone).
    let row0_keys: Vec<_> = letters
        .iter()
        .take(10)
        .enumerate()
        .map(|(i, label)| {
            let focused = state.focused == i;
            row_button(
                ("kb-letter", i),
                label.to_string(),
                "",
                focused,
                c,
                cx,
            )
            .into_any_element()
        })
        .collect();
    let row1_keys: Vec<_> = letters
        .iter()
        .skip(10)
        .take(9)
        .enumerate()
        .map(|(i, label)| {
            let idx = 10 + i;
            let focused = state.focused == idx;
            row_button(
                ("kb-letter", idx),
                label.to_string(),
                "",
                focused,
                c,
                cx,
            )
            .into_any_element()
        })
        .collect();
    let row2_keys: Vec<_> = letters
        .iter()
        .skip(19)
        .take(7)
        .enumerate()
        .map(|(i, label)| {
            let idx = 19 + i;
            let focused = state.focused == idx;
            row_button(
                ("kb-letter", idx),
                label.to_string(),
                "",
                focused,
                c,
                cx,
            )
            .into_any_element()
        })
        .collect();
    let symbol_keys: Vec<_> = SYMBOL_KEYS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let idx = 26 + i;
            let focused = state.focused == idx;
            row_button(
                ("kb-sym", i),
                label.to_string(),
                "",
                focused,
                c,
                cx,
            )
            .into_any_element()
        })
        .collect();
    let special_keys: Vec<_> = SPECIAL_KEYS
        .iter()
        .enumerate()
        .map(|(i, (label, _))| {
            let idx = 40 + i;
            let focused = state.focused == idx;
            row_button(
                ("kb-special", i),
                label.to_string(),
                "",
                focused,
                c,
                cx,
            )
            .into_any_element()
        })
        .collect();

    // Text preview bar at the top.
    let preview = div()
        .id("kb-preview")
        .w_full()
        .h(px(44.))
        .flex()
        .items_center()
        .px_4()
        .bg(hex(&c.bg_surface))
        .border_b_1()
        .border_color(hex(&c.line()))
        .text_size(gpui_kit::rems(18. / 16.))
        .text_color(hex(&c.text_primary))
        .child(format!(
            "{}{}",
            &state.text[..state.cursor.min(state.text.len())],
            "|"
        ));

    // Letter rows: 10, 9, 7
    let row0: AnyElement = div()
        .flex()
        .gap_1()
        .children(row0_keys)
        .into_any_element();
    let row1: AnyElement = div()
        .flex()
        .gap_1()
        .children(row1_keys)
        .into_any_element();
    let row2: AnyElement = div()
        .flex()
        .gap_1()
        .children(row2_keys)
        .into_any_element();
    let row3: AnyElement = div()
        .flex()
        .gap_1()
        .children(symbol_keys)
        .into_any_element();
    let row4: AnyElement = div()
        .flex()
        .gap_1()
        .children(special_keys)
        .into_any_element();

    div()
        .id("keyboard")
        .occlude()
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&alpha(&c.bg_base, "cc")))
        .flex()
        .flex_col()
        .child(preview)
        .child(
            div()
                .id("kb-letters")
                .flex()
                .flex_col()
                .gap_1()
                .px_4()
                .py_2()
                .child(row0)
                .child(row1)
                .child(row2),
        )
        .child(
            div()
                .id("kb-symbols")
                .flex()
                .flex_col()
                .gap_1()
                .px_4()
                .py_2()
                .child(row3),
        )
        .child(
            div()
                .id("kb-special-row")
                .flex()
                .gap_1()
                .px_4()
                .pb_4()
                .child(row4),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(14. / 16.))
                .text_color(hex(&c.text_muted))
                .px_4()
                .child("A type · B back · Y space · X shift · Start done"),
        )
        .into_any_element()
}

/// Shared row button helper (wraps buttons::row_button).
fn row_button(
    id: impl Into<gpui_kit::ElementId>,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    focused: bool,
    c: &Colors,
    cx: &mut gpui_kit::Context<NanoShell>,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    crate::ui::components::buttons::row_button(id, title, detail, focused, c, cx)
}

fn alpha(color: &str, a: &str) -> String {
    format!("{}{}", &color[..color.len().min(7)], a)
}
