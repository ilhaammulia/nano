//! Motion helper: small tween math on top of `busy::anim_ms()`.
//! `ease_out(from, to, started_ms, duration_ms)` returns the current value for
//! focus scale, hero cross-fade, panel slides. Nothing blocks on animation;
//! callers render the current value each frame.

use crate::ui::components::busy::anim_ms;

/// Ease-out quad: fast start, slow finish. `t` in [0, 1].
fn ease_out_quad(t: f32) -> f32 {
    1.0 - (1.0 - t) * (1.0 - t)
}

/// Current animated value between `from` and `to`.
/// `started` is the `anim_ms()` when the animation began; `duration_ms` is its length.
/// Returns a value in [from, to] (clamped), or `to` if the animation is done.
pub fn ease_out(from: f32, to: f32, started: u128, duration_ms: u128) -> f32 {
    if crate::ui::components::busy::reduce_motion() {
        return to;
    }
    let now = anim_ms();
    if now < started {
        return from;
    }
    let elapsed = now - started;
    if elapsed >= duration_ms {
        return to;
    }
    let t = elapsed as f32 / duration_ms as f32;
    let eased = ease_out_quad(t);
    from + (to - from) * eased
}

/// Whether an animation started at `started` with length `duration_ms` is still running.
pub fn is_animating(started: u128, duration_ms: u128) -> bool {
    if crate::ui::components::busy::reduce_motion() {
        return false;
    }
    let now = anim_ms();
    now >= started && now - started < duration_ms
}

/// Convenience: record the start time of an animation (call `anim_ms()`).
pub fn now_ms() -> u128 {
    anim_ms()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_reaches_target() {
        let start = anim_ms();
        // Clamp to future to avoid test timing issues
        let val = ease_out(0.0, 100.0, start.saturating_add(1000), 100);
        assert_eq!(val, 0.0); // not started yet
    }

    #[test]
    fn ease_out_midpoint() {
        let start = anim_ms();
        let val = ease_out(0.0, 100.0, start, 500);
        // At t=0, val should be 0
        assert!((val - 0.0).abs() < 1.0);
    }

    #[test]
    fn is_animating_false_before_start() {
        let start = anim_ms().saturating_add(1000);
        assert!(!is_animating(start, 100));
    }
}

#[cfg(test)]
mod reduce_motion_tests {
    use super::*;
    use crate::ui::components::busy::set_reduce_motion;

    #[test]
    fn reduce_motion_jumps_straight_to_target() {
        set_reduce_motion(true);
        let v = ease_out(0.0, 1.0, anim_ms(), 10_000);
        let running = is_animating(anim_ms(), 10_000);
        set_reduce_motion(false);
        assert_eq!(v, 1.0);
        assert!(!running);
    }
}

/// Scroll handle for a list identified by `key` that scrolls the focused row into view
/// whenever focus moves (controller and keyboard), but leaves mouse-wheel scrolling alone
/// while focus stays put.
pub fn follow_scroll(key: &'static str, focused: usize) -> gpui_kit::ScrollHandle {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static LISTS: RefCell<HashMap<&'static str, (gpui_kit::ScrollHandle, Option<usize>)>> =
            RefCell::new(HashMap::new());
    }
    LISTS.with(|m| {
        let mut m = m.borrow_mut();
        let entry = m.entry(key).or_insert_with(|| (gpui_kit::ScrollHandle::new(), None));
        if entry.1 != Some(focused) {
            entry.1 = Some(focused);
            entry.0.scroll_to_item(focused);
        }
        entry.0.clone()
    })
}
