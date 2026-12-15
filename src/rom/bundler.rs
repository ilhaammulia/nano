//! Import/export portable .nanopack archives (ROM + saves + artwork + manifest.json).
//! Accepts .iso, .chd, .cso, .bin/.cue, .zip/.7z, .nanopack.
//! Export bundles the ROM image, isolated memory card folder, save states,
//! cached IGDB artwork, and manifest.json into a single portable archive.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::fs;
use zip::{write::FileOptions, ZipWriter};
use std::io::Cursor;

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
}

impl NanopackBundle {
    /// Export a .nanopack archive from a registered game.
    pub fn export(game_id: &str, db: &rusqlite::Connection) -> std::io::Result<Self> {
        // Look up game row from DB
        let mut stmt = db.prepare("SELECT id, title, platform, emulator_id, rom_path FROM games WHERE id = ?1")?;
        let row = stmt.query_row([game_id], |row| {
            Ok((
                row.get::<_, String>(0)?,          // id
                row.get::<_, Option<String>>(1)?,   // title
                row.get::<_, Option<String>>(2)?,   // platform
                row.get::<_, Option<String>>(3)?,   // emulator_id
                row.get::<_, Option<String>>(4)?,   // rom_path
            ))
        })?;

        let rom_path = row.4.clone().unwrap_or_default();
        let title = row.1.clone().unwrap_or_default();
        let platform = row.2.clone().unwrap_or_default();
        let emulator_id = row.3.clone().unwrap_or_default();

        // Compute SHA-256 of ROM
        let rom_sha256 = if Path::new(&rom_path).exists() {
            sha256_file(&rom_path)?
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

        // Cover/backdrop paths from DB
        let (cover_path, backdrop_path) = Self::get_art_paths(db, game_id);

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
            created_at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs() as i64,
            emulator_version: None, // TODO: detect from emulator binary
        };

        let bundle = NanopackBundle {
            manifest,
            rom_path: Path::new(&rom_path),
            memcard_dir: memcard_dir.to_path_buf(),
            states_dir: states_dir.to_path_buf(),
            cover_path,
            backdrop_path,
        };

        Ok(bundle)
    }

    fn get_art_paths(db: &rusqlite::Connection, game_id: &str) -> (Option<PathBuf>, Option<PathBuf>) {
        let mut stmt = db.prepare("SELECT cover_path, backdrop_path FROM games WHERE id = ?1")?;
        let row = stmt.query_row([game_id], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
            ))
        })?;
        (
            row.0.map(|p| Path::new(&p)),
            row.1.map(|p| Path::new(&p)),
        )
    }

    /// Write the .nanopack zip archive.
    pub fn write_archive(&self, out_path: &Path) -> std::io::Result<()> {
        let file = fs::File::create(out_path)?;
        let mut zip = ZipWriter::new(file);
        let options = FileOptions::default().compression_method(zip::CompressionMethod::Deflated);

        // Add manifest.json
        let manifest_bytes = serde_json::to_string(&self.manifest)?;
        zip.start_file("manifest.json", options)?;
        zip.write_all(manifest.as_bytes())?;

        // Add ROM
        if self.rom_path.exists() {
            let mut rom_file = fs::File::open(&self.rom_path)?;
            std::io::copy(&mut rom_file, zip)?;
        }

        // Add memcard directory
        if self.memcard_dir.exists() {
            self.add_dir_all(&mut zip, &self.memcard_dir, "memcard/", options)?;
        }

        // Add states directory
        if self.states_dir.exists() {
            self.add_dir_all(&mut zip, &self.states_dir, "states/", options)?;
        }

        // Add cover art
        if let Some(p) = &self.cover_path {
            if p.exists() {
                zip.start_file("cover.jpg", options)?;
                let mut f = fs::File::open(p)?;
                std::io::copy(&mut f, zip)?;
            }
        }

        // Add backdrop art
        if let Some(p) = &self.backdrop_path {
            if p.exists() {
                zip.start_file("backdrop.png", options)?;
                let mut f = fs::File::open(p)?;
                std::io::copy(&mut f, zip)?;
            }
        }

        zip.finish()?;
        Ok(())
    }

    fn add_dir_all(
        zip: &mut ZipWriter<File>,
        dir: &Path,
        prefix: &str,
        options: FileOptions,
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

/// Import a .nanopack archive — registers the game in nano.db.
pub fn import(_archive_path: &Path, _db: &rusqlite::Connection) -> std::io::Result<NanopackBundle> {
    // TODO Phase 4 full: extract zip, read manifest.json, register in nano.db,
    // extract ROM to data/roms/{platform}/, import memcard + states folders,
    // cache IGDB artwork from manifest cover_path/backdrop_path.
    unimplemented!("Nanopack import — implement extraction + DB registration")
}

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
    for mut f in files {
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