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
    pub ui_sounds: bool,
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
}