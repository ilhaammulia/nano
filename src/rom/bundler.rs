//! Import/export portable .nanopack archives (ROM + saves + artwork + manifest.json).
//! Accepts .iso, .chd, .cso, .bin/.cue, .zip/.7z, .nanopack.
//! Export bundles the ROM image, isolated memory card folder, save states,
//! cached IGDB artwork, and manifest.json into a single portable archive.

use crate::rom::rawg::RawgClient;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NanopackManifest {
    pub game_id: String,
    pub igdb_id: Option<i32>,
    pub title: String,
    pub platform: String,
    pub emulator_id: String,
    pub rom_sha256: String,
    pub memcard_sha256: String,
    pub states_sha256: String,
    pub cover_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub screenshot_path: Option<String>,
    pub genres: Vec<String>,
    pub rating: Option<f64>,
    pub created_at: i64,
    pub emulator_version: Option<String>,
}

#[derive(Debug, Clone)]
/// Result of a successful RAWG lookup.
pub struct Enriched {
    pub title: String,
    /// Why no cover was saved (None = cover saved).
    pub cover_note: Option<String>,
}

pub struct NanopackBundle {
    pub manifest: NanopackManifest,
    pub rom_path: PathBuf,
    pub memcard_dir: PathBuf,
    pub states_dir: PathBuf,
    pub cover_path: Option<PathBuf>,
    pub backdrop_path: Option<PathBuf>,
    pub screenshot_path: Option<PathBuf>,
}

/// Wrap any displayable error as an io::Error so `?` works in io-returning fns.
fn io_err<E: std::fmt::Display>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::Other, e.to_string())
}

