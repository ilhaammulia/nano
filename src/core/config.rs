//! nano.toml user settings, active theme, device identity and credentials.
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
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
    pub cloud: CloudConfig,
    #[serde(default)]
    pub discord: DiscordConfig,
    #[serde(default)]
    pub ui_sounds: bool,
    /// Turn off tweens and pulsing animations (accessibility).
    #[serde(default)]
    pub reduce_motion: bool,
    /// Scale all text up by 25% (accessibility).
    #[serde(default)]
    pub large_text: bool,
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

/// Discord Rich Presence. Leave `client_id` empty to turn it off.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DiscordConfig {
    /// Application ID from https://discord.com/developers/applications
    #[serde(default)]
    pub client_id: String,
}
