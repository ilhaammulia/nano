//! Controller input via gilrs, bridged into GPUI as a global.
//! Polls gamepads on a foreground task and exposes button/axis state plus
//! a Guide + Start (Mode + Start) or L3 + R3 exit chord held for 1.5s.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use gilrs::{Axis, EventType};
use gpui_kit::Global;

pub use gilrs::Button;

const EXIT_CHORD_HOLD: Duration = Duration::from_millis(1500);

/// The left stick counts as a direction once pushed past `STICK_ENGAGE`, and keeps that
/// direction until it falls below `STICK_RELEASE`. The gap stops a stick resting near one
/// limit from firing over and over.
const STICK_ENGAGE: f32 = 0.5;
const STICK_RELEASE: f32 = 0.3;
/// A held direction repeats like a held D-pad: first after `REPEAT_AFTER`, then steadily.
pub const REPEAT_AFTER: Duration = Duration::from_millis(400);
pub const REPEAT_EVERY: Duration = Duration::from_millis(110);

/// Direction the left stick points at, as the matching D-pad button. gilrs reports up as
/// positive on every platform. `held` is the direction already in use, if any.
fn stick_direction((x, y): (f32, f32), held: Option<Button>) -> Option<Button> {
    let along = |dir: Button| match dir {
        Button::DPadUp => y,
        Button::DPadDown => -y,
        Button::DPadRight => x,
        _ => -x,
    };
    let strongest = if y.abs() > x.abs() {
        if y > 0.0 { Button::DPadUp } else { Button::DPadDown }
    } else if x > 0.0 {
        Button::DPadRight
    } else {
        Button::DPadLeft
    };
    if along(strongest) >= STICK_ENGAGE {
        // Near a diagonal, stay with the held direction instead of flickering between two.
        if let Some(h) = held.filter(|h| along(*h) + 0.15 >= along(strongest)) {
            return Some(h);
        }
        return Some(strongest);
    }
    held.filter(|h| along(*h) >= STICK_RELEASE)
}

/// Snapshot of gamepad state for one frame.
#[derive(Clone, Default, Debug)]
pub struct GamepadState {
    pub connected: bool,
    /// Buttons currently held down.
    pub buttons: HashSet<Button>,
    /// Buttons pressed this frame (edges, cleared each poll).
    pub just_pressed: Vec<Button>,
    pub left_stick: (f32, f32),
    pub dpad: (f32, f32),
    /// Exit chord (Mode+Start or L3+R3) held long enough this frame.
    pub exit_requested: bool,
    /// Name of the connected controller as reported by the OS (e.g. "Xbox Wireless Controller").
    pub controller_name: String,
    /// USB vendor id of the controller, when the OS reports one (used to tell brands apart).
    pub vendor_id: Option<u16>,
}

impl GamepadState {
    fn clear_edges(&mut self) {
        self.just_pressed.clear();
        self.exit_requested = false;
    }
}

/// GPUI global holding the live gamepad state. Updated every frame by the
/// polling task spawned in [`crate::ui::run`].
pub struct Gamepad {
    state: GamepadState,
    guide_start_since: Option<Instant>,
    l3r3_since: Option<Instant>,
    /// Direction the left stick is held in, and when it fires next.
    stick_held: Option<(Button, Instant)>,
}

impl Default for Gamepad {
    fn default() -> Self {
        Self::new()
    }
}

impl Global for Gamepad {}

impl Gamepad {
    pub fn new() -> Self {
        Self {
            state: GamepadState::default(),
            guide_start_since: None,
            l3r3_since: None,
            stick_held: None,
        }
    }

    /// Remember the connected controller's name and vendor so glyphs can match its brand.
    pub fn set_controller(&mut self, name: String, vendor_id: Option<u16>) {
        self.state.controller_name = name;
        self.state.vendor_id = vendor_id;
        self.state.connected = true;
    }

