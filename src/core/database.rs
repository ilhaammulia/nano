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


/// Make sure the emulator rows that games point at exist (games.emulator_id is a
/// foreign key).
pub fn ensure_emulators(conn: &Connection) -> rusqlite::Result<()> {
    for e in crate::emulator::registry::default_profiles() {
        conn.execute(
            "INSERT OR IGNORE INTO emulators (id, name, platform, exe_path, version, launch_args, saves_dir, states_dir)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![e.id, e.name, e.platform, e.exe_path, e.version, e.launch_args, e.saves_dir, e.states_dir],
        )?;
    }
    Ok(())
}

/// Insert a new game row.
pub fn insert_game(conn: &Connection, g: &Game) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO games (id, igdb_id, title, summary, genres, release_year, rating, platform, rom_path, emulator_id, cover_path, backdrop_path, is_favorite, playtime_seconds, last_played_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        rusqlite::params![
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

/// Is a ROM path already registered?
/// Remove a game from the library. Its ROM file, saves and cached art stay on disk.
pub fn delete_game(conn: &Connection, id: &str) -> rusqlite::Result<usize> {
    conn.execute("DELETE FROM sync_records WHERE game_id = ?1", [id])?;
    conn.execute("DELETE FROM games WHERE id = ?1", [id])
}

pub fn rom_exists(conn: &Connection, rom_path: &str) -> bool {
    conn.query_row("SELECT 1 FROM games WHERE rom_path = ?1", [rom_path], |_| Ok(()))
        .is_ok()
}

/// Is a game id already taken?
pub fn id_exists(conn: &Connection, id: &str) -> bool {
    conn.query_row("SELECT 1 FROM games WHERE id = ?1", [id], |_| Ok(())).is_ok()
}

#[cfg(test)]
mod delete_tests {
    use super::*;

    #[test]
    fn delete_game_removes_game_and_its_sync_record() {
        let conn = open(":memory:").unwrap();
        ensure_emulators(&conn).unwrap();
        conn.execute(
            "INSERT INTO games (id, title, platform, emulator_id, rom_path) VALUES ('SLUS-1', 'Test', 'PS2', 'pcsx2', '/x.iso')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sync_records (game_id, local_memcard_hash, local_states_hash, last_synced_at, sync_status, remote_provider)
             VALUES ('SLUS-1', 'm', 's', 0, 'synced', 'webdav')",
            [],
        )
        .unwrap();

        assert_eq!(delete_game(&conn, "SLUS-1").unwrap(), 1);
        let games: i64 = conn.query_row("SELECT COUNT(*) FROM games", [], |r| r.get(0)).unwrap();
        let syncs: i64 = conn.query_row("SELECT COUNT(*) FROM sync_records", [], |r| r.get(0)).unwrap();
        assert_eq!(games, 0);
        assert_eq!(syncs, 0);
    }
}
