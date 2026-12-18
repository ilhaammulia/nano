//! Shared data models matching the nano.db schema and sync manifest.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmulatorEngine {
    pub id: String,          // e.g. "pcsx2", "ppsspp"
    pub name: String,        // e.g. "PCSX2 Qt"
    pub platform: String,    // e.g. "PS2", "PSP"
    pub exe_path: String,
    pub version: Option<String>,
    pub launch_args: String, // headless fullscreen CLI args
    pub saves_dir: String,
    pub states_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: String,                       // disc serial (e.g. "SLUS-20312") or SHA-256
    pub igdb_id: Option<i64>,
    pub title: String,
    pub summary: Option<String>,
    pub genres: Vec<String>,              // stored as JSON array
    pub release_year: Option<i32>,
    pub rating: Option<f64>,
    pub platform: String,
    pub rom_path: String,
    pub emulator_id: String,
    pub cover_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub is_favorite: bool,
    pub playtime_seconds: u64,
    pub last_played_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncStatus {
    Synced,
    CloudNewer,
    PendingUpload,
    Conflict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncManifest {
    pub game_id: String,
    pub device_name: String,
    pub timestamp: i64,
    pub memcard_sha256: String,
    pub states_sha256: String,
    pub emulator_version: Option<String>,
    pub playtime_seconds: u64,
}
