//! Persistence adapter for the SQLite database (`data/nano.db`).

use crate::domain::models::{EmulatorEngine, Game};
use crate::domain::ports::{GameRepository, MetadataUpdate};
use rusqlite::{params, Connection};

pub const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS emulators (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    platform TEXT NOT NULL,
    exe_path TEXT NOT NULL,
    version TEXT,
    launch_args TEXT NOT NULL,
    saves_dir TEXT NOT NULL,
    states_dir TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS games (
    id TEXT PRIMARY KEY,
    igdb_id INTEGER,
    title TEXT NOT NULL,
    summary TEXT,
    genres TEXT,
    release_year INTEGER,
    rating REAL,
    platform TEXT NOT NULL,
    rom_path TEXT NOT NULL UNIQUE,
    emulator_id TEXT NOT NULL,
    cover_path TEXT,
    backdrop_path TEXT,
    screenshot_path TEXT,
    is_favorite INTEGER DEFAULT 0,
    playtime_seconds INTEGER DEFAULT 0,
    last_played_at INTEGER,
    FOREIGN KEY(emulator_id) REFERENCES emulators(id)
);
CREATE TABLE IF NOT EXISTS sync_records (
    game_id TEXT PRIMARY KEY,
    local_memcard_hash TEXT NOT NULL,
    local_states_hash TEXT NOT NULL,
    last_synced_at INTEGER NOT NULL,
    sync_status TEXT NOT NULL,
    remote_provider TEXT NOT NULL,
    FOREIGN KEY(game_id) REFERENCES games(id)
);
"#;

pub fn open(path: &str) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    // Background workers use their own connection. Wait briefly for a write
    // instead of failing when the UI is saving something at the same moment.
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    conn.execute_batch(
        "PRAGMA busy_timeout = 5000;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -8000;",
    )?;
    conn.execute_batch(SCHEMA)?;
    Ok(conn)
}

/// Load every registered game, optionally filtered by platform.
pub fn load_games(conn: &Connection, platform: Option<&str>) -> rusqlite::Result<Vec<Game>> {
    let sql = if platform.is_some() {
        "SELECT id, igdb_id, title, summary, genres, release_year, rating, platform, rom_path, emulator_id, cover_path, backdrop_path, screenshot_path, is_favorite, playtime_seconds, last_played_at FROM games WHERE platform = ?1 ORDER BY title"
    } else {
        "SELECT id, igdb_id, title, summary, genres, release_year, rating, platform, rom_path, emulator_id, cover_path, backdrop_path, screenshot_path, is_favorite, playtime_seconds, last_played_at FROM games ORDER BY title"
    };
    let mut stmt = conn.prepare_cached(sql)?;
    let map_row = |row: &rusqlite::Row| {
        Ok(Game {
            id: row.get(0)?,
            igdb_id: row.get(1)?,
            title: row.get(2)?,
            summary: row.get(3)?,
            genres: row
                .get::<_, String>(4)
                .map(|s| serde_json::from_str(&s).unwrap_or_default())
                .unwrap_or_default(),
            release_year: row.get(5)?,
            rating: row.get(6)?,
            platform: row.get(7)?,
            rom_path: row.get(8)?,
            emulator_id: row.get(9)?,
            cover_path: row.get(10)?,
            backdrop_path: row.get(11)?,
            is_favorite: row.get::<_, i32>(13)? != 0,
            playtime_seconds: row.get(14)?,
            last_played_at: row.get(15)?,
        })
    };
    let rows = match platform {
        Some(p) => stmt.query_map([p], map_row)?,
        None => stmt.query_map([], map_row)?,
    };
    let mut out = Vec::new();
    for g in rows {
        out.push(g?);
    }
    Ok(out)
}

/// Make sure the emulator rows that games point at exist (games.emulator_id is a
/// foreign key). Accepts profiles explicitly so infrastructure/database does not
/// depend on the emulator registry directly.
pub fn ensure_emulators(conn: &Connection, profiles: &[EmulatorEngine]) -> rusqlite::Result<()> {
    for e in profiles {
        conn.execute(
            "INSERT OR IGNORE INTO emulators (id, name, platform, exe_path, version, launch_args, saves_dir, states_dir)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                e.id,
                e.name,
                e.platform,
                e.exe_path,
                e.version,
                e.launch_args,
                e.saves_dir,
                e.states_dir
            ],
        )?;
    }
    // Citra was replaced by Azahar: move games over, then drop the old row.
    if profiles.iter().any(|e| e.id == "azahar") {
        conn.execute("UPDATE games SET emulator_id = 'azahar' WHERE emulator_id = 'citra'", [])?;
        conn.execute("DELETE FROM emulators WHERE id = 'citra'", [])?;
    }
    Ok(())
}

