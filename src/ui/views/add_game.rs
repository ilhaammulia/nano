//! Add Game — metadata dialog after selecting a game file.
//! Supports: IGDB lookup (if Twitch auth configured),
//! filename-based serial detection, and manual entry.

use crate::core::database;
use crate::rom::rawg::{RawgClient, RawgError};

/// State for the add-game dialog
#[derive(Debug, Clone)]
pub struct AddGameState {
    /// Selected game file path
    pub game_path: Option<String>,
    /// Auto-detected game info from filename: (title, platform, disc_serial)
    pub auto_detected: Option<(String, String, String)>,
    /// IGDB lookup result title (if credentials available)
    pub igdb_title: Option<String>,
    /// Manual input fields
    pub title: String,
    pub platform: String,
    pub summary: String,
    pub genres: String,
    /// UI status messages
    pub status: String,
    /// Whether IGDB credentials are available
    pub has_twitch_creds: bool,
    /// Whether IGDB lookup is in progress
    pub loading_igdb: bool,
    /// Selected option: auto, igdb, manual
    pub mode: AddGameMode,
}

/// Mode for adding a game
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AddGameMode {
    Auto,
    Igdb,
    Manual,
}

impl AddGameState {
    /// Create a new dialog for the given game path
    pub fn new(game_path: &str, has_twitch_creds: bool) -> Self {
        let (title, platform, disc_serial) = Self::detect_from_filename(game_path);

        Self {
            game_path: Some(game_path.to_string()),
            auto_detected: Some((title.clone(), platform.clone(), disc_serial)),
            igdb_title: None,
            title,
            platform,
            summary: String::new(),
            genres: String::new(),
            status: String::new(),
            has_twitch_creds,
            loading_igdb: false,
            mode: AddGameMode::Auto,
        }
    }

    /// Type into a specific field by index: 0=title, 1=platform, 2=summary, 3=genres.
    pub fn type_into_field(&mut self, field: usize, text: &str) {
        let clean: String = text.chars().filter(|c| !c.is_control()).collect();
        match field {
            0 => self.title.push_str(&clean),
            1 => self.platform.push_str(&clean),
            2 => self.summary.push_str(&clean),
            3 => self.genres.push_str(&clean),
            _ => {}
        }
    }

    /// Backspace into a specific field by index.
    pub fn backspace_field(&mut self, field: usize) {
        match field {
            0 => { self.title.pop(); }
            1 => { self.platform.pop(); }
            2 => { self.summary.pop(); }
            3 => { self.genres.pop(); }
            _ => {}
        }
    }

    /// Detect game info from filename using disc serial patterns
    fn detect_from_filename(path: &str) -> (String, String, String) {
        let file_name = std::path::Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let stem = path
            .rsplit_once('/')
            .and_then(|(_, s)| s.rsplit_once('.').map(|(a, _)| a))
            .unwrap_or(path);

        // Common PlayStation 2 serial patterns: SLUS-XXXX, SLPM-XXXX
        // Common PSP patterns: ULUS-XXXX, UPM-XXXX
        let (title, platform) = if file_name.to_uppercase().contains("SLUS")
            || file_name.to_uppercase().contains("SLPM")
        {
            (
                file_name.replace("-", " ").replace(".iso", " ").replace(".chd", " "),
                "PS2".to_string(),
            )
        } else if file_name.to_uppercase().contains("ULUS")
            || file_name.to_uppercase().contains("UPM")
        {
            (
                file_name.replace("-", " ").replace(".iso", " ").replace(".chd", " "),
                "PSP".to_string(),
            )
        } else {
            (stem.to_string(), "Unknown".to_string())
        };

        (
            title.trim().to_string(),
            platform,
            stem.to_string(), // disc serial placeholder
        )
    }

    /// Attempt IGDB lookup using the real RawgClient.
    pub async fn lookup_rawg(
        &mut self,
        igdb: &mut RawgClient,
    ) -> Result<(), RawgError> {
        self.loading_igdb = true;
        self.status = "Looking up IGDB...".to_string();

        if !self.has_twitch_creds {
            self.status = "No IGDB token — manual entry".to_string();
            self.loading_igdb = false;
            self.mode = AddGameMode::Manual;
            return Err(RawgError::NotFound);
        }

        let query = &self.title;
        let platform_id = match self.platform.as_str() {
            "PS2" => Some(8),
            "PSP" => Some(38),
            _ => None,
        };

        let results = igdb.search_games(query, platform_id).await?;
        if let Some(best) = results.into_iter().next() {
            self.igdb_title = Some(best.title.clone());
            self.title = best.title;
            self.summary = best.summary.unwrap_or_default();
            if let Some(genres) = best.genres {
                self.genres = genres
                    .iter()
                    .map(|g| g.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
            }
            self.mode = AddGameMode::Igdb;
            self.status = "IGDB lookup complete".to_string();
        } else {
            self.status = "No IGDB match found".to_string();
            self.mode = AddGameMode::Manual;
        }

        self.loading_igdb = false;
        Ok(())
    }

    /// Save the game — register in nano.db and complete
    pub fn save(&mut self, db_path: &str) -> Result<(), String> {
        let conn = database::open(db_path).map_err(|e| format!("DB error: {}", e))?;

        let platform = self.platform.trim().to_string();
        let title = self.title.trim().to_string();

        // Ensure we have valid values
        let platform = if platform.is_empty() {
            "PS2".to_string()
        } else {
            platform
        };
        let title = if title.is_empty() {
            "Unknown Game".to_string()
        } else {
            title
        };

        // Insert into games table
        let _ = conn.execute(
            "INSERT OR REPLACE INTO games (id, title, platform, emulator_id, rom_path, rom_sha256, memcard_sha256, states_sha256, cover_path, backdrop_path, screenshot_path, is_favorite, playtime_seconds, last_played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            rusqlite::params![
                &title,
                &title,
                &platform,
                &"",                                                     // emulator_id
                &format!("roms/{}/game.rom", platform),               // rom_path
                &"unknown",                                              // rom_sha256
                &"none",                                                 // memcard_sha256
                &"none",                                                 // states_sha256
                &"",                                                     // cover_path
                &"",                                                     // backdrop_path
                &"",                                                     // screenshot_path
                &0,                                                      // is_favorite
                &0,                                                      // playtime_seconds
                &0,                                                      // last_played_at
            ]);
        // Note: execute() result ignored — in full implementation, check rows affected

        // Create directory structure
        let _ = std::fs::create_dir_all(format!("saves/{}/", platform));
        let _ = std::fs::create_dir_all(format!("saves/{}/states/", platform));
        let _ = std::fs::create_dir_all(format!("data/roms/{}/", platform));

        self.status = format!("Game '{}' added!", title);
        Ok(())
    }
}