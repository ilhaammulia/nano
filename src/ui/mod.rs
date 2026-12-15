pub mod theme;
pub mod views;
pub mod components;

use theme::ThemeEngine;

pub fn run() {
    let engine = ThemeEngine::load_builtin();
    let _active = engine.active();
    // Phase 1: create borderless fullscreen GPUI window here.
    println!("Nano {} (GPUI shell)", env!("CARGO_PKG_VERSION"));
}
