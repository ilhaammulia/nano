//! Persistence adapter for the SQLite database (`data/nano.db`).

use crate::domain::models::{EmulatorEngine, Game};
use crate::domain::ports::{GameRepository, MetadataUpdate};
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::path::Path;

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
    rom_md5 TEXT,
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

pub const INDEXES: &str = r#"
CREATE INDEX IF NOT EXISTS idx_games_platform ON games(platform);
CREATE INDEX IF NOT EXISTS idx_games_title ON games(title COLLATE NOCASE);
CREATE INDEX IF NOT EXISTS idx_games_rom_path ON games(rom_path);
CREATE INDEX IF NOT EXISTS idx_games_last_played ON games(last_played_at DESC);
CREATE INDEX IF NOT EXISTS idx_games_favorite ON games(is_favorite);
CREATE INDEX IF NOT EXISTS idx_games_rom_md5 ON games(rom_md5);
"#;

fn ensure_rom_md5_column(conn: &Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(games)")?;
    let has_col = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .filter_map(Result::ok)
        .any(|name| name == "rom_md5");
    drop(stmt);
    if !has_col {
        conn.execute("ALTER TABLE games ADD COLUMN rom_md5 TEXT", [])?;
    }
    Ok(())
}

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
    ensure_rom_md5_column(&conn)?;
    conn.execute_batch(INDEXES)?;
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
#[allow(dead_code)]
pub fn insert_game(conn: &Connection, g: &Game) -> rusqlite::Result<()> {
    insert_game_with_md5(conn, g, None)
}

/// Insert a new game row along with its optional lowercase hex MD5 hash.
pub fn insert_game_with_md5(conn: &Connection, g: &Game, rom_md5: Option<&str>) -> rusqlite::Result<()> {
    let md5_norm = rom_md5.map(|h| h.trim().to_ascii_lowercase()).filter(|h| !h.is_empty());
    let mut stmt = conn.prepare_cached(
        "INSERT INTO games (id, igdb_id, title, summary, genres, release_year, rating, platform, rom_path, emulator_id, cover_path, backdrop_path, is_favorite, playtime_seconds, last_played_at, rom_md5)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
    )?;
    stmt.execute(params![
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
        md5_norm,
    ])?;
    Ok(())
}

/// Insert multiple games inside a single SQLite transaction.
/// Returns the ids of successfully inserted games and `(title, error)` pairs for any failures.
pub fn insert_games_batch(
    conn: &Connection,
    items: &[(Game, Option<String>)],
) -> rusqlite::Result<(Vec<String>, Vec<(String, String)>)> {
    if items.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let tx = conn.unchecked_transaction()?;
    let mut added_ids = Vec::with_capacity(items.len());
    let mut failed = Vec::new();
    for (g, md5) in items {
        match insert_game_with_md5(&tx, g, md5.as_deref()) {
            Ok(()) => added_ids.push(g.id.clone()),
            Err(e) => failed.push((g.title.clone(), e.to_string())),
        }
    }
    tx.commit()?;
    Ok((added_ids, failed))
}

/// Load `(id -> title)` for the requested game IDs in a single query to avoid N+1 lookups.
pub fn load_titles_by_ids(conn: &Connection, ids: &[String]) -> rusqlite::Result<HashMap<String, String>> {
    let mut out = HashMap::with_capacity(ids.len());
    if ids.is_empty() {
        return Ok(out);
    }
    let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let mut stmt = conn.prepare_cached("SELECT id, title FROM games")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, title) = row?;
        if wanted.contains(id.as_str()) {
            out.insert(id, title);
        }
    }
    Ok(out)
}

/// Normalize a ROM path for fast case- and slash-insensitive duplicate matching.
pub fn normalize_rom_path(path: &str) -> String {
    path.trim().replace('\\', "/").to_ascii_lowercase()
}

