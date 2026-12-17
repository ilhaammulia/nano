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

/// Detect the controller type from a gilrs device name.
pub fn detect_controller_type(name: &str) -> ControllerType {
    let n = name.to_lowercase();
    if n.contains("xbox") || n.contains("xinput") {
        ControllerType::Xbox
    } else if n.contains("dualsense") || n.contains("dualshock") || n.contains("playstation") {
        ControllerType::PlayStation
    } else if n.contains("switch") || n.contains("pro controller") || n.contains("joy-con") {
        ControllerType::Nintendo
    } else if n.contains("keyboard") {
        ControllerType::Keyboard
    } else {
        ControllerType::Unknown
    }
}

/// Return the glyph chip label for a logical button given the controller type.
pub fn glyph_for(button: Button, ty: ControllerType) -> &'static str {
    match ty {
        ControllerType::PlayStation => match button {
            Button::South => "×",   // Cross = A
            Button::East => "□",    // Square = X
            Button::West => "○",    // Circle = B
            Button::North => "△",   // Triangle = Y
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
            Button::South => "A",
            Button::East => "X",
            Button::West => "B",
            Button::North => "Y",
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
            Button::East => "X",
            Button::West => "B",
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

/// Glyph for the "back / cancel" action (B / Circle / B).
pub fn back_glyph(ty: ControllerType) -> &'static str {
    glyph_for(Button::West, ty)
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
