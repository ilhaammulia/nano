//! Import/export portable .nanopack archives (ROM + saves + artwork + manifest.json).
//! Accepts .iso, .chd, .cso, .bin/.cue, .zip/.7z, .nanopack.
//! Export bundles the ROM image, isolated memory card folder, save states,
//! cached IGDB artwork, and manifest.json into a single portable archive.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::fs;
use std::io::Write;
use zip::{write::FileOptions, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NanopackManifest {
    pub game_id: String,
    pub title: String,
    pub platform: String,
    pub emulator_id: String,
    pub rom_sha256: String,
    pub memcard_sha256: String,
    pub states_sha256: String,
    pub cover_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub screenshot_path: Option<String>,
    pub created_at: i64,
    pub emulator_version: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NanopackBundle {
    pub manifest: NanopackManifest,
    pub rom_path: PathBuf,
    pub memcard_dir: PathBuf,
    pub states_dir: PathBuf,
    pub cover_path: Option<PathBuf>,
    pub backdrop_path: Option<PathBuf>,
    pub screenshot_path: Option<PathBuf>,
}

impl NanopackBundle {
    /// Export a .nanopack archive from a registered game.
    pub fn export(game_id: &str, db: &rusqlite::Connection) -> std::io::Result<Self> {
        // Look up game row from DB
        let mut stmt = db.prepare("SELECT id, title, platform, emulator_id, rom_path FROM games WHERE id = ?1")
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let row = stmt.query_row([game_id], |row| {
            Ok((
                row.get::<_, String>(0).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?,
                row.get::<_, Option<String>>(1).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?,
                row.get::<_, Option<String>>(2).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?,
                row.get::<_, Option<String>>(3).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?,
                row.get::<_, Option<String>>(4).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?,
            ))
        }).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

        let rom_path = row.4.clone().unwrap_or_default();
        let title = row.1.clone().unwrap_or_default();
        let platform = row.2.clone().unwrap_or_default();
        let emulator_id = row.3.clone().unwrap_or_default();

        // Compute SHA-256 of ROM
        let rom_sha256 = if Path::new(&rom_path).exists() {
            sha256_file(Path::new(&rom_path))?
        } else {
            "unknown".into()
        };

        // Build paths for memcard and states
        let memcard_dir = Path::new(&format!("saves/{}/", platform));
        let states_dir = Path::new(&format!("saves/{}/states/", platform));

        let memcard_sha256 = if memcard_dir.exists() {
            sha256_dir(memcard_dir)?
        } else {
            "none".into()
        };

        let states_sha256 = if states_dir.exists() {
            sha256_dir(states_dir)?
        } else {
            "none".into()
        };

        // Cover/backdrop/screenshot paths from DB
        let (cover_path, backdrop_path, screenshot_path) =
            Self::get_art_paths(db, game_id)?;

        let manifest = NanopackManifest {
            game_id: row.0.clone(),
            title,
            platform,
            emulator_id,
            rom_sha256,
            memcard_sha256,
            states_sha256,
            cover_path,
            backdrop_path,
            screenshot_path,
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?
                .as_secs() as i64,
            emulator_version: None, // TODO: detect from emulator binary
        };

        let bundle = NanopackBundle {
            manifest,
            rom_path: Path::new(&rom_path).to_path_buf(),
            memcard_dir: memcard_dir.to_path_buf(),
            states_dir: states_dir.to_path_buf(),
            cover_path: cover_path.as_ref().map(|s| Path::new(s).to_path_buf()),
            backdrop_path: backdrop_path.as_ref().map(|s| Path::new(s).to_path_buf()),
            screenshot_path: screenshot_path.map(|s| Path::new(s).to_path_buf()),
        };

        Ok(bundle)
    }

    fn get_art_paths(db: &rusqlite::Connection, game_id: &str) -> Result<(Option<String>, Option<String>, Option<String>), rusqlite::Error> {
        let mut stmt = db.prepare("SELECT cover_path, backdrop_path, screenshot_path FROM games WHERE id = ?1")?;
        let row = stmt.query_row([game_id], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        Ok(row)
    }

    /// Write the .nanopack zip archive.
    pub fn write_archive(&mut self, out_path: &Path) -> std::io::Result<()> {
        let file = fs::File::create(out_path)?;
        let mut zip = ZipWriter::new(file);
        let options = FileOptions::<()>::default().compression_method(zip::CompressionMethod::Deflated);

        // Add manifest.json - compute bytes first to avoid mutable borrow conflicts
        let manifest_bytes = serde_json::to_string(&self.manifest)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        zip.start_file("manifest.json", options)?;
        zip.write_all(manifest_bytes.as_bytes())?;

        // Add ROM
        if self.rom_path.exists() {
            let mut rom_file = fs::File::open(&self.rom_path)?;
            std::io::copy(&mut rom_file, &mut zip)?;
        }

        // Add memcard directory
        if self.memcard_dir.exists() {
            self.add_dir_all(&mut zip, &self.memcard_dir, "memcard/", options)?;
        }

        // Add states directory
        if self.states_dir.exists() {
            self.add_dir_all(&mut zip, &self.states_dir, "states/", options)?;
        }

        // Add screenshot
        if let Some(p) = &self.manifest.screenshot_path {
            if Path::new(p).exists() {
                zip.start_file("screenshot.jpg", options)?;
                let mut f = fs::File::open(p)?;
                std::io::copy(&mut f, &mut zip)?;
            }
        }

        // Add cover art
        if let Some(p) = &self.cover_path {
            if Path::new(p).exists() {
                zip.start_file("cover.jpg", options)?;
                let mut f = fs::File::open(p)?;
                std::io::copy(&mut f, &mut zip)?;
            }
        }

        // Add backdrop art
        if let Some(p) = &self.backdrop_path {
            if Path::new(p).exists() {
                zip.start_file("backdrop.png", options)?;
                let mut f = fs::File::open(p)?;
                std::io::copy(&mut f, &mut zip)?;
            }
        }

        zip.finish()?;
        Ok(())
    }

    /// Add all files from a directory into the zip archive.
    pub fn add_dir_all(
        &mut self,
        zip: &mut ZipWriter<std::fs::File>,
        dir: &Path,
        prefix: &str,
        options: FileOptions<'_, ()>,
    ) -> std::io::Result<()> {
        if dir.is_dir() {
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                let path = entry.path();
                if path.is_dir() {
                    self.add_dir_all(zip, &path, &format!("{}/", prefix), options)?;
                } else {
                    zip.start_file(&format!("{}{}", prefix, path.file_name().unwrap_or_default().to_string_lossy()), options)?;
                    if let Ok(mut f) = fs::File::open(&path) {
                        std::io::copy(&mut f, zip)?;
                    }
                }
            }
        }
        Ok(())
    }
}

    /// Import a .nanopack archive — registers the game in nano.db.    pub fn import(archive_path: &Path, db: &rusqlite::Connection) -> std::io::Result<NanopackBundle> {        // Read the zip archive        let file = fs::File::open(archive_path)?;        let mut zip = ZipReader::new(file);        let mut manifest_bytes = Vec::new();        let mut rom_path: Option<PathBuf> = None;        let mut title = String::new();        let mut platform = String::new();        // Read all entries from the archive        for entry in zip.entries()? {            let mut entry = entry?;            let name = entry.sized_name()?.unwrap_or_default();            if name == "manifest.json" {                entry.read_to_end(&mut manifest_bytes)?;            } else if name == "rom." || name.ends_with(".iso") || name.ends_with(".chd") || name.ends_with(".cso") {                rom_path = Some(entry.path().to_path_buf());            } else if name == "title" {                let mut buf = String::new();                entry.read_to_string(&mut buf)?;                title = buf;            } else if name == "platform" {                let mut buf = String::new();                entry.read_to_string(&mut buf)?;                platform = buf;            }        }        // Parse manifest.json        let manifest: NanopackManifest = serde_json::from_slice(&manifest_bytes)?;        let game_id = manifest.game_id;        title = manifest.title;        platform = manifest.platform;        // Set default ROM path if not found in archive        let rom = rom_path.unwrap_or_else(|| PathBuf::from(format!("roms/{}/game.rom", platform)));        // Create memcard and states directories        fs::create_dir_all(format!("saves/{}/", platform))?;        let memcard_dir = PathBuf::from(format!("saves/{}/", platform));        fs::create_dir_all(format!("saves/{}/states/", platform))?;        let states_dir = PathBuf::from(format!("saves/{}/states/", platform));        // Compute SHA-256 of ROM        let rom_sha256 = if rom.exists() {            sha256_file(&rom)?        } else {            "unknown".into()        };        // Build paths for memcard and states SHA-256        let memcard_sha256 = if memcard_dir.exists() {            sha256_dir(&memcard_dir)?        } else {            "none".into()        };        let states_sha256 = if states_dir.exists() {            sha256_dir(&states_dir)?        } else {            "none".into()        };        // Create the bundle        let bundle = NanopackBundle {            manifest,            rom_path: rom,            memcard_dir,            states_dir,            cover_path: manifest.cover_path.map(|s| Path::new(s).to_path_buf()),            backdrop_path: manifest.backdrop_path.map(|s| Path::new(s).to_path_buf()),            screenshot_path: manifest.screenshot_path.map(|s| Path::new(s).to_path_buf()),        };        // Register game in nano.db        db.execute(            "INSERT OR REPLACE INTO games (id, title, platform, emulator_id, rom_path, rom_sha256, memcard_sha256, states_sha256, cover_path, backdrop_path, screenshot_path, is_favorite, playtime_seconds, last_played_at)              VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",            rusqlite::params![                &manifest.game_id,                &manifest.title,                &manifest.platform,                &manifest.emulator_id,                &rom_sha256,                &memcard_sha256,                &states_sha256,                &manifest.cover_path,                &manifest.backdrop_path,                &manifest.screenshot_path,                manifest.is_favorite.unwrap_or(0),                manifest.playtime_seconds.unwrap_or(0),                manifest.last_played_at.unwrap_or(0)            ],        )?;        Ok(bundle)    }
/// Compute SHA-256 hex of a file.
fn sha256_file(path: &Path) -> std::io::Result<String> {
    use sha2::{Sha256, Digest};
    let mut data = fs::read(path)?;
    data.sort();
    Ok(format!("{:x}", Sha256::digest(data)))
}

/// Compute SHA-256 hex of all files in a directory (recursive).
fn sha256_dir(dir: &Path) -> std::io::Result<String> {
    use sha2::{Sha256, Digest};
    let mut files: Vec<PathBuf> = Vec::new();
    collect_files(dir, &mut files);
    let mut hasher = Sha256::new();
    for f in files {
        let mut data = fs::read(&f)?;
        data.sort();
        hasher.update(data);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }
}