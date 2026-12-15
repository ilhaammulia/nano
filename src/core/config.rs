//! nano.toml user settings, active theme, device identity and credentials.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NanoConfig {
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub twitch: TwitchConfig,
    #[serde(default)]
    pub cloud: CloudConfig,
    #[serde(default)]
    pub ui_sounds: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TwitchConfig {
    #[serde(default)]
    pub client_id: String,
    #[serde(default)]
    pub client_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CloudConfig {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub remote_root: String,
}