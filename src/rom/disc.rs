//! Tells a PS1 disc from a PS2 disc by reading the disc's own files.
//!
//! Both consoles keep a small text file, `SYSTEM.CNF`, in the disc's top folder. On PS2 it
//! says `BOOT2 = cdrom0:\SLUS_203.12;1`, on PS1 `BOOT = cdrom:\SLUS_005.94;1`. This module
//! follows the disc's file table to that file, so it reads a few sectors, never the whole
//! image. It understands plain images (`.iso`, `.bin`), compressed ones (`.chd`) and PS1
//! games packed as `.pbp`.

use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// What a disc says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscInfo {
    /// "SLUS-00594"; a few discs start a program without a serial in its name.
    pub serial: Option<String>,
    /// "PS1" or "PS2".
    pub platform: &'static str,
}

/// User data in one disc sector.
const SECTOR: usize = 2048;
/// Largest compressed block accepted from a `.chd`; real ones are a few KB to 1 MB.
const MAX_HUNK: usize = 16 * 1024 * 1024;
/// A top folder is one or two sectors; the limit only guards against damaged images.
const MAX_FOLDER_SECTORS: usize = 64;

/// Read a disc image. `None` when it is not a readable PS1 or PS2 disc.
/// A `.cue` holds no game data: pass its first track instead.
pub fn read(path: &Path) -> Option<DiscInfo> {
    let mut magic = [0u8; 8];
    let mut file = File::open(path).ok()?;
    file.read_exact(&mut magic).ok()?;
    if magic.starts_with(b"\0PBP") {
        return read_pbp(&mut file);
    }
    if &magic == b"MComprHD" {
        // A damaged file must not take the app down with it.
        return std::panic::catch_unwind(|| {
            let chd = chd::Chd::open(BufReader::new(File::open(path).ok()?), None).ok()?;
            read_files(&mut Image::from_chd(chd)?)
        })
        .ok()
        .flatten();
    }
    read_files(&mut Image::from_file(file))
}

enum Source {
    Plain(File),
    Chd {
        chd: Box<chd::Chd<BufReader<File>>>,
        packed: Vec<u8>,
        hunk: Vec<u8>,
        loaded: Option<u32>,
    },
}

/// A disc image, read sector by sector.
struct Image {
    source: Source,
    /// Possible (bytes per sector, where the user data starts in it).
    layouts: Vec<(u64, u64)>,
}

impl Image {
    fn from_file(file: File) -> Self {
        // Plain; raw CD (mode 2, mode 1); raw without sync bytes; raw with subchannel data.
        let layouts = vec![(2048, 0), (2352, 24), (2352, 16), (2336, 8), (2448, 24), (2448, 16)];
        Self { source: Source::Plain(file), layouts }
    }

    fn from_chd(chd: chd::Chd<BufReader<File>>) -> Option<Self> {
        let size = chd.header().hunk_size() as usize;
        let unit = u64::from(chd.header().unit_bytes());
        if size == 0 || size > MAX_HUNK {
            return None;
        }
        let mut layouts: Vec<(u64, u64)> = [0, 24, 16, 8].iter().map(|start| (unit, *start)).collect();
        layouts.push((2048, 0));
        Some(Self {
            source: Source::Chd { chd: Box::new(chd), packed: Vec::new(), hunk: vec![0; size], loaded: None },
            layouts,
        })
    }

    fn read_at(&mut self, offset: u64, out: &mut [u8]) -> Option<()> {
        match &mut self.source {
            Source::Plain(file) => {
                file.seek(SeekFrom::Start(offset)).ok()?;
                file.read_exact(out).ok()
            }
            Source::Chd { chd, packed, hunk, loaded } => {
                let size = hunk.len() as u64;
                let mut done = 0;
                while done < out.len() {
                    let at = offset + done as u64;
                    let number = u32::try_from(at / size).ok()?;
                    if *loaded != Some(number) {
                        *loaded = None;
                        chd.hunk(number).ok()?.read_hunk_in(packed, hunk).ok()?;
                        *loaded = Some(number);
                    }
                    let start = (at % size) as usize;
                    let n = (hunk.len() - start).min(out.len() - done);
                    out[done..done + n].copy_from_slice(&hunk[start..start + n]);
                    done += n;
                }
                Some(())
            }
        }
    }

