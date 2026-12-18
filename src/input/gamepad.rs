//! Controller input via gilrs, bridged into GPUI as a global.
//! Polls gamepads on a foreground task and exposes button/axis state plus
//! a Guide + Start (Mode + Start) or L3 + R3 exit chord held for 1.5s.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use gilrs::{Axis, EventType};
use gpui_kit::Global;

pub use gilrs::Button;

const EXIT_CHORD_HOLD: Duration = Duration::from_millis(1500);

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
    last_poll: Instant,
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
            last_poll: Instant::now(),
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
                    EventType::Disconnected => self.state.connected = false,
                    _ => {}
                }
            }
        }

        let now = Instant::now();
        self.last_poll = now;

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

    /// True while an exit chord is being timed and the poller must keep ticking.
    pub fn chord_pending(&self) -> bool {
        self.guide_start_since.is_some() || self.l3r3_since.is_some()
    }

    pub fn state(&self) -> &GamepadState {
        &self.state
    }
}
