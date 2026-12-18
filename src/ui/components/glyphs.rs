//! Controller glyph mapping: detect the connected controller type from its gilrs
//! name and return the matching icon for each logical button (A/Cross, B/Circle,
//! X/Square, Y/Triangle, LB/L1, RB/R1, LT/L2, RT/R2, Start/Options, Guide/PS,
//! Select/Create).

use crate::input::gamepad::Button;

/// Kind of controller currently connected, detected from its device name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ControllerType {
    #[default]
    Unknown,
    Xbox,
    PlayStation,
    Nintendo,
    Keyboard,
}

/// USB vendor ids of the console makers.
const VENDOR_SONY: u16 = 0x054c;
const VENDOR_NINTENDO: u16 = 0x057e;
const VENDOR_MICROSOFT: u16 = 0x045e;

/// Detect the controller type from a gilrs device name.
pub fn detect_controller_type(name: &str) -> ControllerType {
    let n = name.to_lowercase();
    if n.contains("xbox") || n.contains("xinput") || n.contains("x-box") {
        ControllerType::Xbox
    } else if n.contains("dualsense")
        || n.contains("dualshock")
        || n.contains("playstation")
        || n.contains("ps5")
        || n.contains("ps4")
        || n.contains("ps3")
        || n.contains("sony")
        // Windows and SDL report both Sony pads as just "Wireless Controller".
        || n.contains("wireless controller")
    {
        ControllerType::PlayStation
    } else if n.contains("switch")
        || n.contains("pro controller")
        || n.contains("joy-con")
        || n.contains("joycon")
        || n.contains("nintendo")
    {
        ControllerType::Nintendo
    } else if n.contains("keyboard") {
        ControllerType::Keyboard
    } else {
        ControllerType::Unknown
    }
}

/// Detect the controller type from the USB vendor id when the name says nothing.
pub fn detect_from_vendor(vendor_id: Option<u16>) -> ControllerType {
    match vendor_id {
        Some(VENDOR_SONY) => ControllerType::PlayStation,
        Some(VENDOR_NINTENDO) => ControllerType::Nintendo,
        Some(VENDOR_MICROSOFT) => ControllerType::Xbox,
        _ => ControllerType::Unknown,
    }
}

/// The glyph set for the controller in `state`: by name first, then by vendor.
pub fn current_type(state: &crate::input::gamepad::GamepadState) -> ControllerType {
    match detect_controller_type(&state.controller_name) {
        ControllerType::Unknown => detect_from_vendor(state.vendor_id),
        known => known,
    }
}

/// Return the glyph chip label for a logical button given the controller type.
pub fn glyph_for(button: Button, ty: ControllerType) -> &'static str {
    match ty {
        ControllerType::PlayStation => match button {
            Button::South => "×",   // Cross (bottom)
            Button::East => "○",    // Circle (right)
            Button::West => "□",    // Square (left)
            Button::North => "△",   // Triangle (top)
            Button::LeftTrigger => "L1",
            Button::RightTrigger => "R1",
            Button::LeftTrigger2 => "L2",
            Button::RightTrigger2 => "R2",
            Button::Start => "Options",
            Button::Select => "Create",
            Button::Mode => "PS",
            Button::LeftThumb => "L3",
            Button::RightThumb => "R3",
            _ => "?",
        },
        ControllerType::Nintendo => match button {
            // Nintendo face buttons are positional: bottom is B, right is A.
            Button::South => "B",
            Button::East => "A",
            Button::West => "Y",
            Button::North => "X",
            Button::LeftTrigger => "L",
            Button::RightTrigger => "R",
            Button::LeftTrigger2 => "ZL",
            Button::RightTrigger2 => "ZR",
            Button::Start => "+",
            Button::Select => "-",
            Button::Mode => "Home",
            Button::LeftThumb => "L3",
            Button::RightThumb => "R3",
            _ => "?",
        },
        ControllerType::Xbox | ControllerType::Unknown | ControllerType::Keyboard => match button {
            Button::South => "A",
            Button::East => "B",
            Button::West => "X",
            Button::North => "Y",
            Button::LeftTrigger => "LB",
            Button::RightTrigger => "RB",
            Button::LeftTrigger2 => "LT",
            Button::RightTrigger2 => "RT",
            Button::Start => "Start",
            Button::Select => "Back",
            Button::Mode => "Guide",
            Button::LeftThumb => "L3",
            Button::RightThumb => "R3",
            _ => "?",
        },
    }
}

/// Glyph for the "accept / confirm" action (A / Cross / A).
pub fn accept_glyph(ty: ControllerType) -> &'static str {
    glyph_for(Button::South, ty)
}

/// Glyph for the "back / cancel" action (B / Circle / East button).
pub fn back_glyph(ty: ControllerType) -> &'static str {
    glyph_for(Button::East, ty)
}

