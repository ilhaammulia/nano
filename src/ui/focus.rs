//! Focus model: each screen exposes a list of focusable items with 2D positions.
//! A single shared `move_focus` handles D-pad/left-stick navigation instead of
//! every view writing its own `move_focus` / `move_row`.

use std::time::Instant;

/// A focusable item on a screen, placed on a 2D grid.
#[derive(Clone, Debug)]
pub struct FocusItem {
    /// Stable identifier for the item (e.g. a view name, row index, or card index).
    pub id: usize,
    /// Column in the grid (0-based). Items in the same column stack vertically.
    pub col: i32,
    /// Row in the grid (0-based). Items in the same row stack horizontally.
    pub row: i32,
}

/// Result of attempting to move focus in a direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveResult {
    /// Focus moved to a different item.
    Moved,
    /// Focus stayed put (already at the edge).
    Stayed,
}

/// Direction of movement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveDir {
    Up,
    Down,
    Left,
    Right,
}

/// Wraps focus around the edges of a grid (e.g. left from col 0 goes to last col).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    None,
    Horizontal,
    Vertical,
    Both,
}

/// Shared focus navigator. Holds the items and the currently focused index.
#[derive(Clone, Debug)]
pub struct FocusNav {
    items: Vec<FocusItem>,
    focused: usize,
    wrap: Wrap,
    /// Milliseconds since the last move, used for repeat acceleration.
    last_move: Instant,
    repeat_count: u32,
}

impl Default for FocusNav {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            focused: 0,
            wrap: Wrap::None,
            last_move: Instant::now(),
            repeat_count: 0,
        }
    }
}

impl FocusNav {
    /// Create a navigator with the given items, starting focus at index 0.
    pub fn new(items: Vec<FocusItem>) -> Self {
        let focused = if items.is_empty() { 0 } else { 0 };
        Self {
            items,
            focused,
            ..Default::default()
        }
    }

