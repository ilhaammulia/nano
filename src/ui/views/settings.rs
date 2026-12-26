//! Settings view: two-pane console-style settings.
//! Left pane: categories (Appearance, Controllers, Emulators, Cloud, Discord, Library, About).
//! Right pane: options for the focused category.
//! Right enters a category, left goes back, B returns to previous view.

pub use super::settings_render::settings_view;
use crate::core::config::NanoConfig;

/// Settings categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCategory {
    Appearance,
    Controllers,
    Emulators,
    Cloud,
    Discord,
    RetroAchievements,
    Library,
    About,
}

impl SettingsCategory {
    pub fn label(&self) -> &'static str {
        match self {
            SettingsCategory::Appearance => "Appearance",
            SettingsCategory::Controllers => "Controllers",
            SettingsCategory::Emulators => "Emulators",
            SettingsCategory::Cloud => "Cloud saves",
            SettingsCategory::Discord => "Discord",
            SettingsCategory::RetroAchievements => "RetroAchievements",
            SettingsCategory::Library => "Library",
            SettingsCategory::About => "About",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            SettingsCategory::Appearance => "Theme, UI sound effects, motion, and text size.",
            SettingsCategory::Controllers => "Vibration feedback and button layout options.",
            SettingsCategory::Emulators => "Paths and setup for DuckStation, PCSX2, PPSSPP, Dolphin, and Azahar.",
            SettingsCategory::Cloud => "Account sync with your self-hosted Nano server.",
            SettingsCategory::Discord => "Show what you are playing via Discord Rich Presence.",
            SettingsCategory::RetroAchievements => "Track earned achievements using your Web API key.",
            SettingsCategory::Library => "Startup scanning, cover downloads, and metadata keys.",
            SettingsCategory::About => "App version, license, and in-app updates.",
        }
    }

    pub fn all() -> Vec<SettingsCategory> {
        vec![
            SettingsCategory::Appearance,
            SettingsCategory::Controllers,
            SettingsCategory::Emulators,
            SettingsCategory::Cloud,
            SettingsCategory::Discord,
            SettingsCategory::RetroAchievements,
            SettingsCategory::Library,
            SettingsCategory::About,
        ]
    }
}

/// A single option row within a category.
#[derive(Debug, Clone)]
pub struct SettingsOption {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    Back,
    SaveConfig,
    CycleTheme,
    ToggleSounds,
    ToggleReduceMotion,
    ToggleLargeText,
    ToggleVibration,
    ToggleAutoScan,
    ToggleDownloadCovers,
    /// Toggle RetroAchievements progress lookup on or off.
    ToggleRetroAchievements,
    /// Type the RetroAchievements username.
    EditRaUsername,
    /// Type the RetroAchievements Web API key.
    EditRaApiKey,
    /// Turn Discord Rich Presence on or off.
    ToggleDiscord,
    /// Show or hide gaming RSS news headlines on the home screen.
    ToggleHomeNews,
    /// Switch gaming RSS news region between Global and Indonesian.
    CycleNewsRegion,
    /// Check GitHub Releases for a newer Nano and install it if there is one.
    CheckForUpdates,
    /// Open the Nano GitHub repository in the default browser.
    OpenGitHub,
    /// Open the donation page in the default browser.
    OpenDonate,
    /// Open the Nano server sign-in screen, optionally focusing a field (0 host, 1 user, 2 password).
    OpenCloudLogin(Option<usize>),
    SignOutCloud,
    SyncCloudNow,
    OpenEmulators,
    OpenDiscord,
}

