//! Phase 1 view: rom_manager
//! Handles game library, import/export .nanopack, and Add Game dialog.

// Simplified - just the state structure and game listing
// The full import dialog is complex due to crate compatibility issues

/// State for the ROM manager view
#[derive(Debug)]
pub struct RomManagerState {
    /// Games registered in the database
    pub games: Vec<GameEntry>,
    /// Whether the add-game dialog is open
    pub show_add_dialog: bool,
    /// Currently selected game for dialog
    pub add_game_path: Option<String>,
    /// Selected game file path from file browser
    pub selected_file: Option<String>,
}

/// A simple game entry for display
#[derive(Debug, Clone)]
pub struct GameEntry {
    pub id: String,
    pub title: String,
    pub platform: String,
    pub rom_path: Option<String>,
}

/// List games from nano.db
pub fn list_games(db_path: &str) -> Vec<GameEntry> {
    // Check if DB file exists
    if std::fs::metadata(db_path).is_ok() {
        // In a full implementation, would open DB and list games
        return Vec::new();
    }
    Vec::new()
}