//! Settings view: two-pane console-style settings.
//! Left pane: categories (Appearance, Controllers, Emulators, Cloud, Discord, Library, About).
//! Right pane: options for the focused category.
//! Right enters a category, left goes back, B returns to previous view.

use crate::core::config::NanoConfig;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::page;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px, FontWeight};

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
            SettingsCategory::Cloud => "Cloud Saves",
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
    /// Type the RAWG API key (opens the on-screen keyboard).
    EditRawgKey,
    /// Type the TheGamesDB API key.
    EditGamesDbKey,
    /// Toggle RetroAchievements progress lookup on or off.
    ToggleRetroAchievements,
    /// Type the RetroAchievements username.
    EditRaUsername,
    /// Type the RetroAchievements Web API key.
    EditRaApiKey,
    /// Turn Discord Rich Presence on or off.
    ToggleDiscord,
    /// Check GitHub Releases for a newer Nano and install it if there is one.
    CheckForUpdates,
    /// Open the Nano server sign-in screen, optionally focusing a field (0 host, 1 user, 2 password).
    OpenCloudLogin(Option<usize>),
    SignOutCloud,
    SyncCloudNow,
    OpenEmulators,
    OpenDiscord,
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
    /// Nano server address, username and whether a sign-in token is stored.
    pub cloud_server: String,
    pub cloud_username: String,
    pub cloud_signed_in: bool,
    pub discord_enabled: bool,
    /// Custom Discord Application ID (empty = Nano's own).
    pub discord_custom_id: String,
    /// The saved RAWG key (shown masked).
    pub rawg_key: String,
    pub tgdb_key: String,
    pub ra_enabled: bool,
    pub ra_username: String,
    pub ra_api_key: String,
    pub status: String,
}

