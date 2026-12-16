//! Quick menu view: slide-over overlay opened via Guide/Select.
//! Offers theme hot-swap, SFX toggle, cloud status, and manual library scan.

use crate::core::config::NanoConfig;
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

/// A quick menu item.
#[derive(Debug, Clone)]
pub struct QuickMenuItem {
    pub label: String,
    pub subtitle: String,
    pub action: QuickAction,
}

/// Action triggered by selecting a quick menu item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickAction {
    ThemeNanoDark,
    ThemeDracula,
    ThemeCatppuccin,
    ThemeNord,
    ThemeTokyoNight,
    ThemeGruvbox,
    ToggleSounds,
    CloudStatus,
    ScanLibrary,
    RomManager,
    Close,
}

/// State for the quick menu.
#[derive(Debug, Clone)]
pub struct QuickMenuState {
    pub items: Vec<QuickMenuItem>,
    pub focused: usize,
    pub config: NanoConfig,
    pub cloud_status: String,
}

impl QuickMenuState {
    pub fn new(config: &NanoConfig) -> Self {
        let items = vec![
            QuickMenuItem {
                label: "Nano Dark".into(),
                subtitle: "Theme".into(),
                action: QuickAction::ThemeNanoDark,
            },
            QuickMenuItem {
                label: "Dracula".into(),
                subtitle: "Theme".into(),
                action: QuickAction::ThemeDracula,
            },
            QuickMenuItem {
                label: "Catppuccin Mocha".into(),
                subtitle: "Theme".into(),
                action: QuickAction::ThemeCatppuccin,
            },
            QuickMenuItem {
                label: "Nord".into(),
                subtitle: "Theme".into(),
                action: QuickAction::ThemeNord,
            },
            QuickMenuItem {
                label: "Tokyo Night".into(),
                subtitle: "Theme".into(),
                action: QuickAction::ThemeTokyoNight,
            },
            QuickMenuItem {
                label: "Gruvbox Dark".into(),
                subtitle: "Theme".into(),
                action: QuickAction::ThemeGruvbox,
            },
            QuickMenuItem {
                label: if config.ui_sounds { "UI sounds: On" } else { "UI sounds: Off" }.into(),
                subtitle: "Toggle rodio chimes".into(),
                action: QuickAction::ToggleSounds,
            },
            QuickMenuItem {
                label: "Cloud sync".into(),
                subtitle: config.cloud.provider.clone(),
                action: QuickAction::CloudStatus,
            },
            QuickMenuItem {
                label: "Scan library".into(),
                subtitle: "Import ROMs from folder".into(),
                action: QuickAction::ScanLibrary,
            },
            QuickMenuItem {
                label: "ROM manager".into(),
                subtitle: "Import/export .nanopack".into(),
                action: QuickAction::RomManager,
            },
            QuickMenuItem {
                label: "Close".into(),
                subtitle: "Return to shell".into(),
                action: QuickAction::Close,
            },
        ];

        Self {
            items,
            focused: 0,
            config: config.clone(),
            cloud_status: "Offline".into(),
        }
    }

    pub fn focused_item(&self) -> Option<&QuickMenuItem> {
        self.items.get(self.focused)
    }

    pub fn move_focus(&mut self, delta: isize) {
        let n = self.items.len();
        if n == 0 {
            return;
        }
        let new = (self.focused as isize + delta).rem_euclid(n as isize) as usize;
        self.focused = new;
    }

    pub fn activate(&mut self) -> Option<QuickAction> {
        self.items.get(self.focused).map(|i| i.action)
    }

    pub fn set_cloud_status(&mut self, status: String) {
        self.cloud_status = status;
    }
}

/// Render the quick menu as a slide-over panel.
pub fn quick_menu_view(
    state: &QuickMenuState,
    c: &crate::ui::theme::SemanticColorTokens,
) -> Div {
    let radius = px(12.);

    let items: Vec<_> = state
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let focused = i == state.focused;
            let bg = if focused {
                hex(&c.focus_ring)
            } else {
                hex(&c.bg_elevated)
            };
            div()
                .w_full()
                .h(px(48.))
                .rounded(px(8.))
                .bg(bg)
                .flex()
                .items_center()
                .px_4()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(hex(&c.text_primary))
                        .child(SharedString::from(&item.label)),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(hex(&c.text_muted))
                        .child(SharedString::from(&item.subtitle)),
                )
        })
        .collect();

    div()
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .bg(hex(&c.bg_overlay))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .w(px(380.))
                .bg(hex(&c.bg_elevated))
                .rounded(radius)
                .border_2()
                .border_color(hex(&c.focus_ring))
                .flex()
                .flex_col()
                .p_6()
                .gap_3()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child("Quick Access"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(hex(&c.text_muted))
                        .child(SharedString::from(format!("Cloud: {}", state.cloud_status))),
                )
                .child(div().flex().flex_col().gap_1().children(items))
                .child(
                    div()
                        .mt_auto()
                        .text_xs()
                        .text_color(hex(&c.text_muted))
                        .child(SharedString::from(
                            "D-pad: move · A/cross: select · B/circle: back",
                        )),
                ),
        )
}

impl Default for QuickMenuState {
    fn default() -> Self {
        Self::new(&NanoConfig::default())
    }
}