/// Normalize a filename (basename only) for fast case- and separator-insensitive duplicate matching.
pub fn normalize_filename(path: &Path) -> String {
    let raw = path.to_string_lossy();
    raw.rsplit(['/', '\\'])
        .next()
        .map(|f| f.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

/// In-memory lookup sets loaded once from SQLite before single or batch imports.
#[derive(Debug, Clone, Default)]
pub struct ImportLookup {
    pub ids: HashSet<String>,
    pub rom_paths: HashSet<String>,
    pub filenames: HashSet<String>,
    pub md5s: HashSet<String>,
}

impl ImportLookup {
    /// Load all existing game identifiers, normalized paths, filenames, and MD5 hashes in one query.
    pub fn load(conn: &Connection) -> rusqlite::Result<Self> {
        let mut lookup = Self::default();
        let mut stmt = conn.prepare_cached("SELECT id, rom_path, rom_md5 FROM games")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?;
        for row in rows {
            let (id, rom_path, rom_md5) = row?;
            lookup.ids.insert(id);
            let norm_path = normalize_rom_path(&rom_path);
            if !norm_path.is_empty() {
                lookup.rom_paths.insert(norm_path);
            }
            let fname = normalize_filename(Path::new(&rom_path));
            if !fname.is_empty() {
                lookup.filenames.insert(fname);
            }
            if let Some(h) = rom_md5 {
                let norm_h = h.trim().to_ascii_lowercase();
                if !norm_h.is_empty() {
                    lookup.md5s.insert(norm_h);
                }
            }
        }
        Ok(lookup)
    }

    pub fn has_path_or_filename(&self, path: &Path) -> bool {
        let norm_path = normalize_rom_path(&path.to_string_lossy());
        if !norm_path.is_empty() && self.rom_paths.contains(&norm_path) {
            return true;
        }
        let fname = normalize_filename(path);
        !fname.is_empty() && self.filenames.contains(&fname)
    }

    pub fn has_filename(&self, name: &str) -> bool {
        let norm = name.trim().to_ascii_lowercase();
        !norm.is_empty() && self.filenames.contains(&norm)
    }

    pub fn has_md5(&self, md5_hex: &str) -> bool {
        let norm = md5_hex.trim().to_ascii_lowercase();
        !norm.is_empty() && self.md5s.contains(&norm)
    }

    pub fn record(&mut self, id: &str, rom_path: &str, md5_hex: Option<&str>) {
        self.ids.insert(id.to_string());
        let norm_path = normalize_rom_path(rom_path);
        if !norm_path.is_empty() {
            self.rom_paths.insert(norm_path);
        }
        let fname = normalize_filename(Path::new(rom_path));
        if !fname.is_empty() {
            self.filenames.insert(fname);
        }
        if let Some(h) = md5_hex {
            let norm_h = h.trim().to_ascii_lowercase();
            if !norm_h.is_empty() {
                self.md5s.insert(norm_h);
            }
        }
    }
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

/// Move a game to another platform and the emulator that runs it.
pub fn update_platform(conn: &Connection, id: &str, platform: &str, emulator_id: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE games SET platform = ?1, emulator_id = ?2 WHERE id = ?3",
        params![platform, emulator_id, id],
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_game(id: &str, title: &str, rom_path: &str) -> Game {
        Game {
            id: id.to_string(),
            igdb_id: None,
            title: title.to_string(),
            summary: None,
            genres: Vec::new(),
            release_year: None,
            rating: None,
            platform: "PS2".to_string(),
            rom_path: rom_path.to_string(),
            emulator_id: "pcsx2".to_string(),
            cover_path: None,
            backdrop_path: None,
            is_favorite: false,
            playtime_seconds: 0,
            last_played_at: None,
        }
    }

    #[test]
    fn creates_hot_column_indexes_and_md5_lookup() {
        let conn = open(":memory:").unwrap();
        ensure_emulators(&conn, &crate::emulator::registry::default_profiles()).unwrap();
        let indexes: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'games'")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        for expected in [
            "idx_games_platform",
            "idx_games_title",
            "idx_games_rom_path",
            "idx_games_last_played",
            "idx_games_favorite",
            "idx_games_rom_md5",
        ] {
            assert!(indexes.iter().any(|i| i == expected), "missing index {expected}: {indexes:?}");
        }

        let batch = vec![
            (sample_game("G1", "Alpha", r"C:\ROMs\PS2\Alpha.iso"), Some("AABBCCDD".to_string())),
            (sample_game("G2", "Beta", "/roms/ps2/Beta.iso"), None),
        ];
        let (added, failed) = insert_games_batch(&conn, &batch).unwrap();
        assert_eq!(added, vec!["G1", "G2"]);
        assert!(failed.is_empty());

        let lookup = ImportLookup::load(&conn).unwrap();
        assert!(lookup.has_path_or_filename(Path::new("c:/roms/ps2/alpha.iso")));
        assert!(lookup.has_path_or_filename(Path::new("/other/folder/ALPHA.ISO")));
        assert!(lookup.has_md5("aabbccdd"));
        assert!(!lookup.has_md5("11223344"));

        let titles = load_titles_by_ids(&conn, &["G2".to_string()]).unwrap();
        assert_eq!(titles.get("G2").map(String::as_str), Some("Beta"));
    }
}
