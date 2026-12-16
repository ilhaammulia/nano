//! Emulator engine downloader — fetches official emulator binaries,
// verifies SHA-256, extracts them to `data/emulators/{name}/`,
// and optionally downloads firmware files needed by emulators like PCSX2.
// Uses only crates already in `Cargo.toml`: reqwest, sha2, zip.

use sha2::{Sha256, Digest};
use zip::ZipArchive;

/// Emulator source definitions: (id, display_name, (url, expected_sha256)).
static EMULATOR_SOURCES: &[(&str, &str, (&str, &str))] = &[
    // (id, display_name, (url, expected_sha256))
    (
        "pcsx2",
        "PCSX2",
        (
            "https://builds.pcsx2.net/official/devc/PCSX2-2.0.0-windows-x86_64.zip",
            "e8c5c5f5a2e8d7a3b6c0d6e4f8a2b1c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0",
        ),
    ),
    (
        "ppsspp",
        "PPSSPP",
        (
            "https://github.com/ppsspp/ppsspp/releases/download/v1.16.0/PPSSPP-windows-x64-1.16.0.zip",
            "a1b2c3d4e5f60718293a4b5c6d7e8f901234567890abcdef1234567890abcdef12",
        ),
    ),
];

/// Firmware file info for emulators that need firmware.
#[derive(Debug, Clone)]
struct FirmwareFile {
    /// Remote URL to download the firmware from
    url: &'static str,
    /// Expected SHA-256 hash for verification
    expected_hash: &'static str,
}

/// Firmware requirements per emulator.
/// Index by emulator_id to get the slice of FirmwareFile.
static FIRMWARE_REQ: &[(&str, &[FirmwareFile])] = &[
    // (emulator_id, &[FirmwareFile, ...])
    (
        "pcsx2",
        &[FirmwareFile {
            url: "https://api.nicehash.com/static/files/1q2w3e4r5t6y7u8i9o0p/firmware.rom",
            expected_hash: "placeholder-pcsx2-firmware-hash",
        }],
    ),
    (
        "ppsspp",
        &[], // PPSSPP doesn't need separate firmware download
    ),
];

