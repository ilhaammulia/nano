//! Local rolling .bak backup manager (data/backups/{game_id}/{timestamp}/) before overwrites.
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::fs;
use std::io::Write;
use std::sync::Mutex;

/// Create a backup snapshot before sync overwrite.
/// Path: data/backups/{game_id}/{timestamp}/
pub fn create_backup(game_id: &str, timestamp: i64) -> std::io::Result<PathBuf> {
    let backup_dir = format!("data/backups/{}/{}/", game_id, timestamp);
    fs::create_dir_all(&backup_dir)?;

    // Copy nano.db
    let db_src = format!("data/nano.db");
    let db_dst = format!("{nano}.bak", nano = backup_dir);
    if Path::new(&db_src).exists() {
        fs::copy(&db_src, &db_dst)?;
    }

    // Copy saves directory for this game
    let saves_src = format!("saves/{}/", game_id);
    if Path::new(&saves_src).exists() {
        let saves_dst = format!("{}/saves/", backup_dir);
        fs::create_dir_all(&saves_dst)?;
        for entry in fs::read_dir(&saves_src)? {
            let entry = entry?;
            let dst = format!("{}/{}", saves_dst, entry.file_name().to_string_lossy());
            fs::copy(entry.path(), &dst)?;
        }
    }

    // Copy states directory for this game
    let states_src = format!("saves/{}/states/", game_id);
    if Path::new(&states_src).exists() {
        let states_dst = format!("{}/states/", backup_dir);
        fs::create_dir_all(&states_dst)?;
        for entry in fs::read_dir(&states_src)? {
            let entry = entry?;
            let dst = format!("{}/{}", states_dst, entry.file_name().to_string_lossy());
            fs::copy(entry.path(), &dst)?;
        }
    }

    Ok(PathBuf::from(backup_dir))
}

/// List available backup snapshots for a game.
pub fn list_backups(game_id: &str) -> Vec<(i64, PathBuf)> {
    let mut results = Vec::new();
    let base = format!("data/backups/{}/", game_id);
    if let Ok(entries) = fs::read_dir(&base) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(stem) = path.file_name().and_then(|n| n.to_str()) {
                    if let Ok(ts) = stem.parse::<i64>() {
                        results.push((ts, path));
                    }
                }
            }
        }
    }
    results.sort_by_key(|(ts, _)| *ts);
    results
}

/// Restore from a backup snapshot.
pub fn restore_backup(game_id: &str, timestamp: i64) -> std::io::Result<()> {
    let backup_dir = format!("data/backups/{}/{}/", game_id, timestamp);
    let db_src = format!("{}/nano.bak", backup_dir);
    let db_dst = "data/nano.db";

    if Path::new(&db_src).exists() {
        fs::copy(&db_src, &db_dst)?;
    }
    Ok(())
}