/// One plain sentence under an option's name. Empty when the name says it all.
pub fn option_hint(label: &str) -> &'static str {
    match label {
        "Theme" => "Colours for the whole app",
        "UI sounds" => "Short sounds when you move and select",
        "Reduce motion" => "Turn off slides, fades and pulsing",
        "Large text" => "Make all text 25% bigger",
        "Home news" => "Gaming headlines under your games",
        "News region" => "Which news sites the headlines come from",
        "Vibration" => "Rumble feedback on your controller",
        "Button mapping" => "How controller buttons are laid out",
        "Rich presence" => "Show the game you are playing on Discord",
        "Custom application" => "Use your own Discord application name",
        "RetroAchievements" => "Show your progress on each game",
        "RA username" => "Your RetroAchievements account name",
        "RA API key" => "Found in your RetroAchievements settings",
        "Auto-scan on start" => "Fill in missing game info when Nano opens",
        "Download covers" => "Save cover pictures for your games",
        "Server address" => "Where your Nano server runs",
        "Check for updates" => "Get the newest version of Nano",
        _ => "",
    }
}

/// Show a secret as "Not set" or dots plus its last 4 characters.
pub fn mask_key(key: &str) -> String {
    let key = key.trim();
    if key.is_empty() {
        return "Not set".into();
    }
    let tail: String = key.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("••••{tail}")
}

/// State for the two-pane settings view.
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub categories: Vec<SettingsCategory>,
    pub category_focused: usize,
    /// Whether we are inside a category browsing options (false = browsing categories).
    pub in_category: bool,
    pub option_focused: usize,
    pub theme_names: Vec<String>,
    pub current_theme: String,
    pub ui_sounds: bool,
    pub reduce_motion: bool,
    pub large_text: bool,
    pub vibration: bool,
    pub auto_scan: bool,
    pub download_covers: bool,
    pub show_news: bool,
    pub news_region: String,
    /// Nano server address, username and whether a sign-in token is stored.
    pub cloud_server: String,
    pub cloud_username: String,
    pub cloud_signed_in: bool,
    pub discord_enabled: bool,
    /// Custom Discord Application ID (empty = Nano's own).
    pub discord_custom_id: String,
    pub ra_enabled: bool,
    pub ra_username: String,
    pub ra_api_key: String,
    pub status: String,
}

impl SettingsState {
    pub fn new(config: &NanoConfig) -> Self {
        let theme_names = crate::ui::THEMES.iter().map(|n| n.to_string()).collect();
        let current_theme = config.theme.clone();

        Self {
            categories: SettingsCategory::all(),
            category_focused: 0,
            in_category: false,
            option_focused: 0,
            theme_names,
            current_theme,
            ui_sounds: config.ui_sounds,
            reduce_motion: config.reduce_motion,
            large_text: config.large_text,
            vibration: false,
            auto_scan: config.auto_scan,
            download_covers: config.download_covers,
            show_news: config.show_news,
            news_region: config.news_region.clone(),
            cloud_server: config.cloud.server_url.clone(),
            cloud_username: config.cloud.username.clone(),
            cloud_signed_in: !config.cloud.server_url.trim().is_empty()
                && !config.cloud.token.trim().is_empty(),
            discord_enabled: config.discord.is_on(),
            discord_custom_id: config.discord.client_id.trim().to_string(),
            ra_enabled: config.retroachievements.enabled,
            ra_username: config.retroachievements.username.trim().to_string(),
            ra_api_key: config.retroachievements.api_key.trim().to_string(),
            status: String::new(),
        }
    }

    pub fn current_category(&self) -> Option<SettingsCategory> {
        self.categories.get(self.category_focused).copied()
    }