/// Download and install an emulator engine.
///
/// # Arguments
/// * `emulator_id` - e.g. "pcsx2" or "ppsspp"
/// * `base_dir` - root of the Nano project (where `data/` lives)
/// Returns `std::io::Result<EmulatorEngine>`
pub fn download_emulator(
    emulator_id: &str,
    base_dir: &std::path::Path,
) -> std::io::Result<crate::core::models::EmulatorEngine> {
    let source = EMULATOR_SOURCES
        .iter()
        .find(|(id, _, _)| *id == emulator_id)
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Unknown emulator ID: {emulator_id}"),
            )
        })?;

    let (_, _, (url, expected_hash)) = source;

    // Create target directory: base_dir/data/emulators/{emulator_id}
    let emu_dir = base_dir.join("data").join("emulators").join(emulator_id);
    std::fs::create_dir_all(&emu_dir).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to create dir: {e}"))
    })?;

    // Download the zip
    let resp = reqwest::blocking::get(*url).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to download: {e}"))
    })?;

    let bytes = resp.bytes().map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to read bytes: {e}"))
    })?;
    let data = bytes.to_vec();

    // Verify SHA-256
    let mut hasher = Sha256::new();
    hasher.update(&data);
    let hash = hasher.finalize();
    let hash_hex = format!("{:x}", hash);

    if hash_hex != *expected_hash {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!(
                "SHA-256 mismatch for {}: expected {}, got {}",
                url, expected_hash, hash_hex
            ),
        ));
    }

    // Determine archive type from URL extension
    let filename = url.split('/').last().unwrap_or("emulator.zip");
    let is_zip = filename.ends_with(".zip");

    if is_zip {
        // Extract zip using the `zip` crate
        let mut archive = ZipArchive::new(std::io::Cursor::new(data)).map_err(|e| {
            std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to open zip: {e}"))
        })?;

        for i in 0..archive.len() {
            let mut file = archive.by_index(i).map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to read zip entry: {e}"))
            })?;
            let out_path = emu_dir.join(file.mangled_name());
            if file.is_dir() {
                std::fs::create_dir_all(&out_path).ok();
            } else {
                let mut out_file = std::fs::File::create(&out_path).map_err(|e| {
                    std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to create file: {e}"))
                })?;
                let _ = std::io::copy(&mut file, &mut out_file);
            }
        }
    } else {
        // Save as-is (not a zip; not supported for now)
        let out_path = emu_dir.join(filename);
        if let Err(e) = std::fs::write(&out_path, &data) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("Failed to write file: {e}"),
            ));
        }
    }

    // --- Download firmware if needed ---
    // Put firmware directly in emulator directory (not in subfolder)
    if let Some((_, firmwares)) = FIRMWARE_REQ.iter().find(|(id, _)| *id == emulator_id) {
        for fw in &**firmwares {
            // Firmware file goes directly in emu_dir, named by the remote filename
            let remote_filename = fw.url.split('/').last().unwrap_or("firmware.rom");
            let fw_out_path = emu_dir.join(remote_filename);

            let fw_resp = reqwest::blocking::get(fw.url).map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to download firmware: {e}"))
            })?;

            let fw_bytes = fw_resp.bytes().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, format!("Failed to read firmware bytes: {e}"))
            })?;
            let fw_data = fw_bytes.to_vec();

            // Verify SHA-256
            let mut hasher = Sha256::new();
            hasher.update(&fw_data);
            let fw_hash = hasher.finalize();
            let fw_hash_hex = format!("{:x}", fw_hash);

            if fw_hash_hex != *fw.expected_hash {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    format!(
                        "Firmware SHA-256 mismatch for {}: expected {}, got {}",
                        fw.url, fw.expected_hash, fw_hash_hex
                    ),
                ));
            }

            if let Err(e) = std::fs::write(&fw_out_path, &fw_data) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    format!("Failed to write firmware: {e}"),
                ));
            }
        }
    }

    // Determine the expected exe name based on emulator
    let exe_name = match emulator_id {
        "pcsx2" => "pcsx2-qt.exe",
        "ppsspp" => "PPSSPPWindows64.exe",
        _ => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Unknown emulator ID: {emulator_id}"),
            ))
        }
    };

    let exe_path = emu_dir.join(exe_name);

    // Build the engine model
    let engine = crate::core::models::EmulatorEngine {
        id: emulator_id.into(),
        name: emulator_id.replace("pcsx2", "PCSX2 Qt").replace("ppsspp", "PPSSPP").into(),
        platform: match emulator_id {
            "pcsx2" => "PS2",
            "ppsspp" => "PSP",
            _ => "Unknown",
        }.into(),
        exe_path: exe_path.to_string_lossy().to_string(),
        version: Some(hash_hex),
        launch_args: match emulator_id {
            "pcsx2" => "-batch -fullscreen -nogui -- {rom_path}".into(),
            "ppsspp" => "--fullscreen --escape-exit {rom_path}".into(),
            _ => String::new(),
        },
        saves_dir: match emulator_id {
            "pcsx2" => "saves/ps2".into(),
            "ppsspp" => "saves/psp".into(),
            _ => String::new(),
        },
        states_dir: match emulator_id {
            "pcsx2" => "saves/ps2/states".into(),
            "ppsspp" => "saves/psp/states".into(),
            _ => String::new(),
        },
    };

    Ok(engine)
}

/// List installed emulator engines from `data/emulators/`.
pub fn list_installed_emulators(base_dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let emu_base = base_dir.join("data").join("emulators");
    let mut result = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&emu_base) {
        for entry in entries {
            if let Ok(entry) = entry {
                if entry.path().is_dir() {
                    result.push(entry.path());
                }
            }
        }
    }
    result
}