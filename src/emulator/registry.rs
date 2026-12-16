//! Headless/fullscreen CLI profiles for supported emulators.
use crate::core::models::EmulatorEngine;

pub fn default_profiles() -> Vec<EmulatorEngine> {
    let mut profiles = base_profiles();
    // Prefer the copy Nano installed itself.
    for p in &mut profiles {
        if let Some(exe) = crate::emulator::installer::installed_exe(&p.id) {
            p.exe_path = exe.to_string_lossy().to_string();
        }
    }
    profiles
}

fn base_profiles() -> Vec<EmulatorEngine> {
    vec![
        EmulatorEngine {
            id: "pcsx2".into(),
            name: "PCSX2 Qt".into(),
            platform: "PS2".into(),
            exe_path: crate::emulator::installer::default_exe_name("pcsx2"),
            version: None,
            launch_args: "-batch -fullscreen -nogui -- {rom_path}".into(),
            saves_dir: "saves/ps2".into(),
            states_dir: "saves/ps2/states".into(),
        },
        EmulatorEngine {
            id: "ppsspp".into(),
            name: "PPSSPP".into(),
            platform: "PSP".into(),
            exe_path: crate::emulator::installer::default_exe_name("ppsspp"),
            version: None,
            launch_args: "--fullscreen --escape-exit {rom_path}".into(),
            saves_dir: "saves/psp".into(),
            states_dir: "saves/psp/states".into(),
        },
    ]
}
