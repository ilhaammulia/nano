//! Apache OpenDAL operator builder + bidirectional sync machine.
//! Canonical remote path: /nano-cloud/saves/{platform}/{game_id}/
//!
//! Sync lifecycle:
//!   1. Pre-launch pull:  compare SHA-256 hashes against remote manifest.json;
//!      snapshot local saves to data/backups/{game_id}/{timestamp}/ before
//!      downloading newer remote memcard.zip (and states.zip only if
//!      emulator_version matches the local binary).
//!   2. Post-exit atomic push:  zip modified saves on exit, upload via .tmp
//!   atomic rename, update manifest.json with device name, timestamp, and playtime.
//!   3. Offline queue & conflict modal:  queued offline handheld sessions in
//!   nano.db for automatic background retry when back online, and presents a
//!   side-by-side GPUI Local vs Cloud comparison modal if two devices diverge
//!   offline.

use std::path::Path;
use serde::{Deserialize, Serialize};

/// Remote OpenDAL operator configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenDALConfig {
    /// Provider name: "webdav", "s3", "gcs", "azure", "azure_blob", "gcs", "ftp", "swift"
    pub provider: String,
    /// Remote root prefix (default: "/nano-cloud/saves")
    pub remote_root: String,
    /// Optional endpoint override (e.g. MinIO http://localhost:9000)
    pub endpoint: Option<String>,
    /// Access key / auth credentials
    pub access_key: String,
    /// Secret key / auth credentials
    pub secret_key: String,
    /// Optional region (e.g. "us-east-1", "eu-west-1")
    pub region: Option<String>,
}

impl Default for OpenDALConfig {
    fn default() -> Self {
        Self {
            provider: "webdav".into(),
            remote_root: "/nano-cloud/saves".into(),
            endpoint: None,
            access_key: String::new(),
            secret_key: String::new(),
            region: None,
        }
    }
}

/// Sync manifest persisted locally per game.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncManifest {
    pub game_id: String,
    pub local_memcard_hash: String,
    pub local_states_hash: String,
    pub last_synced_at: i64,
    pub sync_status: SyncStatus,
    pub remote_provider: String,
    pub device_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncStatus {
    Synced,
    CloudNewer,
    PendingUpload,
    Conflict,
}

/// Pre-launch sync: pull remote saves if newer, snapshot local before overwrite.
pub fn pre_launch_sync(
    config: &OpenDALConfig,
    game_id: &str,
    db: &rusqlite::Connection,
) -> std::io::Result<SyncManifest> {
    // TODO Phase 4 full:
    // - Build OpenDAL operator from config.provider + credentials
    // - Compare local_memcard_hash / local_states_hash against remote manifest.json
    // - If remote newer: snapshot local to data/backups/{game_id}/{timestamp}/
    //   then download memcard.zip + states.zip (version check)
    // - If local newer: queue for post-exit upload
    // - Update sync_records table in nano.db
    unimplemented!("OpenDAL pre-launch sync — implement operator build + hash compare + download")
}

/// Post-exit atomic push: zip saves, upload via .tmp rename, update manifest.
pub fn post_exit_sync(
    config: &OpenDALConfig,
    game_id: &str,
    db: &rusqlite::Connection,
    device_name: &str,
    playtime_seconds: u64,
) -> std::io::Result<SyncManifest> {
    // TODO Phase 4 full:
    // - Zip modified saves to a temp file {game_id}.tmp
    // - Upload via OpenDAL with atomic .tmp rename
    // - Update manifest.json on remote with device_name, timestamp, playtime
    // - Update sync_records in nano.db: set sync_status = "synced"
    // - Return updated SyncManifest
    unimplemented!("OpenDAL post-exit sync — implement zip+upload + DB update")
}

/// Queue an offline sync for when the device comes back online.
pub fn queue_offline_sync(
    db: &rusqlite::Connection,
    game_id: &str,
    local_memcard_hash: &str,
    local_states_hash: &str,
    playtime_seconds: u64,
) -> std::io::Result<()> {
    // TODO Phase 4 full:
    // - Insert row into sync_records with sync_status = "pending_upload"
    //   and remote_provider = config.provider
    // - On next online session, pre_launch_sync will retry automatically
    unimplemented!("Offline sync queue — implement DB insert + retry on reconnect")
}
