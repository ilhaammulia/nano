//! nano.toml user settings, active theme, device identity and credentials.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NanoConfig {
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub rawg: RawgConfig,
    #[serde(default)]
    pub thegamesdb: GamesDbConfig,
    #[serde(default)]
    pub cloud: CloudConfig,
    #[serde(default)]
    pub discord: DiscordConfig,
    #[serde(default)]
    pub retroachievements: RetroAchievementsConfig,
    #[serde(default)]
    pub ui_sounds: bool,
    /// Turn off tweens and pulsing animations (accessibility).
    #[serde(default)]
    pub reduce_motion: bool,
    /// Scale all text up by 25% (accessibility).
    #[serde(default)]
    pub large_text: bool,
    /// Look new games up on RAWG (covers and info) right after they are added, and fill in
    /// anything still missing when Nano starts.
    #[serde(default = "yes")]
    pub auto_scan: bool,
    /// Download cover pictures from RAWG. Off keeps only the text info.
    #[serde(default = "yes")]
    pub download_covers: bool,
    /// Show lightweight gaming RSS news headlines on the home screen.
    #[serde(default = "yes")]
    pub show_news: bool,
    /// Gaming news region: "global" or "indonesian".
    #[serde(default = "default_news_region")]
    pub news_region: String,
}

fn yes() -> bool {
    true
}

fn default_news_region() -> String {
    "global".into()
}

impl Default for NanoConfig {
    fn default() -> Self {
        Self {
            theme: String::new(),
            device_name: String::new(),
            device_id: String::new(),
            rawg: RawgConfig::default(),
            thegamesdb: GamesDbConfig::default(),
            cloud: CloudConfig::default(),
            discord: DiscordConfig::default(),
            retroachievements: RetroAchievementsConfig::default(),
            ui_sounds: false,
            reduce_motion: false,
            large_text: false,
            auto_scan: true,
            download_covers: true,
            show_news: true,
            news_region: default_news_region(),
        }
    }
}

impl NanoConfig {
    /// Load nano.toml from `path`, returning defaults if the file is missing.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let contents = fs::read_to_string(path)?;
        toml::from_str(&contents).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    /// Save the config to nano.toml.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let contents = toml::to_string_pretty(self).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        fs::write(path, contents)?;
        Ok(())
    }
}

/// RAWG.io API key (free at https://rawg.io/apidocs).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RawgConfig {
    #[serde(default)]
    pub api_key: String,
}

/// TheGamesDB API key (https://api.thegamesdb.net). Asked first, RAWG is the fallback.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GamesDbConfig {
    #[serde(default)]
    pub api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CloudConfig {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub remote_root: String,
    /// Address of your Nano server, e.g. http://homelab:8787
    #[serde(default)]
    pub server_url: String,
    /// Who you are signed in as (set by the in-app sign-in).
    #[serde(default)]
    pub username: String,
    /// Sign-in token from the server. The password itself is never stored.
    #[serde(default)]
    pub token: String,
}

/// Discord Rich Presence.
///
/// Nano ships with its own Discord application, so turning it on needs no setup. A custom
/// `client_id` (from https://discord.com/developers/applications) is optional and shows
/// your own application's name after "Playing".
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiscordConfig {
    /// On or off. Missing in older files: a saved custom ID meant "on".
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Optional custom Application ID. Empty uses Nano's own application.
    #[serde(default)]
    pub client_id: String,
}

impl DiscordConfig {
    /// Is Rich Presence switched on?
    pub fn is_on(&self) -> bool {
        self.enabled.unwrap_or(!self.client_id.trim().is_empty())
    }

    /// The Application ID to connect with: the custom one, else Nano's built-in one.
    /// Empty when presence is off or no ID is available.
    pub fn effective_id(&self) -> String {
        if !self.is_on() {
            return String::new();
        }
        let custom = self.client_id.trim();
        if custom.is_empty() {
            crate::discord::DEFAULT_APP_ID.to_string()
        } else {
            custom.to_string()
        }
    }
}

/// RetroAchievements Web API credentials (https://retroachievements.org/controlpanel.php).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RetroAchievementsConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub api_key: String,
}

impl RetroAchievementsConfig {
    /// True when enabled and both username and Web API key are present.
    pub fn is_configured(&self) -> bool {
        self.enabled && !self.username.trim().is_empty() && !self.api_key.trim().is_empty()
    }
}

#[cfg(test)]
mod discord_tests {
    use super::*;

    #[test]
    fn discord_follows_custom_id_unless_switched() {
        let mut d = DiscordConfig::default();
        assert!(!d.is_on());
        d.client_id = "123456789012345678".into();
        assert!(d.is_on());
        assert_eq!(d.effective_id(), "123456789012345678");
        d.enabled = Some(false);
        assert!(!d.is_on());
        assert_eq!(d.effective_id(), "");
    }

    #[test]
    fn new_config_scans_and_downloads_covers() {
        let c = NanoConfig::default();
        assert!(c.auto_scan && c.download_covers);
        assert!(c.show_news);
        assert_eq!(c.news_region, "global");
    }
}
