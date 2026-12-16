//! Settings view: theme gallery, cloud config, emulator paths.
//! Controller-navigable list of setting rows with live theme preview.

use crate::core::config::{CloudConfig, NanoConfig, TwitchConfig};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgba, Div, FontWeight, Rgba, SharedString};

fn hex(s: &str) -> Rgba {
    let digits = s.trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).unwrap_or(0xFF00FF);
    if digits.len() == 6 {
        rgba((value << 8) | 0xFF)
    } else {
        rgba(value)
    }
}

/// A single settings row.
#[derive(Debug, Clone)]
pub struct SettingsRow {
    pub label: String,
    pub value: String,
    pub action: SettingsAction,
}

/// What happens when a row is activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    ToggleTheme,
    CloudProvider,
    EmulatorPath,
    ToggleSounds,
    SaveConfig,
    Back,
}

/// State for the settings view.
#[derive(Debug, Clone)]
pub struct SettingsState {
    pub rows: Vec<SettingsRow>,
    pub focused: usize,
    pub theme_names: Vec<String>,
    pub cloud_config: CloudConfig,
    pub twitch_config: TwitchConfig,
    pub ui_sounds: bool,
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

        let rows = vec![
            SettingsRow {
                label: "Theme".into(),
                value: config.theme.clone(),
                action: SettingsAction::ToggleTheme,
            },
            SettingsRow {
                label: "Cloud provider".into(),
                value: config.cloud.provider.clone(),
                action: SettingsAction::CloudProvider,
            },
            SettingsRow {
                label: "Emulator path".into(),
                value: "PCSX2 / PPSSPP".into(),
                action: SettingsAction::EmulatorPath,
            },
            SettingsRow {
                label: "UI sounds".into(),
                value: if config.ui_sounds { "On" } else { "Off" }.into(),
                action: SettingsAction::ToggleSounds,
            },
            SettingsRow {
                label: "Save config".into(),
                value: "".into(),
                action: SettingsAction::SaveConfig,
            },
            SettingsRow {
                label: "Back".into(),
                value: "".into(),
                action: SettingsAction::Back,
            },
        ];

        Self {
            rows,
            focused: 0,
            theme_names,
            cloud_config: config.cloud.clone(),
            twitch_config: config.twitch.clone(),
            ui_sounds: config.ui_sounds,
            status: String::new(),
        }
    }

    pub fn focused_row(&self) -> Option<&SettingsRow> {
        self.rows.get(self.focused)
    }

    pub fn move_focus(&mut self, delta: isize) {
        let n = self.rows.len();
        if n == 0 {
            return;
        }
        let new = (self.focused as isize + delta).rem_euclid(n as isize) as usize;
        self.focused = new;
    }

    pub fn activate(&mut self) -> Option<SettingsAction> {
        self.rows.get(self.focused).map(|r| r.action)
    }

    pub fn set_theme(&mut self, name: &str) {
        self.rows[0].value = name.to_string();
        self.status = format!("Theme: {}", name);
    }
}

/// Render the settings view as a fullscreen panel.
pub fn settings_view(
    state: &SettingsState,
    c: &crate::ui::theme::SemanticColorTokens,
) -> Div {
    let rows: Vec<_> = state
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let focused = i == state.focused;
            let bg = if focused {
                hex(&c.focus_ring)
            } else {
                hex(&c.bg_elevated)
            };
            div()
                .w_full()
                .h(px(56.))
                .rounded(px(8.))
                .bg(bg)
                .flex()
                .items_center()
                .px_4()
                .gap_4()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(&row.label)),
                )
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .text_color(hex(&c.text_muted))
                        .child(SharedString::from(&row.value)),
                )
        })
        .collect();

    let status = if state.status.is_empty() {
        vec![]
    } else {
        vec![div()
            .mt_4()
            .text_xs()
            .text_color(hex(&c.status_success))
            .child(SharedString::from(&state.status))]
    };

    let footer = div()
        .mt_auto()
        .text_xs()
        .text_color(hex(&c.text_muted))
        .child(SharedString::from(
            "D-pad: move · A/cross: select · B/circle: back",
        ));

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .p_8()
        .gap_6()
        .child(
            div()
                .text_xl()
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .child("Settings"),
        )
        .child(div().flex().flex_col().gap_2().children(rows))
        .children(status)
        .child(footer)
}

impl Default for SettingsState {
    fn default() -> Self {
        Self::new(&NanoConfig::default())
    }
}
