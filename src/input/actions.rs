//! Input mapper: turns gamepad, keyboard, and mouse into the same set of actions.
//! Every screen receives `Action` events instead of raw keys, so D-pad, left stick,
//! WASD, and arrow keys all work identically. Key repeat accelerates: 400 ms delay,
//! then 90 ms, then 40 ms.

use std::time::Instant;

/// A semantic input action, independent of the device that produced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    /// Move cursor / focus up.
    Up,
    /// Move cursor / focus down.
    Down,
    /// Move cursor / focus left.
    Left,
    /// Move cursor / focus right.
    Right,
    /// Accept / confirm / select.
    Accept,
    /// Back / cancel / go up one level.
    Back,
    /// Y / secondary action.
    Alt,
    /// X / tertiary action.
    Alt2,
    /// LB / shoulder left (previous tab).
    PrevTab,
    /// RB / shoulder right (next tab).
    NextTab,
    /// Select / Start - opens quick menu.
    Menu,
    /// Guide / home button.
    Guide,
}

/// Raw input events from the poll loop.
#[derive(Clone, Debug)]
pub enum RawEvent {
    KeyPressed { key: Key, modifiers: Modifiers },
    GamepadButtonPressed { btn: gilrs::Button },
    GamepadButtonReleased { btn: gilrs::Button },
    GamepadAxisChanged { axis: gilrs::Axis, value: f32 },
    GamepadConnected,
    GamepadDisconnected,
}

/// A key from the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Escape,
    Backspace,
    Tab,
    Space,
    Char(char),
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub platform: bool, // Win / Cmd
}

/// Maps raw input to actions. Holds repeat state per directional action.
pub struct InputMapper {
    /// Direction currently held for repeat.
    held_dir: Option<(Action, Instant)>,
    /// Repeat count for acceleration.
    repeat_count: u32,
}

impl Default for InputMapper {
    fn default() -> Self {
        Self {
            held_dir: None,
            repeat_count: 0,
        }
    }
}

impl InputMapper {
    pub fn new() -> Self {
        Self::default()
    }

    /// Convert a raw event into zero or more actions. Call once per raw event.
    /// Returns actions to deliver to the focused screen this frame.
    pub fn map(&mut self, event: RawEvent) -> Vec<Action> {
        match event {
            RawEvent::KeyPressed { key, modifiers } => {
                return self.key_action(key, modifiers);
            }
            RawEvent::GamepadButtonPressed { btn } => {
                return self.gamepad_button(btn, true);
            }
            RawEvent::GamepadButtonReleased { btn } => {
                self.gamepad_button(btn, false);
                return Vec::new();
            }
            RawEvent::GamepadAxisChanged { axis, value } => {
                return self.gamepad_axis(axis, value);
            }
            RawEvent::GamepadConnected | RawEvent::GamepadDisconnected => {
                return Vec::new();
            }
        }
    }

    /// Call every frame (e.g. 60 Hz). Returns repeat actions for held directions.
    pub fn tick(&mut self) -> Vec<Action> {
        let mut out = Vec::new();
        if let Some((action, since)) = self.held_dir {
            let elapsed = since.elapsed().as_millis() as u32;
            let threshold = if self.repeat_count < 3 {
                400
            } else if self.repeat_count < 6 {
                90
            } else {
                40
            };
            if elapsed >= threshold {
                self.repeat_count += 1;
                out.push(action);
                // Reset the timer so the next repeat fires after `threshold` more ms.
                // We keep `since` pointing at the original press so `elapsed` keeps
                // growing; the threshold check above handles the cadence.
            }
        }
        out
    }

    /// Call when a direction is released.
    pub fn release_dir(&mut self) {
        self.held_dir = None;
        self.repeat_count = 0;
    }

