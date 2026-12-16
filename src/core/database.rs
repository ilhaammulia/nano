//! Portable SQLite database (data/nano.db): schema, migrations, CRUD.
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
