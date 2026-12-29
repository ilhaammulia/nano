//! Use cases and framework-free state orchestration over `domain` and repository/filesystem ports.

use crate::domain::library::{AddReport, LibraryFilter, LibrarySort, LibraryState, ProgressState};
use crate::domain::models::{EmulatorEngine, Game};
use crate::domain::ports::{GameRepository, MetadataUpdate};
use crate::domain::save::{ago, human_size, matches_game, norm, SaveGroup, SaveItem};
use crate::emulator::{preflight, registry, runner};
use crate::infrastructure::saves_fs;
use crate::sync::cloud::{self, CloudCfg, SyncReport};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// Orchestrates game library queries, filtering/sorting, and mutations via a `GameRepository`.
pub struct LibraryUseCase<'a, R: GameRepository> {
    repo: &'a R,
}

impl<'a, R: GameRepository> LibraryUseCase<'a, R> {
    pub fn new(repo: &'a R) -> Self {
        Self { repo }
    }

    pub fn load_games(&self, platform: Option<&str>) -> Result<Vec<Game>, String> {
        self.repo.load_games(platform)
    }

    pub fn refresh_state(&self, state: &mut LibraryState, platform: Option<&str>) -> Result<(), String> {
        let all = self.repo.load_games(platform)?;
        state.refresh(&all);
        Ok(())
    }

    pub fn delete_game(&self, id: &str) -> Result<usize, String> {
        self.repo.delete_game(id)
    }

    pub fn set_favorite(&self, id: &str, is_favorite: bool) -> Result<(), String> {
        self.repo.set_favorite(id, is_favorite)
    }

    pub fn record_launch(&self, id: &str, timestamp: i64) -> Result<(), String> {
        self.repo.record_launch(id, timestamp)
    }

    pub fn record_play_session(
        &self,
        id: &str,
        added_seconds: i64,
        timestamp: i64,
    ) -> Result<(), String> {
        self.repo.record_play_session(id, added_seconds, timestamp)
    }

    pub fn update_id(&self, old_id: &str, new_id: &str) -> Result<(), String> {
        self.repo.update_id(old_id, new_id)
    }

    pub fn update_metadata(&self, id: &str, meta: &MetadataUpdate) -> Result<(), String> {
        self.repo.update_metadata(id, meta)
    }
}

/// Orchestrates save discovery, grouping, backups, and folder actions.
pub struct SavesUseCase;

impl SavesUseCase {
    pub fn scan_groups(games: &[Game]) -> Vec<SaveGroup> {
        saves_fs::scan_groups(games)
    }

    pub fn items() -> Vec<SaveItem> {
        saves_fs::items()
    }

    pub fn stamp() -> (usize, Option<SystemTime>) {
        saves_fs::stamp()
    }

    pub fn target_dir(kind: &str) -> Option<PathBuf> {
        saves_fs::target_dir(kind)
    }

    pub fn size_of(path: &Path) -> u64 {
        saves_fs::size_of(path)
    }

    pub fn newest(path: &Path) -> Option<SystemTime> {
        saves_fs::newest(path)
    }

    pub fn backup(src: &Path, backups_dir: &Path) -> std::io::Result<PathBuf> {
        saves_fs::backup(src, backups_dir)
    }

    pub fn open_folder(path: &Path) -> std::io::Result<()> {
        saves_fs::open_folder(path)
    }
}

/// Orchestrates emulator availability checks, INI preflight patching, and launching.
pub struct EmulatorUseCase;

impl EmulatorUseCase {
    pub fn default_profiles() -> Vec<EmulatorEngine> {
        registry::default_profiles()
    }

    pub fn is_available(engine: &EmulatorEngine) -> bool {
        registry::is_available(engine)
    }

    pub fn ensure_emulators(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
        crate::infrastructure::database::ensure_emulators(conn, &Self::default_profiles())
    }

    pub fn patch_pcsx2_ini(ini_path: &str) -> io::Result<()> {
        preflight::patch_pcsx2_ini(ini_path)
    }

    pub fn patch_ppsspp_ini(ini_path: &str) -> io::Result<()> {
        preflight::patch_ppsspp_ini(ini_path)
    }

    pub fn launch(engine: &EmulatorEngine, rom_path: &str) -> io::Result<runner::LaunchHandle> {
        runner::launch(engine, rom_path)
    }
}

/// Orchestrates ROM scanning/importing, disc serial re-matching, `.nanopack` bundling, and RAWG enrichment.
pub struct RomUseCase;

impl RomUseCase {
    pub fn add_games_with(
        paths: &[PathBuf],
        conn: &rusqlite::Connection,
        data_dir: &Path,
        progress: impl Fn(usize, usize, &str),
    ) -> crate::rom::library::AddReport {
        crate::rom::library::add_games_with(paths, conn, data_dir, progress)
    }

