//! Settings view: theme gallery, cloud config, emulator paths.
//! Controller-navigable list of setting rows with live theme preview.

use crate::core::config::{CloudConfig, NanoConfig, TwitchConfig};
use crate::ui::components::buttons::{hex, nano_button};
use crate::ui::NanoShell;
use gpui_kit::component::label::Label;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::div;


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
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let rows: Vec<_> = state
        .rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let label = format!("{}:  {}", row.label, row.value);
            nano_button(("set", i), label, i == state.focused, c, cx)
                .w_full()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings_click(i, cx);
                }))
        })
        .collect();

    div()
        .size_full()
        .bg(hex(&c.bg_base))
        .flex()
        .flex_col()
        .p_8()
        .gap_4()
        .child(Label::new("Settings"))
        .child(div().flex().flex_col().gap_2().children(rows))
        .child(Label::new(state.status.clone()))
}

impl Default for SettingsState {
    fn default() -> Self {
        Self::new(&NanoConfig::default())
    }
}