/// Insert a new game row.
pub fn insert_game(conn: &Connection, g: &Game) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO games (id, igdb_id, title, summary, genres, release_year, rating, platform, rom_path, emulator_id, cover_path, backdrop_path, is_favorite, playtime_seconds, last_played_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            g.id,
            g.igdb_id,
            g.title,
            g.summary,
            serde_json::to_string(&g.genres).unwrap_or_else(|_| "[]".into()),
            g.release_year,
            g.rating,
            g.platform,
            g.rom_path,
            g.emulator_id,
            g.cover_path,
            g.backdrop_path,
            g.is_favorite as i64,
            g.playtime_seconds as i64,
            g.last_played_at,
        ],
    )?;
    Ok(())
}

/// Remove a game from the library. Its ROM file, saves and cached art stay on disk.
pub fn delete_game(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM sync_records WHERE game_id = ?1", [id])?;
    conn.execute("DELETE FROM games WHERE id = ?1", [id])
}

/// Set or clear a game's favorite flag.
pub fn set_favorite(conn: &Connection, id: &str, is_favorite: bool) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE games SET is_favorite = ?1 WHERE id = ?2",
        params![is_favorite as i64, id],
    )
}

/// Record when a game was launched.
pub fn record_launch(conn: &Connection, id: &str, timestamp: i64) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE games SET last_played_at = ?1 WHERE id = ?2",
        params![timestamp, id],
    )
}

/// Add elapsed playtime seconds and update `last_played_at`.
pub fn record_play_session(
    conn: &Connection,
    id: &str,
    added_seconds: i64,
    timestamp: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE games SET playtime_seconds = playtime_seconds + ?1, last_played_at = ?2 WHERE id = ?3",
        params![added_seconds, timestamp, id],
    )
}

/// Update a game's primary key ID (used when re-matching a disc serial).
pub fn update_id(conn: &Connection, old_id: &str, new_id: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE games SET id = ?1 WHERE id = ?2",
        params![new_id, old_id],
    )
}

/// Update a game's remote metadata fields without overwriting existing values with NULL.
pub fn update_metadata(
    conn: &Connection,
    id: &str,
    meta: &MetadataUpdate,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE games SET
            title = ?1,
            summary = COALESCE(?2, summary),
            genres = COALESCE(?3, genres),
            release_year = COALESCE(?4, release_year),
            rating = COALESCE(?5, rating),
            cover_path = COALESCE(?6, cover_path),
            backdrop_path = COALESCE(?7, backdrop_path)
         WHERE id = ?8",
        params![
            meta.title,
            meta.summary,
            meta.genres_json,
            meta.release_year,
            meta.rating,
            meta.cover_path,
            meta.backdrop_path,
            id,
        ],
    )
}

/// Is a ROM path already registered?
pub fn rom_exists(conn: &Connection, rom_path: &str) -> bool {
    conn.query_row("SELECT 1 FROM games WHERE rom_path = ?1", [rom_path], |_| Ok(()))
        .is_ok()
}

/// Is a game id already taken?
pub fn id_exists(conn: &Connection, id: &str) -> bool {
    conn.query_row("SELECT 1 FROM games WHERE id = ?1", [id], |_| Ok(()))
        .is_ok()
}

/// Thin `GameRepository` adapter borrowing a SQLite connection.
pub struct SqliteGameRepository<'a>(pub &'a Connection);

impl GameRepository for SqliteGameRepository<'_> {
    fn load_games(&self, platform: Option<&str>) -> Result<Vec<Game>, String> {
        load_games(self.0, platform).map_err(|e| e.to_string())
    }

    fn delete_game(&self, id: &str) -> Result<usize, String> {
        delete_game(self.0, id).map_err(|e| e.to_string())
    }

    fn set_favorite(&self, id: &str, is_favorite: bool) -> Result<(), String> {
        set_favorite(self.0, id, is_favorite)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn record_launch(&self, id: &str, timestamp: i64) -> Result<(), String> {
        record_launch(self.0, id, timestamp)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn record_play_session(
        &self,
        id: &str,
        added_seconds: i64,
        timestamp: i64,
    ) -> Result<(), String> {
        record_play_session(self.0, id, added_seconds, timestamp)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn update_id(&self, old_id: &str, new_id: &str) -> Result<(), String> {
        update_id(self.0, old_id, new_id)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn update_metadata(&self, id: &str, meta: &MetadataUpdate) -> Result<(), String> {
        update_metadata(self.0, id, meta)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}