/// Streamed SHA-256 of a single file, hex encoded.
fn sha256_file(path: &Path) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut file = fs::File::open(path)?;
    io::copy(&mut file, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

/// Recursively collect files under `dir`, sorted for a deterministic order.
fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect_files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// SHA-256 over all files in a directory (recursive), hashing names and contents.
fn sha256_dir(dir: &Path) -> io::Result<String> {
    let mut files = Vec::new();
    collect_files(dir, &mut files)?;
    let mut hasher = Sha256::new();
    for f in files {
        hasher.update(f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().as_bytes());
        let mut file = fs::File::open(&f)?;
        io::copy(&mut file, &mut hasher)?;
    }
    Ok(format!("{:x}", hasher.finalize()))
}

impl NanopackBundle {
    /// Export a .nanopack archive from a registered game.
    pub fn export(game_id: &str, db: &rusqlite::Connection) -> io::Result<Self> {
        let (id, igdb_id, title, platform, emulator_id, rom_path, cover_path, backdrop_path, screenshot_path, genres, rating) = db
            .query_row(
                "SELECT id, igdb_id, title, platform, emulator_id, rom_path, cover_path, backdrop_path, screenshot_path, genres, rating \
                 FROM games WHERE id = ?1",
                [game_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<i32>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, Option<String>>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<String>>(8)?,
                        row.get::<_, String>(9).map(|s: String| serde_json::from_str(&s).unwrap_or_default()).unwrap_or_default(),
                        row.get::<_, Option<f64>>(10)?,
                    ))
                },
            )
            .map_err(io_err)?;

        // Look up the emulator executable path to detect its version.
        let emulator_exe: Option<String> = db
            .query_row(
                "SELECT exe_path FROM emulators WHERE id = ?1",
                [&emulator_id],
                |row| row.get::<_, String>(0),
            )
            .ok();
        let emulator_version = emulator_exe
            .as_deref()
            .and_then(detect_emulator_version);

        let rom_file = Path::new(&rom_path);
        let rom_sha256 = if rom_file.is_file() { sha256_file(rom_file)? } else { "unknown".into() };

        let memcard_dir = PathBuf::from(format!("saves/{}/", platform));
        let states_dir = PathBuf::from(format!("saves/{}/states/", platform));
        let memcard_sha256 = if memcard_dir.is_dir() { sha256_dir(&memcard_dir)? } else { "none".into() };
        let states_sha256 = if states_dir.is_dir() { sha256_dir(&states_dir)? } else { "none".into() };

        let created_at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io_err)?
            .as_secs() as i64;

        let manifest = NanopackManifest {
            game_id: id,
            igdb_id,
            title,
            platform,
            emulator_id,
            rom_sha256,
            memcard_sha256,
            states_sha256,
            cover_path: cover_path.clone(),
            backdrop_path: backdrop_path.clone(),
            screenshot_path: screenshot_path.clone(),
            genres,
            rating,
            created_at,
            emulator_version: emulator_version.map(|v| v.to_string()),
        };

        Ok(Self {
            manifest,
            rom_path: PathBuf::from(rom_path),
            memcard_dir,
            states_dir,
            cover_path: cover_path.map(PathBuf::from),
            backdrop_path: backdrop_path.map(PathBuf::from),
            screenshot_path: screenshot_path.map(PathBuf::from),
        })
    }

    /// Write the .nanopack zip archive.
    pub fn write_archive(&self, out_path: &Path) -> io::Result<()> {
        let file = fs::File::create(out_path)?;
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let manifest_json = serde_json::to_vec_pretty(&self.manifest).map_err(io_err)?;
        zip.start_file("manifest.json", options).map_err(io_err)?;
        zip.write_all(&manifest_json)?;

        if self.rom_path.is_file() {
            let name = self.rom_path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            add_file(&mut zip, &self.rom_path, &format!("rom/{}", name), options)?;
        }
        if self.memcard_dir.is_dir() {
            add_dir(&mut zip, &self.memcard_dir, "memcard", options)?;
        }
        if self.states_dir.is_dir() {
            add_dir(&mut zip, &self.states_dir, "states", options)?;
        }
        if let Some(p) = &self.cover_path {
            add_file(&mut zip, p, "cover.jpg", options)?;
        }
        if let Some(p) = &self.backdrop_path {
            add_file(&mut zip, p, "backdrop.png", options)?;
        }
        if let Some(p) = &self.screenshot_path {
            add_file(&mut zip, p, "screenshot.jpg", options)?;
        }

        zip.finish().map_err(io_err)?;
        Ok(())
    }

    /// Read only `manifest.json` from a `.nanopack` archive without extracting files.
    pub fn peek_manifest(archive_path: &Path) -> io::Result<(NanopackManifest, Option<String>)> {
        let file = fs::File::open(archive_path)?;
        let mut archive = ZipArchive::new(file).map_err(io_err)?;
        let manifest: NanopackManifest = {
            let mut entry = archive.by_name("manifest.json").map_err(io_err)?;
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            serde_json::from_slice(&buf).map_err(io_err)?
        };
        let mut rom_filename = None;
        for i in 0..archive.len() {
            if let Ok(entry) = archive.by_index(i) {
                if !entry.is_dir() {
                    if let Some(name) = entry.enclosed_name() {
                        let s = name.to_string_lossy().replace('\\', "/");
                        if let Some(rest) = s.strip_prefix("rom/") {
                            rom_filename = Path::new(rest)
                                .file_name()
                                .map(|f| f.to_string_lossy().into_owned());
                            break;
                        }
                    }
                }
            }
        }
        Ok((manifest, rom_filename))
    }

    /// Import a .nanopack archive: extract files and register the game in nano.db.
    /// ROMs and cover art go under `data_dir` (data/roms/<platform>/, data/cache/media/<id>/),
    /// the same place the other import paths use. Save folders stay where sync and emulators expect them.
    pub fn import(archive_path: &Path, db: &rusqlite::Connection, data_dir: &Path) -> io::Result<Self> {
        let file = fs::File::open(archive_path)?;
        let mut archive = ZipArchive::new(file).map_err(io_err)?;

        let manifest: NanopackManifest = {
            let mut entry = archive.by_name("manifest.json").map_err(io_err)?;
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            serde_json::from_slice(&buf).map_err(io_err)?
        };

        let memcard_dir = PathBuf::from(format!("saves/{}/", manifest.platform));
        let states_dir = PathBuf::from(format!("saves/{}/states/", manifest.platform));
        let rom_dir = data_dir.join("roms").join(&manifest.platform);
        let media_dir = data_dir.join("cache").join("media").join(&manifest.game_id);
        fs::create_dir_all(&memcard_dir)?;
        fs::create_dir_all(&states_dir)?;
        fs::create_dir_all(&rom_dir)?;
        fs::create_dir_all(&media_dir)?;

        let mut rom_path = None;
        let mut cover_path = None;
        let mut backdrop_path = None;
        let mut screenshot_path = None;

        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).map_err(io_err)?;
            if entry.is_dir() {
                continue;
            }
            // enclosed_name() rejects absolute paths and "..", blocking zip-slip.
            let Some(name) = entry.enclosed_name() else { continue };
            let name = name.to_string_lossy().replace('\\', "/");

            let dest = if name == "manifest.json" {
                continue;
            } else if let Some(rest) = name.strip_prefix("rom/") {
                let p = rom_dir.join(rest);
                rom_path = Some(p.clone());
                p
            } else if let Some(rest) = name.strip_prefix("memcard/") {
                memcard_dir.join(rest)
            } else if let Some(rest) = name.strip_prefix("states/") {
                states_dir.join(rest)
            } else if name == "cover.jpg" {
                let p = media_dir.join("cover.jpg");
                cover_path = Some(p.clone());
                p
            } else if name == "backdrop.png" {
                let p = media_dir.join("backdrop.png");
                backdrop_path = Some(p.clone());
                p
            } else if name == "screenshot.jpg" {
                let p = media_dir.join("screenshot.jpg");
                screenshot_path = Some(p.clone());
                p
            } else {
                continue;
            };

            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = fs::File::create(&dest)?;
            io::copy(&mut entry, &mut out)?;
        }

        let rom_path = rom_path.unwrap_or_else(|| rom_dir.join("game.rom"));
        let rom_sha256 = if rom_path.is_file() { sha256_file(&rom_path)? } else { "unknown".into() };
        let memcard_sha256 = if memcard_dir.is_dir() { sha256_dir(&memcard_dir)? } else { "none".into() };
        let states_sha256 = if states_dir.is_dir() { sha256_dir(&states_dir)? } else { "none".into() };

        let rom_str = rom_path.to_string_lossy().into_owned();
        let cover_str = cover_path.as_ref().map(|p| p.to_string_lossy().into_owned());
        let backdrop_str = backdrop_path.as_ref().map(|p| p.to_string_lossy().into_owned());
        let screenshot_str = screenshot_path.as_ref().map(|p| p.to_string_lossy().into_owned());
        let genres_json = serde_json::to_string(&manifest.genres).map_err(io_err)?;

        db.execute(
            "INSERT OR REPLACE INTO games \
             (id, igdb_id, title, platform, emulator_id, rom_path, cover_path, backdrop_path, screenshot_path, genres, rating) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            rusqlite::params![
                manifest.game_id,
                manifest.igdb_id,
                manifest.title,
                manifest.platform,
                manifest.emulator_id,
                rom_str,
                cover_str,
                backdrop_str,
                screenshot_str,
                genres_json,
                manifest.rating,
            ],
        )
        .map_err(io_err)?;

        Ok(Self {
            manifest: NanopackManifest {
                rom_sha256,
                memcard_sha256,
                states_sha256,
                cover_path: cover_str,
                backdrop_path: backdrop_str,
                screenshot_path: screenshot_str,
                ..manifest
            },
            rom_path,
            memcard_dir,
            states_dir,
            cover_path,
            backdrop_path,
            screenshot_path,
        })
    }

    /// Enrich a registered game with RAWG metadata (title, summary, genres, rating,
    /// cover art) fetched via the RawgClient. Downloads cover art to
    /// data/cache/media/{game_id}/cover.jpg and updates the games row.
    pub async fn enrich_with_rawg(
        game_id: &str,
        db: Arc<Mutex<rusqlite::Connection>>,
        igdb: &mut RawgClient,
    ) -> io::Result<Option<Enriched>> {
        Self::enrich_with_rawg_mode(game_id, db, igdb, false).await
    }

    /// Re-match a game online starting from its initial ROM filename rather than
    /// the current DB title (so a previously wrong match can be corrected).
    pub async fn enrich_with_rawg_from_rom(
        game_id: &str,
        db: Arc<Mutex<rusqlite::Connection>>,
        igdb: &mut RawgClient,
    ) -> io::Result<Option<Enriched>> {
        Self::enrich_with_rawg_mode(game_id, db, igdb, true).await
    }

    async fn enrich_with_rawg_mode(
        game_id: &str,
        db: Arc<Mutex<rusqlite::Connection>>,
        igdb: &mut RawgClient,
        from_rom_path: bool,
    ) -> io::Result<Option<Enriched>> {
        let (title, platform, rom_path) = {
            let conn = db.lock().map_err(|e| {
                io::Error::new(io::ErrorKind::Other, format!("DB lock error: {e}"))
            })?;
            conn.query_row(
                "SELECT title, platform, rom_path FROM games WHERE id = ?1",
                [game_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .map_err(io_err)?
        };
        let search_title = if from_rom_path && !rom_path.trim().is_empty() {
            crate::rom::library::title_from_path(Path::new(&rom_path))
        } else {
            title
        };

        let platform_id = match platform.to_ascii_uppercase().as_str() {
            "PS2" => Some(8),
            "PS1" | "PSX" => Some(10),
            "PSP" => Some(38),
            "GC" | "GAMECUBE" => Some(2),
            "3DS" => Some(37),
            _ => None,
        };

        let results = igdb.search_games(&search_title, platform_id).await.map_err(|e| {
            io::Error::new(io::ErrorKind::Other, format!("Metadata error: {e}"))
        })?;

        let Some(best) = results.into_iter().next() else {
            return Ok(None);
        };

        let mut cover_path: Option<String> = None;
        let mut cover_note: Option<String> = None;
        match &best.cover {
            _ if !crate::rom::rawg::download_covers() => {}
            Some(image) => {
                let cache_dir = crate::rom::rawg::data_dir();
                match crate::rom::rawg::download_cover_art(image, game_id, &cache_dir).await {
                    Ok(p) => cover_path = Some(p.to_string_lossy().into_owned()),
                    Err(e) => cover_note = Some(format!("cover failed: {e}")),
                }
            }
            None => cover_note = Some("RAWG has no picture for this game".to_string()),
        }

        let release_year = best.release_year();
        let genres: Vec<String> = best
            .genres
            .unwrap_or_default()
            .into_iter()
            .map(|g| g.to_string())
            .collect();
        let genres_json = serde_json::to_string(&genres).map_err(io_err)?;

        {
            let conn = db.lock().map_err(|e| {
                io::Error::new(io::ErrorKind::Other, format!("DB lock error: {e}"))
            })?;
            conn.execute(
                "UPDATE games SET igdb_id = ?1, title = ?2, summary = ?3, rating = ?4, cover_path = COALESCE(?5, cover_path), genres = ?6, release_year = COALESCE(?8, release_year) WHERE id = ?7",
                rusqlite::params![
                    best.id,
                    best.title,
                    best.summary,
                    best.rating,
                    cover_path,
                    genres_json,
                    game_id,
                    release_year,
                ],
            )
            .map_err(io_err)?;
        }

        Ok(Some(Enriched { title: best.title, cover_note }))
    }
}

/// Add one file from disk to the archive under `name`. Missing files are skipped.
fn add_file<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    src: &Path,
    name: &str,
    options: SimpleFileOptions,
) -> io::Result<()> {
    if !src.is_file() {
        return Ok(());
    }
    zip.start_file(name, options).map_err(io_err)?;
    let mut f = fs::File::open(src)?;
    io::copy(&mut f, zip)?;
    Ok(())
}

