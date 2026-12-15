//! Nano - standalone console-grade emulator launcher.
//! Target: Windows Desktop & Handhelds. Stack: Rust + GPUI (DirectX 11/12).

mod core;
mod emulator;
mod rom;
mod sync;
mod input;
mod ui;

fn main() {
    // Phase 1: GPUI borderless fullscreen window, ThemeEngine, gamepad bridge.
    ui::run();
}
