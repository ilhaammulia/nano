//! RetroAchievements Web API client for looking up game achievement progress.
//! Uses the user's username and Web API key from `nano.toml` (`[retroachievements]`).

use reqwest::Client;
use serde::Deserialize;
use std::sync::OnceLock;
use std::time::Duration;

const API_BASE: &str = "https://retroachievements.org/API";

/// Official RetroAchievements console IDs for platforms supported by Nano.
pub fn console_id_for_platform(platform: &str) -> Option<u32> {
    match platform.to_ascii_uppercase().as_str() {
        "PS1" | "PSX" => Some(12),
        "GC" | "GAMECUBE" => Some(16),
        "PS2" => Some(21),
        "PSP" => Some(41),
        "3DS" | "N3DS" => Some(62),
        _ => None,
    }
}

/// Summary entry returned by `API_GetGameList.php`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct RaGameEntry {
    #[serde(rename = "ID")]
    pub id: u64,
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "NumAchievements", default)]
    pub num_achievements: u32,
}

/// Achievement progress summary returned by `API_GetGameInfoAndUserProgress.php`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct GameProgress {
    #[serde(rename = "ID")]
    pub game_id: u64,
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "NumAchievements", default)]
    pub num_achievements: u32,
    #[serde(rename = "NumAwardedToUser", default)]
    pub num_awarded: u32,
    #[serde(rename = "NumAwardedToUserHardcore", default)]
    pub num_awarded_hardcore: u32,
    #[serde(rename = "UserCompletion", default)]
    pub user_completion: Option<String>,
}

impl GameProgress {
    /// Highest earned count across casual and hardcore modes.
    pub fn earned(&self) -> u32 {
        self.num_awarded.max(self.num_awarded_hardcore)
    }

    /// Completion percentage in `0.0..=100.0`.
    pub fn percent(&self) -> f32 {
        if self.num_achievements == 0 {
            return 0.0;
        }
        ((self.earned() as f32 / self.num_achievements as f32) * 100.0).min(100.0)
    }

    /// Compact label for Game Hub, e.g. `"12 / 40 (30%)"`.
    pub fn summary_label(&self) -> String {
        if self.num_achievements == 0 {
            return "No achievements".into();
        }
        format!(
            "{} / {} ({:.0}%)",
            self.earned(),
            self.num_achievements,
            self.percent()
        )
    }
}

/// Shared HTTP client for RetroAchievements requests with conservative timeouts.
fn http_client() -> &'static Client {
    static HTTP: OnceLock<Client> = OnceLock::new();
    HTTP.get_or_init(|| {
        Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

/// Normalize a game title for case/punctuation-insensitive matching against RA game lists.
pub fn normalize_title(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

/// Find the best matching RetroAchievements game entry by title.
pub fn find_game_by_title<'a>(entries: &'a [RaGameEntry], title: &str) -> Option<&'a RaGameEntry> {
    let target = normalize_title(title);
    if target.is_empty() {
        return None;
    }
    entries
        .iter()
        .find(|e| normalize_title(&e.title) == target)
        .or_else(|| {
            entries.iter().find(|e| {
                let n = normalize_title(&e.title);
                n.starts_with(&target) || target.starts_with(&n)
            })
        })
}

/// Client for RetroAchievements Web API queries.
#[derive(Debug, Clone)]
pub struct RetroAchievementsClient {
    username: String,
    api_key: String,
}

impl RetroAchievementsClient {
    pub fn new(username: String, api_key: String) -> Self {
        Self { username, api_key }
    }

    pub fn is_configured(&self) -> bool {
        !self.username.trim().is_empty() && !self.api_key.trim().is_empty()
    }

    /// Fetch the list of games (with achievement counts) for a RetroAchievements console ID.
    pub async fn fetch_game_list(&self, console_id: u32) -> Result<Vec<RaGameEntry>, String> {
        let url = format!("{API_BASE}/API_GetGameList.php");
        let resp = http_client()
            .get(&url)
            .query(&[
                ("y", self.api_key.trim()),
                ("i", &console_id.to_string()),
                ("f", "1"),
            ])
            .header("User-Agent", "Nano-Launcher")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("RetroAchievements returned {}", resp.status()));
        }
        resp.json::<Vec<RaGameEntry>>()
            .await
            .map_err(|e| e.to_string())
    }

    /// Fetch achievement counts and user progress for a specific RetroAchievements game ID.
    pub async fn fetch_user_progress(&self, game_id: u64) -> Result<GameProgress, String> {
        let url = format!("{API_BASE}/API_GetGameInfoAndUserProgress.php");
        let resp = http_client()
            .get(&url)
            .query(&[
                ("y", self.api_key.trim()),
                ("u", self.username.trim()),
                ("g", &game_id.to_string()),
            ])
            .header("User-Agent", "Nano-Launcher")
            .send()
            .await
            .map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("RetroAchievements returned {}", resp.status()));
        }
        resp.json::<GameProgress>()
            .await
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_supported_platforms_to_ra_console_ids() {
        assert_eq!(console_id_for_platform("PS1"), Some(12));
        assert_eq!(console_id_for_platform("GC"), Some(16));
        assert_eq!(console_id_for_platform("ps2"), Some(21));
        assert_eq!(console_id_for_platform("PSP"), Some(41));
        assert_eq!(console_id_for_platform("3DS"), Some(62));
        assert_eq!(console_id_for_platform("UNKNOWN"), None);
    }

    #[test]
    fn parses_user_progress_and_formats_summary() {
        let raw = r#"{
            "ID": 1234,
            "Title": "God of War",
            "NumAchievements": 40,
            "NumAwardedToUser": 12,
            "NumAwardedToUserHardcore": 10,
            "UserCompletion": "30.00%"
        }"#;
        let p: GameProgress = serde_json::from_str(raw).unwrap();
        assert_eq!(p.game_id, 1234);
        assert_eq!(p.earned(), 12);
        assert_eq!(p.summary_label(), "12 / 40 (30%)");
    }

    #[test]
    fn matches_game_titles_ignoring_punctuation() {
        let entries = vec![
            RaGameEntry { id: 1, title: "God of War II".into(), num_achievements: 50 },
            RaGameEntry { id: 2, title: "Crisis Core: Final Fantasy VII".into(), num_achievements: 30 },
        ];
        assert_eq!(
            find_game_by_title(&entries, "Crisis Core - Final Fantasy VII").map(|e| e.id),
            Some(2)
        );
        assert_eq!(find_game_by_title(&entries, "Nonexistent Game"), None);
    }
}
