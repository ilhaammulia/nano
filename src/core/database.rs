//! Portable SQLite database (data/nano.db): schema, migrations, CRUD.
use crate::core::models::Game;
use rusqlite::Connection;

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
    let mut stmt = conn.prepare(sql)?;
    let map_row = |row: &rusqlite::Row| {
        Ok(Game {
            id: row.get(0)?,
            igdb_id: row.get(1)?,
            title: row.get(2)?,
            summary: row.get(3)?,
            genres: row.get::<_, String>(4).map(|s| serde_json::from_str(&s).unwrap_or_default()).unwrap_or_default(),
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