/// Turn a hint key written for Xbox ("A", "B", "X", "Y", "LB RB", "≡") into the
/// glyph the connected controller shows. Unknown keys are returned unchanged.
pub fn hint_key_glyph(key: &str, ty: ControllerType) -> String {
    match key {
        "A" => accept_glyph(ty).to_string(),
        "B" => back_glyph(ty).to_string(),
        "X" => glyph_for(Button::West, ty).to_string(),
        "Y" => glyph_for(Button::North, ty).to_string(),
        "LB RB" => format!("{} {}", lb_glyph(ty), rb_glyph(ty)),
        "LT RT" => match ty {
            ControllerType::PlayStation => "L2 R2".to_string(),
            ControllerType::Nintendo => "ZL ZR".to_string(),
            _ => "LT RT".to_string(),
        },
        "≡" => start_glyph(ty).to_string(),
        other => other.to_string(),
    }
}

/// Glyph for the "guide / home" action.
pub fn guide_glyph(ty: ControllerType) -> &'static str {
    glyph_for(Button::Mode, ty)
}

/// Glyph for the "start / menu" action.
pub fn start_glyph(ty: ControllerType) -> &'static str {
    glyph_for(Button::Start, ty)
}

/// Glyph for the shoulder "previous tab" (LB / L1 / L).
pub fn lb_glyph(ty: ControllerType) -> &'static str {
    glyph_for(Button::LeftTrigger, ty)
}

/// Glyph for the shoulder "next tab" (RB / R1 / R).
pub fn rb_glyph(ty: ControllerType) -> &'static str {
    glyph_for(Button::RightTrigger, ty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_controller_brand_from_name() {
        assert_eq!(detect_controller_type("Xbox Wireless Controller"), ControllerType::Xbox);
        assert_eq!(detect_controller_type("DualSense Wireless Controller"), ControllerType::PlayStation);
        assert_eq!(detect_controller_type("Nintendo Switch Pro Controller"), ControllerType::Nintendo);
        assert_eq!(detect_controller_type("Some Pad"), ControllerType::Unknown);
    }

    #[test]
    fn xbox_face_buttons_sit_where_the_pad_has_them() {
        // East (right) is B and West (left) is X on an Xbox pad.
        assert_eq!(back_glyph(ControllerType::Xbox), "B");
        assert_eq!(hint_key_glyph("B", ControllerType::Xbox), "B");
        assert_eq!(hint_key_glyph("X", ControllerType::Xbox), "X");
        assert_eq!(hint_key_glyph("Y", ControllerType::Xbox), "Y");
        // With nothing connected the Xbox letters show.
        assert_eq!(hint_key_glyph("X", ControllerType::Unknown), "X");
    }

    #[test]
    fn hints_for_every_pad_cover_the_four_face_buttons() {
        let ps = ControllerType::PlayStation;
        assert_eq!(hint_key_glyph("X", ps), "□");
        assert_eq!(hint_key_glyph("Y", ps), "△");
        let ns = ControllerType::Nintendo;
        assert_eq!(hint_key_glyph("X", ns), "Y");
        assert_eq!(hint_key_glyph("Y", ns), "X");
        assert_eq!(hint_key_glyph("≡", ns), "+");
    }

    #[test]
    fn detects_by_vendor_when_the_name_is_generic() {
        assert_eq!(detect_controller_type("Gamepad"), ControllerType::Unknown);
        assert_eq!(detect_from_vendor(Some(0x054c)), ControllerType::PlayStation);
        assert_eq!(detect_from_vendor(Some(0x057e)), ControllerType::Nintendo);
        assert_eq!(detect_from_vendor(Some(0x045e)), ControllerType::Xbox);
        assert_eq!(detect_from_vendor(None), ControllerType::Unknown);
        assert_eq!(detect_controller_type("Wireless Controller"), ControllerType::PlayStation);
        assert_eq!(detect_controller_type("PS5 Controller"), ControllerType::PlayStation);
    }

    #[test]
    fn playstation_back_is_circle_and_accept_is_cross() {
        assert_eq!(back_glyph(ControllerType::PlayStation), "○");
        assert_eq!(accept_glyph(ControllerType::PlayStation), "×");
    }

    #[test]
    fn nintendo_bottom_button_is_b() {
        assert_eq!(accept_glyph(ControllerType::Nintendo), "B");
        assert_eq!(back_glyph(ControllerType::Nintendo), "A");
    }

    #[test]
    fn hint_keys_follow_the_connected_controller() {
        assert_eq!(hint_key_glyph("A", ControllerType::Xbox), "A");
        assert_eq!(hint_key_glyph("A", ControllerType::PlayStation), "×");
        assert_eq!(hint_key_glyph("LB RB", ControllerType::PlayStation), "L1 R1");
        assert_eq!(hint_key_glyph("↑ ↓", ControllerType::PlayStation), "↑ ↓");
    }
}
