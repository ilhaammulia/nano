//! Seamless process spawner: launch veil, CREATE_NO_WINDOW, Guide+Start exit chord.
use crate::core::models::EmulatorEngine;

pub fn launch(_engine: &EmulatorEngine, _rom_path: &str) -> std::io::Result<()> {
    // TODO Phase 2: spawn emulator with Win32 CREATE_NO_WINDOW, show launch veil,
    // watch gilrs for Guide+Start (or L3+R3 1.5s) to terminate and restore focus.
    Ok(())
}
