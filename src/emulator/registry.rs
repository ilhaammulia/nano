//! Headless/fullscreen CLI profiles for supported emulators.
use crate::core::models::EmulatorEngine;

/// Names of one supported emulator and the console it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmulatorInfo {
    pub id: &'static str,
    pub name: &'static str,
    /// Platform tag stored with each game.
    pub platform: &'static str,
    /// Short console name for tabs and chips.
    pub short: &'static str,
    /// Full console name.
    pub console: &'static str,
}

const fn info(
    id: &'static str,
    name: &'static str,
    platform: &'static str,
    short: &'static str,
    console: &'static str,
) -> EmulatorInfo {
    EmulatorInfo { id, name, platform, short, console }
}

/// Every supported emulator, in the order all menus show them. Menus, filters and texts read
/// this list, so a new emulator shows up everywhere.
pub const EMULATORS: [EmulatorInfo; 6] = [
    info("pcsx2", "PCSX2", "PS2", "PS2", "PlayStation 2"),
    info("duckstation", "DuckStation", "PS1", "PS1", "PlayStation 1"),
    info("ppsspp", "PPSSPP", "PSP", "PSP", "PlayStation Portable"),
    info("dolphin", "Dolphin", "GC", "GameCube", "Nintendo GameCube"),
    info("azahar", "Azahar", "3DS", "3DS", "Nintendo 3DS"),
    info("tinydroid", "Tinydroid", "Android", "Android", "Android"),
];

/// The emulator that runs games with this platform tag.
pub fn for_platform(platform: &str) -> Option<&'static EmulatorInfo> {
    EMULATORS.iter().find(|e| e.platform.eq_ignore_ascii_case(platform.trim()))
}

/// Short console name for a platform tag; an unknown tag is shown as it is.
pub fn short_name(platform: &str) -> &str {
    for_platform(platform).map_or(platform, |e| e.short)
}

/// Full console name for a platform tag; an unknown tag is shown as it is.
pub fn console_name(platform: &str) -> &str {
    for_platform(platform).map_or(platform, |e| e.console)
}

/// Emulators whose saves Nano lists, as text: "PCSX2, DuckStation, ... or Azahar".
/// Android apps keep their data in one private folder instead of save files.
pub fn save_emulators_text(last_word: &str) -> String {
    let names: Vec<&str> = EMULATORS.iter().filter(|e| e.id != "tinydroid").map(|e| e.name).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{}, {last_word} {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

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
            name: "PCSX2".into(),
            platform: "PS2".into(),
            exe_path: crate::emulator::installer::default_exe_name("pcsx2"),
            version: None,
            launch_args: "-batch -fullscreen -nogui -- {rom_path}".into(),
            saves_dir: "saves/ps2".into(),
            states_dir: "saves/ps2/states".into(),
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
            id: "dolphin".into(),
            name: "Dolphin".into(),
            platform: "GC".into(),
            exe_path: crate::emulator::installer::default_exe_name("dolphin"),
            version: None,
            launch_args: "-b -e {rom_path}".into(),
            saves_dir: "saves/gc".into(),
            states_dir: "saves/gc/states".into(),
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
            id: "tinydroid".into(),
            name: "Tinydroid".into(),
            platform: "Android".into(),
            exe_path: crate::emulator::installer::default_exe_name("tinydroid"),
            version: None,
            // No usage statistics and no debugging port. App data lives outside the emulator
            // folder, so reinstalling or removing Tinydroid keeps it.
            launch_args: "--no-stats --no-adb --data {app_data} {rom_path}".into(),
            saves_dir: "saves/android".into(),
            states_dir: "saves/android/states".into(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_launch_profiles() {
        let profiles = base_profiles();
        assert_eq!(profiles.len(), EMULATORS.len());
        for (p, e) in profiles.iter().zip(EMULATORS) {
            assert_eq!((p.id.as_str(), p.name.as_str(), p.platform.as_str()), (e.id, e.name, e.platform));
        }
    }

    #[test]
    fn platforms_read_naturally() {
        assert_eq!(console_name("PSP"), "PlayStation Portable");
        assert_eq!(console_name("gc"), "Nintendo GameCube");
        assert_eq!(short_name("GC"), "GameCube");
        assert_eq!(short_name("SNES"), "SNES");
        assert_eq!(save_emulators_text("and"), "PCSX2, DuckStation, PPSSPP, Dolphin, and Azahar");
    }
}
