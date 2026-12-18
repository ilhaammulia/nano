//! Auto-patches emulator .ini files before launch to suppress popups/menus:
//! EnableAutoUpdate = false, SetupWizardCompleted = true, Slot1_Type = Folder.
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};

/// Keys required for PCSX2.ini (under [PCSX2] section).
const PCSX2_KEYS: &[(&str, &str)] = &[
    ("EnableAutoUpdate", "false"),
    ("SetupWizardCompleted", "true"),
    ("Slot1_Type", "Folder"),
];

/// Keys required for PPSSPP.ini (under [Settings] / [Controls] sections).
const PPSSPP_KEYS: &[(&str, &str)] = &[
    ("EnableAutoUpdate", "false"),
    ("SetupWizardCompleted", "true"),
];

/// Parse an INI file into section -> key -> value.
fn parse_ini(content: &str) -> HashMap<String, HashMap<String, String>> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current_section = String::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();

        // Skip empty lines and comments.
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }

        // Section header: [SectionName]
        if line.starts_with('[') && line.ends_with(']') {
            current_section = line[1..line.len() - 1].trim().to_string();
            sections.entry(current_section.clone()).or_default();
            continue;
        }

        // key = value
        if let Some((key, value)) = line.split_once('=') {
            let key = key.trim();
            let value = value.trim();
            if !key.is_empty() {
                sections
                    .entry(current_section.clone())
                    .or_default()
                    .insert(key.to_string(), value.to_string());
            }
        }
    }

    sections
}

/// Serialize sections back to INI text.
fn serialize_ini(sections: &HashMap<String, HashMap<String, String>>) -> String {
    let mut out = String::new();
    for (section, keys) in sections {
        out.push_str(&format!("[{}]\n", section));
        for (key, value) in keys {
            out.push_str(&format!("{} = {}\n", key, value));
        }
        out.push('\n');
    }
    out
}

/// Apply `keys` to `sections`, creating the section if missing.
fn apply_keys(
    sections: &mut HashMap<String, HashMap<String, String>>,
    section: &str,
    keys: &[(&str, &str)],
) {
    let entry = sections.entry(section.to_string()).or_default();
    for (key, value) in keys {
        entry.insert(key.to_string(), value.to_string());
    }
}

/// Read `ini_path`, patch the required keys, and write back atomically.
fn patch_ini_file(ini_path: &str, section: &str, keys: &[(&str, &str)]) -> io::Result<()> {
    let content = fs::read_to_string(ini_path).unwrap_or_default();
    let mut sections = parse_ini(&content);
    apply_keys(&mut sections, section, keys);
    let new_content = serialize_ini(&sections);

    // Write atomically via a .tmp file then rename.
    let tmp_path = format!("{}.tmp", ini_path);
    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(new_content.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp_path, ini_path)?;
    Ok(())
}

/// Patch PCSX2.ini: disable auto-update, mark setup complete, use folder memcards.
pub fn patch_pcsx2_ini(ini_path: &str) -> io::Result<()> {
    patch_ini_file(ini_path, "PCSX2", PCSX2_KEYS)
}

/// Patch PPSSPP.ini: disable auto-update, suppress first-run wizard.
pub fn patch_ppsspp_ini(ini_path: &str) -> io::Result<()> {
    patch_ini_file(ini_path, "Settings", PPSSPP_KEYS)
}

/// Make PCSX2 keep a resume state when it is closed, so the next launch continues there.
pub fn enable_pcsx2_resume(ini_path: &str) -> io::Result<()> {
    patch_ini_file(ini_path, "EmuCore", &[("SaveStateOnShutdown", "true")])
}
