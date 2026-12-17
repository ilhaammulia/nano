//! Settings view: two-pane console-style settings.
//! Left pane: categories (Appearance, Controllers, Emulators, Cloud, Discord, Library, About).
//! Right pane: options for the focused category.
//! Right enters a category, left goes back, B returns to previous view.

use crate::core::config::NanoConfig;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::{footer, screen_header, status_line};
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
            SettingsCategory::Library => "Library",
            SettingsCategory::About => "About",
        }
    }

    pub fn all() -> Vec<SettingsCategory> {
        vec![
            SettingsCategory::Appearance,
            SettingsCategory::Controllers,
            SettingsCategory::Emulators,
            SettingsCategory::Cloud,
            SettingsCategory::Discord,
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
    CycleCloudProvider,
    OpenEmulators,
    OpenDiscord,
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
    pub cloud_provider: String,
    pub discord_enabled: bool,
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
            cloud_provider: config.cloud.provider.clone(),
            discord_enabled: !config.discord.client_id.trim().is_empty(),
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
                SettingsOption { label: "Vibration".into(), value: "Off".into() },
                SettingsOption { label: "Button mapping".into(), value: "Default".into() },
            ],
            SettingsCategory::Emulators => vec![
                SettingsOption { label: "PCSX2 path".into(), value: "Not set".into() },
                SettingsOption { label: "PPSSPP path".into(), value: "Not set".into() },
            ],
            SettingsCategory::Cloud => vec![
                SettingsOption { label: "Provider".into(), value: self.cloud_provider.clone() },
                SettingsOption { label: "Status".into(), value: "Offline".into() },
            ],
            SettingsCategory::Discord => vec![
                SettingsOption { label: "Rich presence".into(), value: if self.discord_enabled { "On" } else { "Off" }.into() },
            ],
            SettingsCategory::Library => vec![
                SettingsOption { label: "Auto-scan on start".into(), value: "Off".into() },
                SettingsOption { label: "Download covers".into(), value: "On".into() },
            ],
            SettingsCategory::About => vec![
                SettingsOption { label: "Version".into(), value: env!("CARGO_PKG_VERSION").into() },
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
            "Provider" => Some(SettingsAction::CycleCloudProvider),
            "PCSX2 path" | "PPSSPP path" => Some(SettingsAction::OpenEmulators),
            "Rich presence" => Some(SettingsAction::OpenDiscord),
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
                ("set-cat", i),
                cat.label().to_string(),
                "",
                focused,
                c,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let _ = this;
                let _ = cx;
            }))
            .into_any_element()
        })
        .collect();

    // Right pane: options for the focused category (only when in_category).
    let option_rows: Vec<_> = options
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            let focused = state.option_focused == i && state.in_category;
            row_button(
                ("set-opt", i),
                opt.label.clone(),
                opt.value.clone(),
                focused,
                c,
                cx,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let _ = this;
                let _ = cx;
            }))
            .into_any_element()
        })
        .collect();

    let left = div()
        .id("settings-categories")
        .w(px(300.))
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(hex(&c.line()))
        .bg(hex(&c.bg_surface))
        .child(
            div()
                .text_size(gpui_kit::rems(18. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .px_4()
                .py_2()
                .child("Settings"),
        )
        .child(
            div()
                .id("settings-cat-list")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1()
                .children(categories),
        );

    let right = if state.in_category {
        if let Some(cat) = current_cat {
            div()
                .id("settings-options")
                .flex_1()
                .flex()
                .flex_col()
                .bg(hex(&c.bg_base))
                .child(
                    div()
                        .text_size(gpui_kit::rems(18. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .px_4()
                        .py_2()
                        .child(cat.label()),
                )
                .child(
                    div()
                        .id("settings-opt-list")
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(option_rows),
                )
                .into_any_element()
        } else {
            div().into_any_element()
        }
    } else {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .bg(hex(&c.bg_base))
            .child(
                div()
                    .px_4()
                    .py_2()
                    .text_color(hex(&c.text_secondary))
                    .child("Select a category on the left, then press → to open it."),
            )
            .into_any_element()
    };

    div()
        .id("settings-view")
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .px_8()
                .pt_6()
                .child(screen_header("Settings", c, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .child(left)
                        .child(right),
                )
                .child(status_line(&state.status, c)),
        )
        .child(footer(&[("→", "Open"), ("←", "Back"), ("A", "Select"), ("B", "Exit")], c))
        .into_any_element()
}