/// Add every file under `dir` to the archive, prefixed with `prefix/`.
fn add_dir<W: Write + io::Seek>(
    zip: &mut ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    options: SimpleFileOptions,
) -> io::Result<()> {
    let mut files = Vec::new();
    collect_files(dir, &mut files)?;
    for f in files {
        let rel = f.strip_prefix(dir).unwrap_or(&f).to_string_lossy().replace('\\', "/");
        add_file(zip, &f, &format!("{}/{}", prefix, rel), options)?;
    }
    Ok(())
}

/// Detect the version of an emulator executable.
///
/// On Windows reads the VERSION resource via GetFileVersionInfo.
/// On other platforms looks for a VERSION / version.txt file next to the exe.
fn detect_emulator_version(exe_path: &str) -> Option<String> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{
            GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
        };

        let wide: Vec<u16> = OsStr::new(exe_path).encode_wide().collect();
        let mut dummy: u32 = 0;
        let size = unsafe {
            GetFileVersionInfoSizeW(PCWSTR::from_raw(wide.as_ptr()), Some(&mut dummy as *mut u32))
        };
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if unsafe {
            GetFileVersionInfoW(
                PCWSTR::from_raw(wide.as_ptr()),
                0,
                size,
                buf.as_mut_ptr() as *mut _,
            )
        }
        .is_err()
        {
            return None;
        }
        let mut info: *mut VS_FIXEDFILEINFO = std::ptr::null_mut();
        let mut info_len: u32 = 0;
        if !unsafe {
            VerQueryValueW(
                buf.as_ptr() as *mut _,
                windows::core::w!("\\"),
                &mut info as *mut *mut _ as *mut *mut _,
                &mut info_len,
            )
        }
        .as_bool()
        {
            return None;
        }
        if info.is_null() || info_len == 0 {
            return None;
        }
        let info = unsafe { &*info };
        let major = (info.dwFileVersionMS >> 16) & 0xFFFF;
        let minor = info.dwFileVersionMS & 0xFFFF;
        let build = (info.dwFileVersionLS >> 16) & 0xFFFF;
        return Some(format!("{}.{}.{}", major, minor, build));
    }

    #[cfg(not(windows))]
    {
        let path = Path::new(exe_path);
        // Look for a VERSION file next to the executable.
        if let Some(parent) = path.parent() {
            for name in ["VERSION", "version.txt", "version"] {
                let vpath = parent.join(name);
                if vpath.is_file() {
                    if let Ok(contents) = fs::read_to_string(&vpath) {
                        let trimmed = contents.trim();
                        if !trimmed.is_empty() {
                            return Some(trimmed.to_string());
                        }
                    }
                }
            }
        }
        None
    }
}
