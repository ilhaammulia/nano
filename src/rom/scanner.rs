//! Recursive folder scan + ISO9660/UDF disc serial parser (SYSTEM.CNF / PARAM.SFO).
//!
//! Phase 3: reads embedded SYSTEM.CNF (PS2) / PARAM.SFO (PSP) from disc images
//! when reachable, falling back to a regex-cleaned filename.
use crate::rom::disc::{self, DiscInfo};
use std::fs;
use std::path::{Path, PathBuf};

/// Disc serial (e.g. "SLUS-20312", "ULUS-10041") extracted from a ROM path.
pub fn extract_serial(rom_path: &str) -> Option<String> {
    let path = Path::new(rom_path);

    // 0. Real disc metadata (PS1 / PS2 SYSTEM.CNF boot line, PSP DISC_ID).
    if let Some(DiscInfo { serial: Some(serial), .. }) = identify_disc(path) {
        return Some(serial);
    }

    // 1. Try embedded disc metadata first (SYSTEM.CNF / PARAM.SFO).
    if let Some(serial) = serial_from_image(path) {
        return Some(serial);
    }

    // 2. Fallback: regex-cleaned filename.
    serial_from_filename(path)
}

/// Scan the disc image for SYSTEM.CNF / PARAM.SFO text and extract a serial.
/// ISO9660 stores file contents contiguously, so a raw byte scan can find
/// embedded text without a full filesystem parser.
fn serial_from_image(path: &Path) -> Option<String> {
    // Disc images are multi-GB: only the first 16 MiB holds the file tables.
    let data = read_head(path, SCAN_LIMIT)?;

    // Look for SYSTEM.CNF content: "SLUS-XXXX" style serials near the string.
    if let Some(serial) = find_serial_pattern(&data) {
        return Some(serial);
    }

    None
}

/// Find a disc serial pattern (XXXX-XXXXX) in raw bytes. Single pass, no copying: the
/// buffer can be 16 MiB, so anything slower than linear freezes the app.
fn find_serial_pattern(data: &[u8]) -> Option<String> {
    let mut i = 0;
    while i < data.len() {
        // Only start at the beginning of a word.
        if data[i].is_ascii_uppercase() && (i == 0 || !data[i - 1].is_ascii_alphanumeric()) {
            let letters = data[i..].iter().take(6).take_while(|b| b.is_ascii_uppercase()).count();
            if (4..=5).contains(&letters) && data.get(i + letters) == Some(&b'-') {
                let d = i + letters + 1;
                if let Some(digits) = data.get(d..d + 5) {
                    let after = data.get(d + 5);
                    if digits.iter().all(|b| b.is_ascii_digit())
                        && after.map_or(true, |b| !b.is_ascii_alphanumeric())
                    {
                        return Some(format!(
                            "{}-{}",
                            String::from_utf8_lossy(&data[i..i + letters]),
                            String::from_utf8_lossy(digits)
                        ));
                    }
                }
            }
            i += letters.max(1);
        } else {
            i += 1;
        }
    }
    None
}

/// Try to parse a disc serial candidate starting at `slice`.
/// Serial format: 4-5 uppercase letters, hyphen, 5 digits (e.g. SLUS-20312).
#[cfg_attr(not(test), allow(dead_code))]
fn extract_serial_candidate(slice: &str) -> Option<String> {
    let bytes: Vec<char> = slice.chars().collect();
    if bytes.len() < 10 {
        return None;
    }

    // Must start with 4-5 uppercase letters.
    let mut letter_count = 0;
    while letter_count < bytes.len() && bytes[letter_count].is_ascii_uppercase() {
        letter_count += 1;
    }
    if letter_count < 4 || letter_count > 5 {
        return None;
    }

    // Next char must be a hyphen.
    if *bytes.get(letter_count)? != '-' {
        return None;
    }

    // Next 5 chars must be digits.
    let digit_start = letter_count + 1;
    if digit_start + 5 > bytes.len() {
        return None;
    }
    let digits: String = bytes[digit_start..digit_start + 5].iter().collect();
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }

    // Serial must be followed by a non-alphanumeric or end (boundary).
    let after = digit_start + 5;
    match bytes.get(after) {
        Some(c) if c.is_ascii_alphanumeric() => None,
        _ => Some(format!("{}-{}", &bytes[..letter_count].iter().collect::<String>(), digits)),
    }
}