    /// Set wrap behaviour.
    pub fn with_wrap(mut self, wrap: Wrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// The currently focused item.
    pub fn current(&self) -> Option<&FocusItem> {
        self.items.get(self.focused)
    }

    /// The index of the currently focused item.
    pub fn focused(&self) -> usize {
        self.focused
    }

    /// Number of items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether there are no items.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Replace all items and reset focus to 0.
    pub fn set_items(&mut self, items: Vec<FocusItem>) {
        self.items = items;
        self.focused = 0;
        self.repeat_count = 0;
    }

    /// Jump focus to a specific item index (e.g. after a click).
    pub fn set_focused(&mut self, index: usize) {
        if index < self.items.len() {
            self.focused = index;
            self.repeat_count = 0;
        }
    }

    /// Update the 2D positions of existing items by index, without changing focus.
    /// Called each frame when the grid layout changes (e.g. window resize).
    pub fn set_positions(&mut self, positions: &[(i32, i32)]) {
        for (i, (col, row)) in positions.iter().enumerate() {
            if let Some(item) = self.items.get_mut(i) {
                item.col = *col;
                item.row = *row;
            }
        }
    }

    /// Move focus by index delta (positive = next, negative = previous).
    /// Used for horizontal lists where items are ordered left to right.
    pub fn move_index(&mut self, delta: isize) -> MoveResult {
        if self.items.is_empty() {
            return MoveResult::Stayed;
        }
        let n = self.items.len() as isize;
        let target = (self.focused as isize + delta).rem_euclid(n);
        if target as usize == self.focused {
            return MoveResult::Stayed;
        }
        self.focused = target as usize;
        self.repeat_count = 0;
        MoveResult::Moved
    }

    /// Move focus in a 2D direction. Finds the nearest item in that direction
    /// based on col/row positions.
    pub fn move_dir(&mut self, dir: MoveDir) -> MoveResult {
        if self.items.is_empty() {
            return MoveResult::Stayed;
        }
        let cur = match self.current() {
            Some(c) => c,
            None => return MoveResult::Stayed,
        };

        let mut best_dist = f32::INFINITY;
        let mut best_i = self.focused;
        for (i, item) in self.items.iter().enumerate() {
            if i == self.focused {
                continue;
            }
            let dc = item.col - cur.col;
            let dr = item.row - cur.row;
            let in_direction = match dir {
                MoveDir::Up => dr < 0 && dc.abs() <= 1,
                MoveDir::Down => dr > 0 && dc.abs() <= 1,
                MoveDir::Left => dc < 0 && dr.abs() <= 1,
                MoveDir::Right => dc > 0 && dr.abs() <= 1,
            };
            if !in_direction {
                continue;
            }
            let dist = (dc * dc + dr * dr) as f32;
            if dist < best_dist {
                best_dist = dist;
                best_i = i;
            }
        }
        if best_i != self.focused {
            self.focused = best_i;
            self.repeat_count = 0;
            return MoveResult::Moved;
        }

        // Try wrapping horizontally
        let wrap_h = matches!(self.wrap, Wrap::Horizontal | Wrap::Both);
        if wrap_h {
            match dir {
                MoveDir::Left => {
                    let same_row: Vec<usize> = self
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, it)| it.row == cur.row && it.col > cur.col)
                        .map(|(i, _)| i)
                        .collect();
                    if let Some(&last) = same_row.iter().max_by_key(|&i| self.items[*i].col) {
                        if last != self.focused {
                            self.focused = last;
                            self.repeat_count = 0;
                            return MoveResult::Moved;
                        }
                    }
                }
                MoveDir::Right => {
                    let same_row: Vec<usize> = self
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, it)| it.row == cur.row && it.col < cur.col)
                        .map(|(i, _)| i)
                        .collect();
                    if let Some(&first) = same_row.iter().min_by_key(|&i| self.items[*i].col) {
                        if first != self.focused {
                            self.focused = first;
                            self.repeat_count = 0;
                            return MoveResult::Moved;
                        }
                    }
                }
                _ => {}
            }
        }

        // Try wrapping vertically
        let wrap_v = matches!(self.wrap, Wrap::Vertical | Wrap::Both);
        if wrap_v {
            match dir {
                MoveDir::Up => {
                    let same_col: Vec<usize> = self
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, it)| it.col == cur.col && it.row > cur.row)
                        .map(|(i, _)| i)
                        .collect();
                    if let Some(&last) = same_col.iter().max_by_key(|&i| self.items[*i].row) {
                        if last != self.focused {
                            self.focused = last;
                            self.repeat_count = 0;
                            return MoveResult::Moved;
                        }
                    }
                }
                MoveDir::Down => {
                    let same_col: Vec<usize> = self
                        .items
                        .iter()
                        .enumerate()
                        .filter(|(_, it)| it.col == cur.col && it.row < cur.row)
                        .map(|(i, _)| i)
                        .collect();
                    if let Some(&first) = same_col.iter().min_by_key(|&i| self.items[*i].row) {
                        if first != self.focused {
                            self.focused = first;
                            self.repeat_count = 0;
                            return MoveResult::Moved;
                        }
                    }
                }
                _ => {}
            }
        }

        MoveResult::Stayed
    }

    /// Call once per frame with elapsed milliseconds. Returns true when a repeat
    /// move should fire (accelerating: 400ms delay, then 90ms -> 40ms).
    pub fn tick(&mut self, _dt_ms: u32) -> bool {
        if self.repeat_count == 0 {
            return false;
        }
        let elapsed = self.last_move.elapsed().as_millis() as u32;
        let threshold = if self.repeat_count < 3 { 400 } else if self.repeat_count < 6 { 90 } else { 40 };
        if elapsed >= threshold {
            self.last_move = Instant::now();
            self.repeat_count += 1;
            true
        } else {
            false
        }
    }

    /// Start a repeat sequence (called when a direction is first pressed).
    pub fn start_repeat(&mut self) {
        self.repeat_count = 1;
        self.last_move = Instant::now();
    }

    /// Stop any active repeat sequence.
    pub fn stop_repeat(&mut self) {
        self.repeat_count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_move() {
        let items = vec![
            FocusItem { id: 0, col: 0, row: 0 },
            FocusItem { id: 1, col: 1, row: 0 },
            FocusItem { id: 2, col: 2, row: 0 },
        ];
        let mut nav = FocusNav::new(items);
        assert_eq!(nav.focused(), 0);
        assert_eq!(nav.move_dir(MoveDir::Right), MoveResult::Moved);
        assert_eq!(nav.focused(), 1);
        assert_eq!(nav.move_dir(MoveDir::Right), MoveResult::Moved);
        assert_eq!(nav.focused(), 2);
        assert_eq!(nav.move_dir(MoveDir::Right), MoveResult::Stayed);
    }

    #[test]
    fn vertical_move() {
        let items = vec![
            FocusItem { id: 0, col: 0, row: 0 },
            FocusItem { id: 1, col: 0, row: 1 },
            FocusItem { id: 2, col: 0, row: 2 },
        ];
        let mut nav = FocusNav::new(items);
        assert_eq!(nav.move_dir(MoveDir::Down), MoveResult::Moved);
        assert_eq!(nav.focused(), 1);
        assert_eq!(nav.move_dir(MoveDir::Down), MoveResult::Moved);
        assert_eq!(nav.focused(), 2);
        assert_eq!(nav.move_dir(MoveDir::Down), MoveResult::Stayed);
    }

    #[test]
    fn grid_diagonal_preference() {
        let items = vec![
            FocusItem { id: 0, col: 0, row: 0 },
            FocusItem { id: 1, col: 1, row: 0 },
            FocusItem { id: 2, col: 0, row: 1 },
            FocusItem { id: 3, col: 1, row: 1 },
        ];
        let mut nav = FocusNav::new(items);
        // From (0,0), moving Right should go to (1,0) not (0,1) since col diff is same
        // but row diff is 0 for (1,0)
        assert_eq!(nav.move_dir(MoveDir::Right), MoveResult::Moved);
        assert_eq!(nav.focused(), 1);
    }

    #[test]
    fn wrap_horizontal() {
        let items = vec![
            FocusItem { id: 0, col: 0, row: 0 },
            FocusItem { id: 1, col: 1, row: 0 },
        ];
        let mut nav = FocusNav::new(items).with_wrap(Wrap::Horizontal);
        assert_eq!(nav.focused(), 0);
        assert_eq!(nav.move_dir(MoveDir::Left), MoveResult::Moved);
        assert_eq!(nav.focused(), 1);
        assert_eq!(nav.move_dir(MoveDir::Right), MoveResult::Moved);
        assert_eq!(nav.focused(), 0);
    }

    #[test]
    fn empty_stays() {
        let mut nav: FocusNav = FocusNav::new(Vec::new());
        assert_eq!(nav.move_dir(MoveDir::Right), MoveResult::Stayed);
    }
}
