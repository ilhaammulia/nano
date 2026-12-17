//! On-screen keyboard: controller-navigable grid for text entry without a physical
//! keyboard. Navigate with D-pad / left stick, **A** types, **B** backspace, **Y** space,
//! **X** shift, **Start** done, **LB/RB** move cursor.

use crate::ui::components::buttons::{alpha, hex};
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
/// One key cap: equal width inside its row, centered label, accent fill when focused.
fn key_button(
    id: impl Into<gpui_kit::ElementId>,
    label: SharedString,
    focused: bool,
    c: &Colors,
    cx: &mut gpui_kit::Context<NanoShell>,
    index: usize,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    let hover_bg = crate::ui::mix(&c.bg_elevated, &c.text_primary, 0.10);
    let border = if focused { c.focus_ring.clone() } else { alpha(&c.bg_base, "00") };
    let fg = if focused { c.on_fill(&c.accent_primary) } else { c.text_primary.clone() };
    // A focused key flashes a little brighter and pops up, then settles.
    let pop = if focused { crate::ui::components::motion::focus_pop("keyboard", index, 110) } else { 1.0 };
    let lift = 16.0 * (1.0 - pop) * pop;
    let fill = if focused {
        crate::ui::mix(&c.accent_primary, &c.text_primary, 0.30 * (1.0 - pop))
    } else {
        c.bg_elevated.clone()
    };
    div()
        .id(id)
        .relative()
        .top(px(-lift))
        .flex_1()
        .min_w_0()
        .h(px(56.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_3()
        .border_color(hex(&border))
        .bg(hex(&fill))
        .text_color(hex(&fg))
        .text_size(gpui_kit::rems(22. / 16.))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .cursor_pointer()
        .when(!focused, move |d| d.hover(move |s| s.bg(hex(&hover_bg))))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| this.keyboard_click(index, cx)))
}

/// Friendly labels for the four special keys.
const SPECIAL_LABELS: [&str; 4] = ["Space", "Shift", "Delete", "Done"];

pub fn keyboard_view(
    state: &KeyboardState,
    title: &str,
    text: &str,
    c: &Colors,
    cx: &mut gpui_kit::Context<NanoShell>,
) -> AnyElement {
    let letters = if state.shift { KEYS_UPPER } else { KEYS_LOWER };
    let label_for = |idx: usize| -> String {
        if idx >= 40 {
            SPECIAL_LABELS[idx - 40].to_string()
        } else if idx >= 26 {
            // "0" reads better than "O"-like glyphs in a monospaced key, keep as is.
            SYMBOL_KEYS[idx - 26].to_string()
        } else {
            letters[idx].to_string()
        }
    };

    let mut rows: Vec<AnyElement> = Vec::new();
    let rows_spec: [&[usize]; 5] = [&[0, 10], &[10, 19], &[19, 26], &[26, 40], &[40, 44]];
    for spec in rows_spec.iter() {
        let (start, end) = (spec[0], spec[1]);
        let mut row = div().flex().gap_1().w_full();
        for idx in start..end {
            let key = key_button(
                ("kb-key", idx),
                label_for(idx).into(),
                state.focused == idx,
                c,
                cx,
                idx,
            );
            row = row.child(key);
        }
        rows.push(row.into_any_element());
    }

    // Modal card, centred in the space above the docked keyboard.
    let field = div()
        .w_full()
        .h(px(64.))
        .px_5()
        .flex()
        .items_center()
        .gap_1()
        .rounded(px(4.))
        .bg(hex(&c.bg_base))
        .border_1()
        .border_color(hex(&c.line()))
        .text_size(gpui_kit::rems(24. / 16.))
        .text_color(hex(&c.text_primary))
        .overflow_hidden()
        .when(text.is_empty(), |d| {
            d.child(div().text_color(hex(&c.text_muted)).child("Nothing typed yet…"))
        })
        .child(SharedString::from(text.to_string()))
        .child(div().w(px(3.)).h(px(30.)).flex_none().bg(hex(&c.accent_primary)));

    let card = div()
        .id("kb-card")
        .w_full()
        .max_w(px(720.))
        .occlude()
        .bg(hex(&c.bg_elevated))
        .border_1()
        .border_color(hex(&c.line()))
        .rounded(px(6.))
        .shadow_2xl()
        .px_8()
        .py_6()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(4.)).h(px(18.)).rounded(px(2.)).bg(hex(&c.accent_primary)))
                .child(
                    div()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .font_weight(gpui_kit::FontWeight::BOLD)
                        .text_color(hex(&c.accent_primary))
                        .child(SharedString::from(title.to_uppercase())),
                ),
        )
        .child(field)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .text_size(gpui_kit::rems(16. / 16.))
                        .text_color(hex(&c.text_muted))
                        .child("Type on your keyboard or pick keys below. Esc closes."),
                )
                .child(
                    crate::ui::components::buttons::pill_button("kb-cancel", "Close", false, c, cx)
                        .on_click(cx.listener(|this, _, _, cx| this.close_keyboard(cx))),
                ),
        );

    // On-screen keyboard docked to the bottom edge, console style.
    let mut dock_rows = div()
        .w_full()
        .max_w(px(1180.))
        .flex()
        .flex_col()
        .gap_2();
    for row in rows {
        dock_rows = dock_rows.child(row);
    }
    let dock = div()
        .id("kb-dock")
        .w_full()
        .flex_none()
        .flex()
        .justify_center()
        .px_6()
        .pt_4()
        .pb_5()
        .bg(hex(&crate::ui::mix(&c.bg_elevated, &c.bg_base, 0.25)))
        .border_t_1()
        .border_color(hex(&c.line()))
        .shadow_2xl()
        .child(dock_rows);

    div()
        .id("keyboard")
        .occlude()
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&alpha(&c.bg_base, "b8")))
        .flex()
        .flex_col()
        .child(
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .px_8()
                .child(card),
        )
        .child(dock)
        .into_any_element()
}
