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
        EmulatorEngine {
            id: "azahar".into(),
            name: "Azahar".into(),
            platform: "3DS".into(),
            exe_path: crate::emulator::installer::default_exe_name("azahar"),
            version: None,
            launch_args: "-f {rom_path}".into(),
            saves_dir: "saves/3ds".into(),
            states_dir: "saves/3ds/states".into(),
        },
        EmulatorEngine {
            id: "duckstation".into(),
            name: "DuckStation".into(),
            platform: "PS1".into(),
            exe_path: crate::emulator::installer::default_exe_name("duckstation"),
            version: None,
            launch_args: "-batch -fullscreen -nogui -- {rom_path}".into(),
            saves_dir: "saves/ps1".into(),
            states_dir: "saves/ps1/states".into(),
        },
        EmulatorEngine {
            id: "dolphin".into(),
            name: "Dolphin".into(),
            platform: "GC".into(),
            exe_path: crate::emulator::installer::default_exe_name("dolphin"),
            version: None,
            launch_args: "-b -e {rom_path}".into(),
            saves_dir: "saves/gc".into(),
            states_dir: "saves/gc/states".into(),
        },
    ]
}

/// Can this emulator be started right now? True for an installed copy (absolute path) or a
/// program found on PATH.
pub fn is_available(engine: &EmulatorEngine) -> bool {
    let path = std::path::Path::new(&engine.exe_path);
    if path.is_absolute() || path.components().count() > 1 {
        return path.exists();
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(path).exists()))
        .unwrap_or(false)
}
