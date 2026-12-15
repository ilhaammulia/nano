//! Headless/fullscreen CLI profiles for supported emulators.
use crate::core::models::EmulatorEngine;

pub fn default_profiles() -> Vec<EmulatorEngine> {
    vec![
        EmulatorEngine {
            id: "pcsx2".into(),
            name: "PCSX2 Qt".into(),
            platform: "PS2".into(),
            exe_path: "pcsx2-qt.exe".into(),
            version: None,
            launch_args: "-batch -fullscreen -nogui -- {rom_path}".into(),
            saves_dir: "saves/ps2".into(),
            states_dir: "saves/ps2/states".into(),
        },
        EmulatorEngine {
            id: "ppsspp".into(),
            name: "PPSSPP".into(),
            platform: "PSP".into(),
            exe_path: "PPSSPPWindows64.exe".into(),
            version: None,
            launch_args: "--fullscreen --escape-exit {rom_path}".into(),
            saves_dir: "saves/psp".into(),
            states_dir: "saves/psp/states".into(),
        },
    ]
}