impl SettingsState {
    pub fn new(config: &NanoConfig) -> Self {
        let theme_names = vec![
            "Nano Dark".into(),
            "Dracula".into(),
            "Catppuccin Mocha".into(),
            "Nord".into(),
            "Tokyo Night".into(),
            "Gruvbox Dark".into(),
        ];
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
            cloud_server: config.cloud.server_url.clone(),
            cloud_username: config.cloud.username.clone(),
            cloud_signed_in: !config.cloud.server_url.trim().is_empty()
                && !config.cloud.token.trim().is_empty(),
            discord_enabled: config.discord.is_on(),
            discord_custom_id: config.discord.client_id.trim().to_string(),
            rawg_key: config.rawg.api_key.trim().to_string(),
            tgdb_key: config.thegamesdb.api_key.trim().to_string(),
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
                    .unwrap_or_else(|| "PATH or not installed".into());
                let dolphin = crate::emulator::installer::installed_exe("dolphin")
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "PATH or not installed".into());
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
                SettingsOption { label: "TheGamesDB API key".into(), value: mask_key(&self.tgdb_key) },
                SettingsOption { label: "RAWG API key".into(), value: mask_key(&self.rawg_key) },
                SettingsOption { label: "Auto-scan on start".into(), value: if self.auto_scan { "On" } else { "Off" }.into() },
                SettingsOption { label: "Download covers".into(), value: if self.download_covers { "On" } else { "Off" }.into() },
            ],
            SettingsCategory::About => vec![
                SettingsOption { label: "Version".into(), value: format!("v{}", env!("CARGO_PKG_VERSION")) },
                SettingsOption { label: "Check for updates".into(), value: crate::updater::state().short_value() },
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
            "Vibration" => Some(SettingsAction::ToggleVibration),
            "Auto-scan on start" => Some(SettingsAction::ToggleAutoScan),
            "Download covers" => Some(SettingsAction::ToggleDownloadCovers),
            "Server address" => Some(SettingsAction::OpenCloudLogin(Some(0))),
            "Username" => Some(SettingsAction::OpenCloudLogin(Some(1))),
            "Password" => Some(SettingsAction::OpenCloudLogin(Some(2))),
            "Sign in" | "Change account" => Some(SettingsAction::OpenCloudLogin(None)),
            "Sync now" => Some(SettingsAction::SyncCloudNow),
            "Sign out" => Some(SettingsAction::SignOutCloud),
            "PCSX2 path" | "PPSSPP path" | "Azahar path" => Some(SettingsAction::OpenEmulators),
            "Rich presence" => Some(SettingsAction::ToggleDiscord),
            "Custom application" => Some(SettingsAction::OpenDiscord),
            "RAWG API key" => Some(SettingsAction::EditRawgKey),
            "TheGamesDB API key" => Some(SettingsAction::EditGamesDbKey),
            "RetroAchievements" => Some(SettingsAction::ToggleRetroAchievements),
            "RA username" => Some(SettingsAction::EditRaUsername),
            "RA API key" => Some(SettingsAction::EditRaApiKey),
            "Check for updates" => Some(SettingsAction::CheckForUpdates),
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

/// Card under About > License showing what the updater is doing right now.
fn update_card(c: &crate::ui::theme::SemanticColorTokens) -> gpui_kit::AnyElement {
    use crate::ui::components::buttons::alpha;
    use crate::ui::components::icons::{self, Icon};
    use crate::updater::UpdateState;

    let st = crate::updater::state();
    let tone = match &st {
        UpdateState::UpToDate { .. } => c.status_success.clone(),
        UpdateState::Failed(_) => c.status_danger.clone(),
        UpdateState::Idle => c.accent_secondary.clone(),
        _ => c.accent_primary.clone(),
    };
    let glyph = match &st {
        UpdateState::UpToDate { .. } => Icon::Check,
        _ => Icon::Download,
    };
    let headline = crate::ui::components::busy::dots(&st.headline());
    let detail = st.detail();
    let progress = st.progress();

    div()
        .id("about-update-card")
        .w_full()
        .p_4()
        .rounded(px(12.))
        .bg(hex(&alpha(&c.bg_surface, "e6")))
        .border_1()
        .border_color(hex(&alpha(&c.line(), "99")))
        .flex()
        .items_center()
        .gap_4()
        .child(
            div()
                .size(px(46.))
                .flex_none()
                .rounded(px(23.))
                .flex()
                .items_center()
                .justify_center()
                .bg(hex(&alpha(&tone, "26")))
                .child(icons::icon(glyph, 24., &tone)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_size(gpui_kit::rems(18. / 16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(&c.text_primary))
                        .child(headline),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(13. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child(detail),
                )
                .when_some(progress, |d, fraction| {
                    d.child(
                        div()
                            .mt_2()
                            .w_full()
                            .h(px(6.))
                            .rounded(px(3.))
                            .bg(hex(&c.bg_base))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::relative(fraction))
                                    .rounded(px(3.))
                                    .bg(hex(&tone)),
                            ),
                    )
                }),
        )
        .into_any_element()
}

/// Render the two-pane settings view.
pub fn settings_view(
    state: &SettingsState,
    c: &crate::ui::theme::SemanticColorTokens,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let options = state.options();
    let current_cat = state.current_category();

    // Left pane: category list.
    let categories: Vec<_> = state
        .categories
        .iter()
        .enumerate()
        .map(|(i, cat)| {
            let focused = state.category_focused == i && !state.in_category;
            row_button(
                "settings-cats",
                i,
                ("set-cat", i),
                cat.label().to_string(),
                "",
                focused,
                c,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings_category_click(i, cx);
            }))
            .into_any_element()
        })
        .collect();

    // Right pane: options for the focused category (always previewed, highlighted when in_category).
    let mut option_rows: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let focused = state.option_focused == i && state.in_category;
            let is_pill = matches!(opt.value.as_str(), "On" | "Off") || opt.label == "Theme";
            let is_on = opt.value == "On";
            let row: gpui_kit::AnyElement = if is_pill {
                let value_text = if opt.label == "Theme" {
                    format!("‹  {}  ›", opt.value)
                } else {
                    opt.value.clone()
                };
                div()
                    .id(("set-opt", i))
                    .w_full()
                    .h(px(64.))
                    .px_4()
                    .rounded(px(10.))
                    .cursor_pointer()
                    .bg(hex(&if focused { c.bg_elevated.clone() } else { c.bg_surface.clone() }))
                    .border_3()
                    .border_color(hex(&if focused { c.focus_ring.clone() } else { c.line() }))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings_option_click(i, cx);
                    }))
                    .child(
                        div()
                            .text_size(gpui_kit::rems(24. / 16.))
                            .text_color(hex(&c.text_primary))
                            .font_weight(FontWeight::MEDIUM)
                            .child(opt.label.clone()),
                    )
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .rounded(px(999.))
                            .bg(hex(&if is_on || opt.label == "Theme" {
                                c.accent_primary.clone()
                            } else {
                                c.bg_base.clone()
                            }))
                            .border_1()
                            .border_color(hex(&if is_on || opt.label == "Theme" {
                                c.accent_primary.clone()
                            } else {
                                c.line()
                            }))
                            .text_size(gpui_kit::rems(16. / 16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(hex(&if is_on || opt.label == "Theme" {
                                c.bg_base.clone()
                            } else {
                                c.text_secondary.clone()
                            }))
                            .child(value_text),
                    )
                    .into_any_element()
            } else {
                row_button(
                    "settings-opts",
                    i,
                    ("set-opt", i),
                    opt.label.clone(),
                    opt.value.clone(),
                    focused,
                    c,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_option_click(i, cx);
                }))
                .into_any_element()
            };
            // Emulator rows carry the emulator's icon.
            let emu = match opt.label.as_str() {
                "PCSX2 path" => Some("pcsx2"),
                "PPSSPP path" => Some("ppsspp"),
                "Azahar path" => Some("azahar"),
                "DuckStation path" => Some("duckstation"),
                "Dolphin path" => Some("dolphin"),
                _ => None,
            };
            match emu {
                Some(id) => div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .size(px(48.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(10.))
                            .bg(hex(&c.bg_surface))
                            .child(crate::ui::components::icons::emulator_logo(id, 28.)),
                    )
                    .child(div().flex_1().min_w_0().child(row))
                    .into_any_element(),
                None => row,
            }
        })
        .collect();

    // Settings > About: live update status under the rows, so checking, downloading
    // and installing are visible at a glance (and on the controller without reading).
    if current_cat == Some(SettingsCategory::About) {
        option_rows.push(
            div()
                .w_full()
                .px(px(8.))
                .pt_2()
                .pb_1()
                .child(update_card(c))
                .into_any_element(),
        );
    }

    let left = div()
        .id("settings-categories")
        .w(px(300.))
        .flex_none()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(hex(&c.line()))
        .bg(hex(&c.bg_surface))
        .pt_2()
        .child(
            div()
                .id("settings-cat-list")
                .track_scroll(&crate::ui::components::motion::follow_scroll("settings-cats", state.category_focused))
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .children(categories),
        );

    let right = if let Some(cat) = current_cat {
        div()
            .id("settings-options")
            .flex_1()
            .flex()
            .flex_col()
            .bg(hex(&c.bg_base))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_size(gpui_kit::rems(20. / 16.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(hex(&c.text_primary))
                                    .child(cat.label()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(hex(&c.text_muted))
                                    .child(cat.description()),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(hex(&c.text_muted))
                            .child(if state.in_category {
                                "Press ← for categories"
                            } else {
                                "Press → to edit"
                            }),
                    ),
            )
            .child(
                div()
                    .id("settings-opt-list")
                    .track_scroll(&crate::ui::components::motion::follow_scroll("settings-opts", state.option_focused))
                    .flex_1()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px_2()
                    .children(option_rows),
            )
            .into_any_element()
    } else {
        div().into_any_element()
    };

    page(
        "Settings",
        &state.status,
        div().flex_1().min_h_0().flex().gap_6().child(left).child(right),
        c,
        cx,
    )
    .into_any_element()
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