    fn sector(&mut self, (stride, start): (u64, u64), number: u32) -> Option<Vec<u8>> {
        let mut data = vec![0u8; SECTOR];
        self.read_at(u64::from(number) * stride + start, &mut data)?;
        Some(data)
    }
}

/// Where a file's content is on the disc: (first sector, length in bytes).
type Place = (u32, usize);

fn place_of(record: &[u8]) -> Option<Place> {
    let start = u32::from_le_bytes(record.get(2..6)?.try_into().ok()?);
    let len = u32::from_le_bytes(record.get(10..14)?.try_into().ok()?);
    Some((start, len as usize))
}

fn read_files(image: &mut Image) -> Option<DiscInfo> {
    // Sector 16 describes the disc. The layout that shows its signature is the right one.
    let (layout, volume) = image.layouts.clone().into_iter().find_map(|layout| {
        let data = image.sector(layout, 16)?;
        data.starts_with(b"\x01CD001").then_some((layout, data))
    })?;
    let (folder, folder_len) = place_of(&volume[156..190])?;

    let mut settings: Option<Place> = None;
    let mut has_ps1_program = false;
    for n in 0..folder_len.div_ceil(SECTOR).min(MAX_FOLDER_SECTORS) {
        let data = image.sector(layout, folder.checked_add(n as u32)?)?;
        let mut at = 0;
        // Each record starts with its own length; 0 means the rest of the sector is empty.
        while let Some(&len) = data.get(at).filter(|len| **len > 33) {
            let Some(record) = data.get(at..at + len as usize) else { break };
            let name = record.get(33..33 + record[32] as usize).unwrap_or_default();
            let name = name.split(|b| *b == b';').next().unwrap_or_default();
            if name.eq_ignore_ascii_case(b"SYSTEM.CNF") {
                settings = place_of(record);
            } else if name.eq_ignore_ascii_case(b"PSX.EXE") {
                has_ps1_program = true;
            }
            at += len as usize;
        }
    }
    if let Some((start, len)) = settings {
        let data = image.sector(layout, start)?;
        if let Some(info) = parse_settings(&data[..len.min(SECTOR)]) {
            return Some(info);
        }
    }
    // The console starts PSX.EXE when no settings file says otherwise.
    has_ps1_program.then_some(DiscInfo { serial: None, platform: "PS1" })
}

/// Read the boot line of `SYSTEM.CNF`. `BOOT2` wins: only PS2 discs have it.
fn parse_settings(data: &[u8]) -> Option<DiscInfo> {
    let text = String::from_utf8_lossy(data);
    let value_of = |wanted: &str| {
        text.split(['\r', '\n']).find_map(|line| {
            let (key, value) = line.split_once('=')?;
            key.trim().eq_ignore_ascii_case(wanted).then(|| value.trim().to_string())
        })
    };
    let (program, platform) = match value_of("BOOT2") {
        Some(program) => (program, "PS2"),
        None => (value_of("BOOT")?, "PS1"),
    };
    Some(DiscInfo { serial: serial_of_program(&program), platform })
}

/// `cdrom:\GAME\SLUS_005.94;1` -> `SLUS-00594`.
fn serial_of_program(program: &str) -> Option<String> {
    let name = program.rsplit(['\\', '/', ':']).next()?.split(';').next()?.trim().to_ascii_uppercase();
    let letters: String = name.chars().take_while(|c| c.is_ascii_uppercase()).collect();
    let digits: String = name.chars().skip(letters.len()).filter(|c| !matches!(c, '_' | '-' | '.')).collect();
    let valid = letters.len() == 4 && digits.len() == 5 && digits.bytes().all(|b| b.is_ascii_digit());
    valid.then(|| format!("{letters}-{digits}"))
}

/// A `.pbp` is a PSP package. One that carries a PS1 disc names it at the start of its last part.
fn read_pbp(file: &mut File) -> Option<DiscInfo> {
    let mut offset = [0u8; 4];
    file.seek(SeekFrom::Start(0x24)).ok()?;
    file.read_exact(&mut offset).ok()?;
    file.seek(SeekFrom::Start(u64::from(u32::from_le_bytes(offset)))).ok()?;
    let mut head = Vec::new();
    file.take(0x1000).read_to_end(&mut head).ok()?;
    if !head.starts_with(b"PSISOIMG") && !head.starts_with(b"PSTITLEIMG") {
        return None;
    }
    // The serial is written as `_SLUS_00594`.
    let serial = head.windows(11).find_map(|w| {
        (w[0] == b'_' && w[5] == b'_').then(|| serial_of_program(std::str::from_utf8(&w[1..]).ok()?)).flatten()
    });
    Some(DiscInfo { serial, platform: "PS1" })
}