    /// Options for the currently focused category, derived from state.
    pub fn options(&self) -> Vec<SettingsOption> {
        let Some(cat) = self.current_category() else { return Vec::new(); };
        match cat {
            SettingsCategory::Appearance => vec![
                SettingsOption { label: "Theme".into(), value: self.current_theme.clone() },
                SettingsOption { label: "UI sounds".into(), value: if self.ui_sounds { "On" } else { "Off" }.into() },
                SettingsOption { label: "Reduce motion".into(), value: if self.reduce_motion { "On" } else { "Off" }.into() },
                SettingsOption { label: "Large text".into(), value: if self.large_text { "On" } else { "Off" }.into() },
                SettingsOption { label: "Home news".into(), value: if self.show_news { "On" } else { "Off" }.into() },
                SettingsOption {
                    label: "News region".into(),
                    value: if self.news_region.eq_ignore_ascii_case("indonesian") || self.news_region.eq_ignore_ascii_case("id") {
                        "Indonesian"
                    } else {
                        "Global"
                    }.into(),
                },
            ],
            SettingsCategory::Controllers => vec![
                SettingsOption { label: "Vibration".into(), value: if self.vibration { "On" } else { "Off" }.into() },
                SettingsOption { label: "Button mapping".into(), value: "Default".into() },
            ],
            SettingsCategory::Emulators => {
                let pcsx2 = crate::emulator::installer::installed_exe("pcsx2")
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "Not set".into());
                let ppsspp = crate::emulator::installer::installed_exe("ppsspp")
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "Not set".into());
                let azahar = crate::emulator::installer::installed_exe("azahar")
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "Not set".into());
                let duckstation = crate::emulator::installer::installed_exe("duckstation")
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "Not set".into());
                let dolphin = crate::emulator::installer::installed_exe("dolphin")
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "Not set".into());
                vec![
                    SettingsOption { label: "PCSX2 path".into(), value: pcsx2 },
                    SettingsOption { label: "PPSSPP path".into(), value: ppsspp },
                    SettingsOption { label: "Azahar path".into(), value: azahar },
                    SettingsOption { label: "DuckStation path".into(), value: duckstation },
                    SettingsOption { label: "Dolphin path".into(), value: dolphin },
                ]
            }
            SettingsCategory::Cloud => {
                let signed_in = self.cloud_signed_in;
                let server = if self.cloud_server.trim().is_empty() {
                    "Not set".to_string()
                } else {
                    self.cloud_server.clone()
                };
                let username = if signed_in {
                    if self.cloud_username.trim().is_empty() {
                        "Signed in".to_string()
                    } else {
                        self.cloud_username.clone()
                    }
                } else {
                    "Not signed in".to_string()
                };
                let mut opts = vec![
                    SettingsOption { label: "Server address".into(), value: server },
                    SettingsOption { label: "Username".into(), value: username },
                    SettingsOption { label: "Password".into(), value: "Asked at sign-in".into() },
                    SettingsOption {
                        label: if signed_in { "Change account".into() } else { "Sign in".into() },
                        value: "Nano server".into(),
                    },
                ];
                if signed_in {
                    opts.push(SettingsOption { label: "Sync now".into(), value: "Upload and download saves".into() });
                    opts.push(SettingsOption { label: "Sign out".into(), value: "Saves stay on this device".into() });
                }
                opts
            }
            SettingsCategory::Discord => vec![
                SettingsOption { label: "Rich presence".into(), value: if self.discord_enabled { "On" } else { "Off" }.into() },
                SettingsOption {
                    label: "Custom application".into(),
                    value: if self.discord_custom_id.is_empty() { "Nano (built-in)".into() } else { self.discord_custom_id.clone() },
                },
            ],
            SettingsCategory::RetroAchievements => vec![
                SettingsOption {
                    label: "RetroAchievements".into(),
                    value: if self.ra_enabled { "On" } else { "Off" }.into(),
                },
                SettingsOption {
                    label: "RA username".into(),
                    value: if self.ra_username.is_empty() { "Not set".into() } else { self.ra_username.clone() },
                },
                SettingsOption {
                    label: "RA API key".into(),
                    value: mask_key(&self.ra_api_key),
                },
            ],
            SettingsCategory::Library => vec![
                SettingsOption { label: "Auto-scan on start".into(), value: if self.auto_scan { "On" } else { "Off" }.into() },
                SettingsOption { label: "Download covers".into(), value: if self.download_covers { "On" } else { "Off" }.into() },
            ],
            SettingsCategory::About => vec![
                SettingsOption { label: "Version".into(), value: format!("v{}", env!("CARGO_PKG_VERSION")) },
                SettingsOption { label: "Check for updates".into(), value: crate::updater::state().short_value() },
                SettingsOption { label: "GitHub".into(), value: "github.com/ilhaammulia/nano".into() },
                SettingsOption { label: "Donate".into(), value: "tako.id/itoscience".into() },
                SettingsOption { label: "License".into(), value: "MIT".into() },
            ],
        }
    }

    pub fn move_category_focus(&mut self, delta: isize) {
        let n = self.categories.len();
        if n == 0 { return; }
        self.category_focused = (self.category_focused as isize + delta).rem_euclid(n as isize) as usize;
        self.option_focused = 0;
    }

    pub fn move_option_focus(&mut self, delta: isize) {
        let n = self.options().len();
        if n == 0 { return; }
        self.option_focused = (self.option_focused as isize + delta).rem_euclid(n as isize) as usize;
    }

    pub fn activate_option(&self) -> Option<SettingsAction> {
        let opts = self.options();
        let opt = opts.get(self.option_focused)?;
        match opt.label.as_str() {
            "Theme" => Some(SettingsAction::CycleTheme),
            "UI sounds" => Some(SettingsAction::ToggleSounds),
            "Reduce motion" => Some(SettingsAction::ToggleReduceMotion),
            "Large text" => Some(SettingsAction::ToggleLargeText),
            "Home news" => Some(SettingsAction::ToggleHomeNews),
            "News region" => Some(SettingsAction::CycleNewsRegion),
            "Vibration" => Some(SettingsAction::ToggleVibration),
            "Auto-scan on start" => Some(SettingsAction::ToggleAutoScan),
            "Download covers" => Some(SettingsAction::ToggleDownloadCovers),
            "Server address" => Some(SettingsAction::OpenCloudLogin(Some(0))),
            "Username" => Some(SettingsAction::OpenCloudLogin(Some(1))),
            "Password" => Some(SettingsAction::OpenCloudLogin(Some(2))),
            "Sign in" | "Change account" => Some(SettingsAction::OpenCloudLogin(None)),
            "Sync now" => Some(SettingsAction::SyncCloudNow),
            "Sign out" => Some(SettingsAction::SignOutCloud),
            "PCSX2 path"
            | "PPSSPP path"
            | "Azahar path"
            | "DuckStation path"
            | "Dolphin path" => Some(SettingsAction::OpenEmulators),
            "Rich presence" => Some(SettingsAction::ToggleDiscord),
            "Custom application" => Some(SettingsAction::OpenDiscord),
            "RetroAchievements" => Some(SettingsAction::ToggleRetroAchievements),
            "RA username" => Some(SettingsAction::EditRaUsername),
            "RA API key" => Some(SettingsAction::EditRaApiKey),
            "Check for updates" => Some(SettingsAction::CheckForUpdates),
            "GitHub" => Some(SettingsAction::OpenGitHub),
            "Donate" => Some(SettingsAction::OpenDonate),
            _ => None,
        }
    }

    pub fn cycle_theme(&mut self) -> String {
        let next = self.theme_names
            .iter()
            .position(|n| *n == self.current_theme)
            .map(|i| (i + 1) % self.theme_names.len())
            .unwrap_or(0);
        self.current_theme = self.theme_names[next].clone();
        self.current_theme.clone()
    }

    pub fn toggle_large_text(&mut self) -> bool {
        self.large_text = !self.large_text;
        self.large_text
    }

    pub fn toggle_reduce_motion(&mut self) -> bool {
        self.reduce_motion = !self.reduce_motion;
        self.reduce_motion
    }

    pub fn toggle_sounds(&mut self) -> bool {
        self.ui_sounds = !self.ui_sounds;
        self.ui_sounds
    }

    pub fn set_theme(&mut self, name: &str) {
        self.current_theme = name.to_string();
        self.status = format!("Theme: {}", name);
    }
}

impl Default for SettingsState {
    fn default() -> Self {
        Self::new(&NanoConfig::default())
    }
}


#[cfg(test)]
mod key_tests {
    use super::mask_key;

    #[test]
    fn key_is_hidden_except_last_four() {
        assert_eq!(mask_key(""), "Not set");
        assert_eq!(mask_key(" abcdef1234 "), "••••1234");
    }
}
