//! Nano - standalone console-grade emulator launcher.
//! Target: Windows Desktop & Handhelds. Stack: Rust + GPUI (DirectX 11/12).

// Phases 1-4 are scaffolded but not all wired into the UI yet. Keep this allow
// until each module is connected; remove it then to surface real dead code.
#![allow(dead_code)]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod application;
mod core;
mod domain;
mod emulator;
mod infrastructure;
mod rom;
mod discord;
mod retroachievements;
mod sync;
mod input;
mod ui;
mod updater;

fn main() {
    // Phase 1: GPUI borderless fullscreen window, ThemeEngine, gamepad bridge.
    ui::run();
}