/// Console of a serial found in a file name, for discs that cannot be read. `None` when the
/// number is used on both consoles or on neither. Checked against the game lists of
/// DuckStation and PCSX2.
pub fn platform_of_serial(serial: &str) -> Option<&'static str> {
    let (prefix, number) = serial.split_once('-')?;
    let range: u32 = number.get(..2)?.parse().ok()?;
    let ps1 = match prefix {
        "SLUS" => matches!(range, 0..=1 | 80 | 81 | 90),
        "SCUS" => range == 94,
        "SLES" | "SCES" | "SLED" | "SCED" => range < 50,
        "SLPS" => matches!(range, 0..=3 | 86 | 91),
        "SLPM" => matches!(range, 80 | 86..=89),
        "SCPS" => matches!(range, 10 | 18 | 40 | 45 | 46 | 91),
        "SIPS" | "ESPM" => true,
        _ if prefix.starts_with("SL") || prefix.starts_with("SC") || prefix.starts_with("PB") => false,
        _ if prefix.starts_with("UL") || prefix.starts_with("UC") || prefix.starts_with("NP") => return Some("PSP"),
        _ => return None,
    };
    Some(if ps1 { "PS1" } else { "PS2" })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A tiny disc image with one file in its top folder, 2048 bytes per sector.
    pub(crate) fn iso(name: &str, content: &[u8]) -> Vec<u8> {
        fn record(name: &[u8], sector: u32, len: u32) -> Vec<u8> {
            let mut r = vec![0u8; 33];
            r[2..6].copy_from_slice(&sector.to_le_bytes());
            r[10..14].copy_from_slice(&len.to_le_bytes());
            r[32] = name.len() as u8;
            r.extend_from_slice(name);
            r.resize(r.len().next_multiple_of(2), 0);
            r[0] = r.len() as u8;
            r
        }
        let mut disc = vec![0u8; 24 * SECTOR];
        let volume = 16 * SECTOR;
        disc[volume..volume + 6].copy_from_slice(b"\x01CD001");
        let root = record(&[0], 20, SECTOR as u32);
        disc[volume + 156..volume + 156 + root.len()].copy_from_slice(&root);
        let mut folder = record(&[0], 20, SECTOR as u32);
        folder.extend(record(&[1], 20, SECTOR as u32));
        folder.extend(record(name.as_bytes(), 22, content.len() as u32));
        disc[20 * SECTOR..20 * SECTOR + folder.len()].copy_from_slice(&folder);
        disc[22 * SECTOR..22 * SECTOR + content.len()].copy_from_slice(content);
        disc
    }

    /// The same disc as a raw CD image: every sector gets a header and a checksum area.
    pub(crate) fn raw(iso: &[u8], stride: usize, start: usize) -> Vec<u8> {
        iso.chunks(SECTOR)
            .flat_map(|sector| {
                let mut out = vec![0xEEu8; stride];
                out[start..start + SECTOR].copy_from_slice(sector);
                out
            })
            .collect()
    }

    fn read_bytes(tag: &str, data: &[u8]) -> Option<DiscInfo> {
        let path = std::env::temp_dir().join(format!("nano-disc-{tag}-{}", std::process::id()));
        std::fs::write(&path, data).unwrap();
        let info = read(&path);
        let _ = std::fs::remove_file(&path);
        info
    }

    fn found(serial: &str, platform: &'static str) -> Option<DiscInfo> {
        Some(DiscInfo { serial: Some(serial.into()), platform })
    }

    const PS1_CNF: &[u8] = b"BOOT = cdrom:\\SLUS_005.94;1\r\nTCB = 4\r\nEVENT = 10\r\n";
    const PS2_CNF: &[u8] = b"BOOT2 = cdrom0:\\SLUS_203.12;1\r\nVER = 1.00\r\nVMODE = NTSC\r\n";

    #[test]
    fn tells_ps1_and_ps2_apart_in_every_image_layout() {
        for (cnf, wanted) in [(PS1_CNF, found("SLUS-00594", "PS1")), (PS2_CNF, found("SLUS-20312", "PS2"))] {
            let disc = iso("SYSTEM.CNF;1", cnf);
            assert_eq!(read_bytes("iso", &disc), wanted);
            for (stride, start) in [(2352, 24), (2352, 16), (2336, 8), (2448, 24), (2448, 16)] {
                assert_eq!(read_bytes("raw", &raw(&disc, stride, start)), wanted, "{stride}/{start}");
            }
        }
    }

    #[test]
    fn reads_boot_lines_as_games_really_write_them() {
        for line in [
            "BOOT=cdrom:SLUS_005.94;1",
            "boot = CDROM:\\slus_005.94;1",
            "TCB = 4\nBOOT  =  cdrom:\\\\SLUS_005.94",
            "BOOT = cdrom:\\GAME\\SLUS_005.94;1",
        ] {
            assert_eq!(parse_settings(line.as_bytes()), found("SLUS-00594", "PS1"), "{line}");
        }
        assert_eq!(
            parse_settings(b"BOOT = cdrom:\\MAIN.EXE;1"),
            Some(DiscInfo { serial: None, platform: "PS1" })
        );
        assert_eq!(parse_settings(b"VER = 1.00"), None);
    }

    #[test]
    fn a_disc_that_only_has_psx_exe_is_ps1() {
        let info = read_bytes("exe", &iso("PSX.EXE;1", b"PS-X EXE"));
        assert_eq!(info, Some(DiscInfo { serial: None, platform: "PS1" }));
    }

    #[test]
    fn reads_compressed_chd_discs() {
        // Made with chdman 0.285 from the same kind of tiny disc.
        assert_eq!(read_bytes("chd1", include_bytes!("testdata/ps1-cd.chd")), found("SLUS-00594", "PS1"));
        assert_eq!(read_bytes("chd2", include_bytes!("testdata/ps2-dvd.chd")), found("SLUS-20312", "PS2"));
    }

    #[test]
    fn only_pbp_files_with_a_disc_inside_are_ps1() {
        let pbp = |body: &[u8]| {
            let mut data = vec![0u8; 0x28];
            data[..4].copy_from_slice(b"\0PBP");
            data[0x24..0x28].copy_from_slice(&0x28u32.to_le_bytes());
            data.extend_from_slice(body);
            data
        };
        let mut disc = b"PSISOIMG0000".to_vec();
        disc.resize(0x400, 0);
        disc.extend_from_slice(b"_SLUS_00594\0\0");
        assert_eq!(read_bytes("pbp1", &pbp(&disc)), found("SLUS-00594", "PS1"));
        assert_eq!(read_bytes("pbp2", &pbp(b"NPUMDIMG and so on")), None);
    }

    #[test]
    fn damaged_or_other_files_are_not_a_disc() {
        assert_eq!(read_bytes("tiny", b"iso"), None);
        assert_eq!(read_bytes("zero", &vec![0u8; 64 * 1024]), None);
        assert_eq!(read_bytes("badchd", b"MComprHD and then nothing useful"), None);
        let chd = include_bytes!("testdata/ps1-cd.chd");
        for cut in (0..chd.len()).step_by(37) {
            let _ = read_bytes("cutchd", &chd[..cut]);
        }
        assert_eq!(read_bytes("cutiso", &iso("SYSTEM.CNF;1", PS1_CNF)[..21 * SECTOR]), None);
    }

    #[test]
    fn serial_numbers_name_their_console() {
        for s in ["SLUS-00594", "SLUS-01411", "SCUS-94163", "SLES-02965", "SCES-00867", "SLPS-00700", "SLPM-86247", "SCPS-10031"] {
            assert_eq!(platform_of_serial(s), Some("PS1"), "{s}");
        }
        for s in ["SLUS-20312", "SCUS-97399", "SLES-50330", "SCES-53133", "SLPM-65880", "SLPS-25050", "SCPS-15110"] {
            assert_eq!(platform_of_serial(s), Some("PS2"), "{s}");
        }
        assert_eq!(platform_of_serial("ULUS-10041"), Some("PSP"));
        assert_eq!(platform_of_serial("GAME-12345"), None);
    }
}