/// Extract a serial from the filename, e.g. "SLUS_203.12", "SLUS-20312" or
/// "God of War [SCUS-97399]" all become the canonical "XXXX-NNNNN".
pub(crate) fn serial_from_filename(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().to_uppercase();
    let chars: Vec<char> = stem.chars().collect();
    for start in 0..chars.len() {
        if start > 0 && chars[start - 1].is_ascii_alphanumeric() {
            continue;
        }
        let letters = chars[start..].iter().take_while(|c| c.is_ascii_uppercase()).count();
        if letters != 4 {
            continue;
        }
        let mut i = start + letters;
        if matches!(chars.get(i), Some('-') | Some('_') | Some(' ')) {
            i += 1;
        }
        let mut digits = String::new();
        while let Some(c) = chars.get(i) {
            if c.is_ascii_digit() {
                digits.push(*c);
            } else if *c == '.' && digits.len() == 3 {
                // PS2 style "203.12"
            } else {
                break;
            }
            i += 1;
        }
        let boundary = chars.get(i).map_or(true, |c| !c.is_ascii_alphanumeric());
        if digits.len() == 5 && boundary {
            let prefix: String = chars[start..start + letters].iter().collect();
            return Some(format!("{prefix}-{digits}"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_serial_from_candidate() {
        let serial = extract_serial_candidate("SLUS-20312 BOOT2 = cdrom0");
        assert_eq!(serial, Some("SLUS-20312".to_string()));
    }

    #[test]
    fn rejects_short_letters() {
        let serial = extract_serial_candidate("ABC-20312");
        assert_eq!(serial, None);
    }

    #[test]
    fn rejects_no_digits() {
        let serial = extract_serial_candidate("SLUS-ABCDE");
        assert_eq!(serial, None);
    }

    #[test]
    fn filename_fallback() {
        let serial = serial_from_filename(Path::new("SLUS_20312.iso"));
        assert_eq!(serial, Some("SLUS-20312".to_string()));
    }

    #[test]
    fn full_flow_filename() {
        let serial = extract_serial("some/folder/ULUS-10041.iso");
        assert_eq!(serial, Some("ULUS-10041".to_string()));
    }
}


/// How much of a disc image is searched for its serial.
const SCAN_LIMIT: u64 = 16 * 1024 * 1024;

fn read_head(path: &Path, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let file = fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(limit).read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// The file that holds the disc's data: a `.cue` only lists tracks, and the first is the data one.
fn data_file(path: &Path) -> PathBuf {
    let is_cue = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cue"));
    let track = if is_cue { crate::rom::library::cue_tracks(path).into_iter().next() } else { None };
    track.unwrap_or_else(|| path.to_path_buf())
}

/// Read a PS1 or PS2 disc through its file table. The answer is certain, never a guess.
pub fn read_playstation_disc(path: &Path) -> Option<DiscInfo> {
    disc::read(&data_file(path))
}

/// Identify a disc image as "PS1", "PS2" or "PSP", with its serial (like "SLUS-20312").
/// Only reads small parts or the head of the file, so it is fast on multi-GB images.
pub fn identify_disc(path: &Path) -> Option<DiscInfo> {
    let path = data_file(path);
    if let Some(info) = disc::read(&path) {
        return Some(info);
    }
    let data = read_head(&path, SCAN_LIMIT)?;
    let found = |serial, platform| DiscInfo { serial: Some(serial), platform };
    find_ps2_serial(&data)
        .map(|s| found(s, "PS2"))
        .or_else(|| find_psp_serial(&data).map(|s| found(s, "PSP")))
}

/// PS2: SYSTEM.CNF contains `BOOT2 = cdrom0:\SLUS_203.12;1`.
fn find_ps2_serial(data: &[u8]) -> Option<String> {
    let needle = b"cdrom0:";
    let mut from = 0;
    while let Some(pos) = find_bytes(&data[from..], needle) {
        let mut i = from + pos + needle.len();
        while i < data.len() && (data[i] == b'\\' || data[i] == b'/') {
            i += 1;
        }
        let rest = &data[i..data.len().min(i + 16)];
        if rest.len() >= 11
            && rest[..4].iter().all(|b| b.is_ascii_uppercase())
            && rest[4] == b'_'
            && rest[5..8].iter().all(|b| b.is_ascii_digit())
            && rest[8] == b'.'
            && rest[9..11].iter().all(|b| b.is_ascii_digit())
        {
            let letters = String::from_utf8_lossy(&rest[..4]).to_string();
            let digits = String::from_utf8_lossy(&[&rest[5..8], &rest[9..11]].concat()).to_string();
            return Some(format!("{letters}-{digits}"));
        }
        from += pos + needle.len();
    }
    None
}

/// PSP: PARAM.SFO holds a DISC_ID like `ULUS10041` (also `NPUH10001` for digital).
fn find_psp_serial(data: &[u8]) -> Option<String> {
    const PREFIXES: [&[u8]; 3] = [b"UL", b"UC", b"NP"];
    let mut i = 0;
    while i + 9 <= data.len() {
        let w = &data[i..i + 9];
        let boundary_before = i == 0 || !data[i - 1].is_ascii_alphanumeric();
        let boundary_after = data.get(i + 9).map_or(true, |b| !b.is_ascii_alphanumeric());
        if boundary_before
            && boundary_after
            && PREFIXES.iter().any(|p| w.starts_with(p))
            && w[..4].iter().all(|b| b.is_ascii_uppercase())
            && w[4..].iter().all(|b| b.is_ascii_digit())
        {
            return Some(format!(
                "{}-{}",
                String::from_utf8_lossy(&w[..4]),
                String::from_utf8_lossy(&w[4..])
            ));
        }
        i += 1;
    }
    None
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
mod identify_tests {
    use super::*;

    #[test]
    fn ps2_boot_line() {
        let data = b"xxBOOT2 = cdrom0:\\SLUS_203.12;1\nVER = 1.00";
        assert_eq!(find_ps2_serial(data), Some("SLUS-20312".to_string()));
    }

    #[test]
    fn psp_disc_id() {
        let data = b"\0\0DISC_ID\0\0ULUS10041\0\0";
        assert_eq!(find_psp_serial(data), Some("ULUS-10041".to_string()));
    }
}

#[cfg(test)]
mod perf_tests {
    use super::*;

    #[test]
    fn serial_scan_is_fast_on_big_buffers_without_serial() {
        let data = vec![b'A'; 16 * 1024 * 1024];
        let start = std::time::Instant::now();
        assert_eq!(find_serial_pattern(&data), None);
        assert!(start.elapsed().as_secs() < 2);
    }

    #[test]
    fn serial_scan_finds_dash_form() {
        assert_eq!(find_serial_pattern(b"..\0SLUS-20312 x"), Some("SLUS-20312".to_string()));
    }
}
