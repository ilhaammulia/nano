//! Drag-to-scroll for lists and shelves. A mouse drag (and a touchscreen drag,
//! which Windows reports as mouse input) moves the scroll position, so covers
//! and rows can be flicked on a handheld with a touchscreen.

use gpui_kit::{point, px, ScrollHandle};
use std::time::Instant;

/// Movement under this many pixels is a click, not a drag.
const DRAG_THRESHOLD: f32 = 6.0;
/// Ignore clicks this soon after a drag ends, so releasing a swipe doesn't open a game.
const CLICK_GUARD_MS: u128 = 250;

/// State of one drag in progress.
#[derive(Clone, Copy, Debug)]
pub struct DragScroll {
    horizontal: bool,
    start_pointer: f32,
    start_offset: f32,
    moved: bool,
}

impl DragScroll {
    /// Start a drag at pointer position `pointer` (x for horizontal, y for vertical).
    pub fn begin(handle: &ScrollHandle, horizontal: bool, pointer: f32) -> Self {
        let off = handle.offset();
        let start_offset = if horizontal { f32::from(off.x) } else { f32::from(off.y) };
        Self { horizontal, start_pointer: pointer, start_offset, moved: false }
    }

    /// Follow the pointer. Offsets are zero at the start and negative as content scrolls.
    pub fn update(&mut self, handle: &ScrollHandle, pointer: f32) {
        let delta = pointer - self.start_pointer;
        if delta.abs() > DRAG_THRESHOLD {
            self.moved = true;
        }
        let max = handle.max_offset();
        let cur = handle.offset();
        if self.horizontal {
            let next = (self.start_offset + delta).clamp(-f32::from(max.x), 0.0);
            handle.set_offset(point(px(next), cur.y));
        } else {
            let next = (self.start_offset + delta).clamp(-f32::from(max.y), 0.0);
            handle.set_offset(point(cur.x, px(next)));
        }
    }

    pub fn moved(&self) -> bool {
        self.moved
    }
}

/// True if a drag just finished, so the click that follows should be ignored.
pub fn click_is_guarded(ended: Option<Instant>) -> bool {
    ended.map_or(false, |t| t.elapsed().as_millis() < CLICK_GUARD_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_movement_is_a_click_not_a_drag() {
        let handle = ScrollHandle::new();
        let mut d = DragScroll::begin(&handle, true, 100.0);
        d.update(&handle, 103.0);
        assert!(!d.moved());
        d.update(&handle, 130.0);
        assert!(d.moved());
    }

    #[test]
    fn click_right_after_drag_is_guarded() {
        assert!(!click_is_guarded(None));
        assert!(click_is_guarded(Some(Instant::now())));
    }
}