    pub fn fix_match(game: &mut Game, conn: &rusqlite::Connection) -> Result<String, String> {
        // Correct the console first: it helps even when the disc has no serial.
        crate::rom::library::correct_platform(game, conn).map_err(|e| e.to_string())?;
        let serial = crate::rom::scanner::extract_serial(&game.rom_path)
            .ok_or_else(|| "No serial found in ROM file".to_string())?;
        let old_id = game.id.clone();
        game.id = serial.clone();
        let repo = crate::infrastructure::database::SqliteGameRepository(conn);
        LibraryUseCase::new(&repo).update_id(&old_id, &serial)?;
        Ok(serial)
    }

    pub fn export_nanopack(
        game: &Game,
        conn: &rusqlite::Connection,
        out_path: &Path,
    ) -> Result<(), String> {
        let bundle = crate::rom::bundler::NanopackBundle::export(&game.id, conn)
            .map_err(|e| format!("Export error: {}", e))?;
        bundle
            .write_archive(out_path)
            .map_err(|e| format!("Write error: {}", e))
    }

    pub fn import_nanopack(
        archive_path: &Path,
        conn: &rusqlite::Connection,
        data_dir: &Path,
    ) -> Result<Game, String> {
        let _ = EmulatorUseCase::ensure_emulators(conn);
        let bundle = crate::rom::bundler::NanopackBundle::import(archive_path, conn, data_dir)
            .map_err(|e| format!("Import error: {}", e))?;
        Ok(Game {
            id: bundle.manifest.game_id.clone(),
            igdb_id: None,
            title: bundle.manifest.title.clone(),
            summary: None,
            genres: Vec::new(),
            release_year: None,
            rating: None,
            platform: bundle.manifest.platform.clone(),
            rom_path: bundle.rom_path.to_string_lossy().into_owned(),
            emulator_id: bundle.manifest.emulator_id.clone(),
            cover_path: bundle.manifest.cover_path.clone(),
            backdrop_path: bundle.manifest.backdrop_path.clone(),
            is_favorite: false,
            playtime_seconds: 0,
            last_played_at: None,
        })
    }

    pub async fn enrich_with_rawg(
        game_id: &str,
        db: Arc<Mutex<rusqlite::Connection>>,
        rawg: &mut crate::rom::rawg::RawgClient,
    ) -> io::Result<Option<crate::rom::bundler::Enriched>> {
        crate::rom::bundler::NanopackBundle::enrich_with_rawg(game_id, db, rawg).await
    }

    pub async fn enrich_with_rawg_from_rom(
        game_id: &str,
        db: Arc<Mutex<rusqlite::Connection>>,
        rawg: &mut crate::rom::rawg::RawgClient,
    ) -> io::Result<Option<crate::rom::bundler::Enriched>> {
        crate::rom::bundler::NanopackBundle::enrich_with_rawg_from_rom(game_id, db, rawg).await
    }
}

/// Orchestrates configuration loading, updates, and persistence.
pub struct SettingsUseCase;

impl SettingsUseCase {
    pub fn load(path: &Path) -> io::Result<crate::core::config::NanoConfig> {
        crate::core::config::NanoConfig::load(path)
    }

    pub fn save(cfg: &crate::core::config::NanoConfig, path: &Path) -> io::Result<()> {
        cfg.save(path)
    }

    pub fn update_and_save(
        config: &Arc<Mutex<crate::core::config::NanoConfig>>,
        path: &Path,
        update: impl FnOnce(&mut crate::core::config::NanoConfig),
    ) -> Result<(), String> {
        let mut cfg = config.lock().map_err(|e| e.to_string())?;
        update(&mut cfg);
        cfg.save(path).map_err(|e| e.to_string())
    }
}

/// Orchestrates cloud save authentication, one-shot syncs, and background save watching.
pub struct CloudSyncUseCase;

impl CloudSyncUseCase {
    pub fn login(url: &str, username: &str, password: &str) -> Result<(String, bool), String> {
        cloud::login(url, username, password)
    }

    pub fn sync_all(cfg: &CloudCfg, data_dir: &Path, quiet: bool) -> Result<SyncReport, String> {
        cloud::sync_all(cfg, data_dir, quiet)
    }

    pub fn resolve_conflict(
        cfg: &CloudCfg,
        data_dir: &Path,
        conflict: &cloud::SaveConflict,
        use_local: bool,
    ) -> Result<String, String> {
        cloud::resolve_conflict(cfg, data_dir, conflict, use_local)
    }

    pub fn watch(
        cfg: CloudCfg,
        data_dir: PathBuf,
        running: Arc<AtomicBool>,
        busy: Arc<AtomicBool>,
        result: Arc<Mutex<Option<String>>>,
    ) {
        cloud::watch(cfg, data_dir, running, busy, result)
    }
}

pub type DomainAddReport = AddReport;
pub type DomainLibraryFilter = LibraryFilter;
pub type DomainLibrarySort = LibrarySort;
pub type DomainProgressState = ProgressState;

pub fn normalize_save_key(name: &str) -> String {
    norm(name)
}

pub fn save_matches_game(save_name: &str, game: &Game) -> bool {
    matches_game(save_name, game)
}

pub fn format_save_size(bytes: u64) -> String {
    human_size(bytes)
}

pub fn format_relative_age(time: Option<SystemTime>) -> String {
    ago(time)
}
