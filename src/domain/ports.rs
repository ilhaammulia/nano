//! Persistence ports defining the boundary between domain/application and infrastructure.

use crate::domain::models::Game;

/// Parameters for updating a game's metadata from a remote source (e.g. RAWG).
#[derive(Debug, Clone)]
pub struct MetadataUpdate {
    pub title: String,
    pub summary: Option<String>,
    pub genres_json: Option<String>,
    pub release_year: Option<i32>,
    pub rating: Option<f64>,
    pub cover_path: Option<String>,
    pub backdrop_path: Option<String>,
}

/// Repository boundary for reading and mutating game records.
pub trait GameRepository {
    fn load_games(&self, platform: Option<&str>) -> Result<Vec<Game>, String>;
    fn delete_game(&self, id: &str) -> Result<usize, String>;
    fn set_favorite(&self, id: &str, is_favorite: bool) -> Result<(), String>;
    fn record_launch(&self, id: &str, timestamp: i64) -> Result<(), String>;
    fn record_play_session(&self, id: &str, added_seconds: i64, timestamp: i64) -> Result<(), String>;
    fn update_id(&self, old_id: &str, new_id: &str) -> Result<(), String>;
    fn update_metadata(&self, id: &str, meta: &MetadataUpdate) -> Result<(), String>;
}