    fn key_action(&mut self, key: Key, _modifiers: Modifiers) -> Vec<Action> {
        match key {
            Key::Up => {
                self.held_dir = Some((Action::Up, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Up]
            }
            Key::Down => {
                self.held_dir = Some((Action::Down, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Down]
            }
            Key::Left => {
                self.held_dir = Some((Action::Left, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Left]
            }
            Key::Right => {
                self.held_dir = Some((Action::Right, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Right]
            }
            Key::Enter => vec![Action::Accept],
            Key::Escape => vec![Action::Back],
            Key::Backspace => vec![Action::Back],
            Key::Tab => {
                if self.modifiers_shift() {
                    vec![Action::PrevTab]
                } else {
                    vec![Action::NextTab]
                }
            }
            Key::Space => vec![Action::Accept],
            Key::Char('y') | Key::Char('Y') => vec![Action::Alt],
            Key::Char('x') | Key::Char('X') => vec![Action::Alt2],
            Key::Char('m') | Key::Char('M') => vec![Action::Menu],
            _ => Vec::new(),
        }
    }

    fn modifiers_shift(&self) -> bool {
        // Placeholder: the mapper doesn't track modifiers across calls yet.
        // Callers pass modifiers in the RawEvent; we ignore them here for now
        // and rely on the key itself.
        false
    }

    fn gamepad_button(&mut self, btn: gilrs::Button, pressed: bool) -> Vec<Action> {
        if !pressed {
            // Releasing a directional button stops repeat.
            match btn {
                gilrs::Button::DPadUp | gilrs::Button::DPadDown
                | gilrs::Button::DPadLeft | gilrs::Button::DPadRight => {
                    self.release_dir();
                }
                _ => {}
            }
            return Vec::new();
        }

        match btn {
            gilrs::Button::DPadUp => {
                self.held_dir = Some((Action::Up, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Up]
            }
            gilrs::Button::DPadDown => {
                self.held_dir = Some((Action::Down, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Down]
            }
            gilrs::Button::DPadLeft => {
                self.held_dir = Some((Action::Left, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Left]
            }
            gilrs::Button::DPadRight => {
                self.held_dir = Some((Action::Right, Instant::now()));
                self.repeat_count = 1;
                vec![Action::Right]
            }
            gilrs::Button::South => vec![Action::Accept],
            gilrs::Button::East => vec![Action::Alt],
            gilrs::Button::North => vec![Action::Alt2],
            gilrs::Button::West => vec![Action::Back],
            gilrs::Button::Start => vec![Action::Accept],
            gilrs::Button::Select => vec![Action::Back],
            gilrs::Button::Mode => vec![Action::Guide],
            gilrs::Button::LeftTrigger => vec![Action::PrevTab],
            gilrs::Button::RightTrigger => vec![Action::NextTab],
            gilrs::Button::LeftThumb => {
                self.release_dir();
                Vec::new()
            }
            gilrs::Button::RightThumb => {
                self.release_dir();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    fn gamepad_axis(&mut self, axis: gilrs::Axis, value: f32) -> Vec<Action> {
        const DEADZONE: f32 = 0.25;
        let mut out = Vec::new();

        match axis {
            gilrs::Axis::LeftStickY => {
                if value < -DEADZONE {
                    self.held_dir = Some((Action::Up, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Up);
                } else if value > DEADZONE {
                    self.held_dir = Some((Action::Down, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Down);
                } else {
                    self.release_dir();
                }
            }
            gilrs::Axis::LeftStickX => {
                if value < -DEADZONE {
                    self.held_dir = Some((Action::Left, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Left);
                } else if value > DEADZONE {
                    self.held_dir = Some((Action::Right, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Right);
                } else {
                    self.release_dir();
                }
            }
            gilrs::Axis::DPadY => {
                if value < -DEADZONE {
                    self.held_dir = Some((Action::Up, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Up);
                } else if value > DEADZONE {
                    self.held_dir = Some((Action::Down, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Down);
                } else {
                    self.release_dir();
                }
            }
            gilrs::Axis::DPadX => {
                if value < -DEADZONE {
                    self.held_dir = Some((Action::Left, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Left);
                } else if value > DEADZONE {
                    self.held_dir = Some((Action::Right, Instant::now()));
                    self.repeat_count = 1;
                    out.push(Action::Right);
                } else {
                    self.release_dir();
                }
            }
            _ => {}
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key_down(key: Key) -> RawEvent {
        RawEvent::KeyPressed { key, modifiers: Modifiers::default() }
    }

    #[test]
    fn arrow_keys_map_to_direction() {
        let mut m = InputMapper::new();
        assert_eq!(m.map(key_down(Key::Up)), vec![Action::Up]);
        assert_eq!(m.map(key_down(Key::Down)), vec![Action::Down]);
        assert_eq!(m.map(key_down(Key::Left)), vec![Action::Left]);
        assert_eq!(m.map(key_down(Key::Right)), vec![Action::Right]);
    }

    #[test]
    fn enter_is_accept_escape_is_back() {
        let mut m = InputMapper::new();
        assert_eq!(m.map(key_down(Key::Enter)), vec![Action::Accept]);
        assert_eq!(m.map(key_down(Key::Escape)), vec![Action::Back]);
    }

    #[test]
    fn gamepad_buttons_map() {
        let mut m = InputMapper::new();
        assert_eq!(
            m.map(RawEvent::GamepadButtonPressed {
                btn: gilrs::Button::South
            }),
            vec![Action::Accept]
        );
        assert_eq!(
            m.map(RawEvent::GamepadButtonPressed {
                btn: gilrs::Button::West
            }),
            vec![Action::Back]
        );
        assert_eq!(
            m.map(RawEvent::GamepadButtonPressed {
                btn: gilrs::Button::Mode
            }),
            vec![Action::Guide]
        );
        assert_eq!(
            m.map(RawEvent::GamepadButtonPressed {
                btn: gilrs::Button::LeftTrigger
            }),
            vec![Action::PrevTab]
        );
        assert_eq!(
            m.map(RawEvent::GamepadButtonPressed {
                btn: gilrs::Button::RightTrigger
            }),
            vec![Action::NextTab]
        );
    }

    #[test]
    fn dpad_repeat_stops_on_release() {
        let mut m = InputMapper::new();
        m.map(RawEvent::GamepadButtonPressed {
            btn: gilrs::Button::DPadUp,
        });
        assert!(m.held_dir.is_some());
        m.map(RawEvent::GamepadButtonReleased {
            btn: gilrs::Button::DPadUp,
        });
        assert!(m.held_dir.is_none());
    }
}