    /// Called by the foreground poll task once per frame.
    pub fn tick(&mut self, events: Vec<gilrs::Event>) {
        self.state.clear_edges();

        {
            for event in events {
                match event.event {
                    EventType::ButtonPressed(btn, _) => {
                        self.state.buttons.insert(btn);
                        self.state.just_pressed.push(btn);
                    }
                    EventType::ButtonReleased(btn, _) => {
                        self.state.buttons.remove(&btn);
                    }
                    // A held D-pad keeps moving the selection; held face buttons must not
                    // fire again (a held A would launch twice).
                    EventType::ButtonRepeated(btn, _) => {
                        if matches!(
                            btn,
                            Button::DPadUp | Button::DPadDown | Button::DPadLeft | Button::DPadRight
                        ) {
                            self.state.just_pressed.push(btn);
                        }
                    }
                    EventType::AxisChanged(axis, value, _) => {
                        match axis {
                            Axis::LeftStickX => self.state.left_stick.0 = value,
                            Axis::LeftStickY => self.state.left_stick.1 = value,
                            Axis::DPadX => {
                                let prev = self.state.dpad.0;
                                self.state.dpad.0 = value;
                                if value <= -0.5 && prev > -0.5 {
                                    self.state.just_pressed.push(Button::DPadLeft);
                                } else if value >= 0.5 && prev < 0.5 {
                                    self.state.just_pressed.push(Button::DPadRight);
                                }
                            }
                            Axis::DPadY => {
                                let prev = self.state.dpad.1;
                                self.state.dpad.1 = value;
                                if value >= 0.5 && prev < 0.5 {
                                    self.state.just_pressed.push(Button::DPadUp);
                                } else if value <= -0.5 && prev > -0.5 {
                                    self.state.just_pressed.push(Button::DPadDown);
                                }
                            }
                            _ => {}
                        }
                    }
                    EventType::Connected => self.state.connected = true,
                    EventType::Disconnected => {
                        // No release events follow: let go of everything the pad held.
                        self.state.connected = false;
                        self.state.buttons.clear();
                        self.state.left_stick = (0.0, 0.0);
                        self.state.dpad = (0.0, 0.0);
                    }
                    _ => {}
                }
            }
        }

        let now = Instant::now();
        self.tick_stick(now);

        // Exit chord: Guide (Mode) + Start, or L3 + R3, held 1.5s.
        let guide_start = self.state.buttons.contains(&Button::Mode)
            && self.state.buttons.contains(&Button::Start);
        if guide_start {
            self.guide_start_since.get_or_insert(now);
            if self
                .guide_start_since
                .map(|t| t.elapsed() >= EXIT_CHORD_HOLD)
                .unwrap_or(false)
            {
                self.state.exit_requested = true;
            }
        } else {
            self.guide_start_since = None;
        }

        let l3r3 = self.state.buttons.contains(&Button::LeftThumb)
            && self.state.buttons.contains(&Button::RightThumb);
        if l3r3 {
            self.l3r3_since.get_or_insert(now);
            if self.l3r3_since.map(|t| t.elapsed() >= EXIT_CHORD_HOLD).unwrap_or(false) {
                self.state.exit_requested = true;
            }
        } else {
            self.l3r3_since = None;
        }
    }

    /// Turn the left stick into D-pad presses, so one stick push moves the selection once
    /// and holding it repeats.
    fn tick_stick(&mut self, now: Instant) {
        let held = self.stick_held.map(|(dir, _)| dir);
        let dir = stick_direction(self.state.left_stick, held);
        self.stick_held = match (dir, self.stick_held) {
            (None, _) => None,
            (Some(d), Some((h, next))) if d == h => {
                if now < next {
                    Some((h, next))
                } else {
                    self.state.just_pressed.push(d);
                    Some((d, now + REPEAT_EVERY))
                }
            }
            (Some(d), _) => {
                self.state.just_pressed.push(d);
                Some((d, now + REPEAT_AFTER))
            }
        };
    }

    /// True while an exit chord is timed or the stick is held: the poller must keep
    /// ticking even when the pad sends no new events.
    pub fn needs_tick(&self) -> bool {
        self.guide_start_since.is_some() || self.l3r3_since.is_some() || self.stick_held.is_some()
    }

    pub fn state(&self) -> &GamepadState {
        &self.state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stick_up_is_positive_y() {
        assert_eq!(stick_direction((0.0, 1.0), None), Some(Button::DPadUp));
        assert_eq!(stick_direction((0.0, -1.0), None), Some(Button::DPadDown));
        assert_eq!(stick_direction((1.0, 0.0), None), Some(Button::DPadRight));
        assert_eq!(stick_direction((-1.0, 0.0), None), Some(Button::DPadLeft));
    }

    #[test]
    fn resting_or_drifting_stick_does_nothing() {
        assert_eq!(stick_direction((0.0, 0.0), None), None);
        assert_eq!(stick_direction((0.2, -0.28), None), None);
        // Not enough to start a move, enough to keep one going.
        assert_eq!(stick_direction((0.4, 0.0), None), None);
        assert_eq!(stick_direction((0.4, 0.0), Some(Button::DPadRight)), Some(Button::DPadRight));
        assert_eq!(stick_direction((0.2, 0.0), Some(Button::DPadRight)), None);
    }

    #[test]
    fn diagonal_keeps_the_held_direction() {
        assert_eq!(stick_direction((0.70, 0.72), Some(Button::DPadRight)), Some(Button::DPadRight));
        assert_eq!(stick_direction((0.30, 0.90), Some(Button::DPadRight)), Some(Button::DPadUp));
    }

    #[test]
    fn held_stick_moves_once_then_repeats() {
        let mut gp = Gamepad::new();
        let t0 = Instant::now();
        gp.state.left_stick = (0.0, -1.0);
        let mut fired = Vec::new();
        for ms in (0..=700).step_by(10) {
            gp.state.just_pressed.clear();
            gp.tick_stick(t0 + Duration::from_millis(ms));
            if gp.state.just_pressed.contains(&Button::DPadDown) {
                fired.push(ms);
            }
        }
        assert_eq!(fired, vec![0, 400, 510, 620]);
        assert!(gp.needs_tick());
        gp.state.left_stick = (0.0, 0.0);
        gp.tick_stick(t0 + Duration::from_millis(710));
        assert!(!gp.needs_tick());
    }
}
