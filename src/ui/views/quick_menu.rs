//! Quick menu view: slide-over overlay opened via Guide/Select.
//! Offers theme hot-swap, SFX toggle, cloud status, and manual library scan.

use crate::core::config::NanoConfig;
use crate::ui::components::buttons::{hex, row_button};
use crate::ui::components::steam::{hint_row, status_line};
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{SharedString, div, px, FontWeight};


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
    AddGames,
    Library,
    Emulators,
    Saves,
    Settings,
    Close,
}

/// State for the quick menu.
#[derive(Debug, Clone)]
pub struct QuickMenuState {
    pub items: Vec<QuickMenuItem>,
    pub focused: usize,
    pub config: NanoConfig,
    pub cloud_status: String,
    pub status: String,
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
                label: "Add games".into(),
                subtitle: "Browse for ISO/CHD/CSO files".into(),
                action: QuickAction::AddGames,
            },
            QuickMenuItem {
                label: "Library".into(),
                subtitle: "Browse & filter all games".into(),
                action: QuickAction::Library,
            },
            QuickMenuItem {
                label: "Emulators".into(),
                subtitle: "Install and set up emulators".into(),
                action: QuickAction::Emulators,
            },
            QuickMenuItem {
                label: "Saves".into(),
                subtitle: "Back up and restore saves".into(),
                action: QuickAction::Saves,
            },
            QuickMenuItem {
                label: "Settings".into(),
                subtitle: "Theme, sound, cloud".into(),
                action: QuickAction::Settings,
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
            status: String::new(),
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

/// Render the quick menu as a SteamOS-style side panel on the right. The dimmed
/// area on the left closes it.
pub fn quick_menu_view(
    state: &QuickMenuState,
    c: &crate::ui::theme::SemanticColorTokens,
    slide: f32,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let items: Vec<_> = state
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let active_theme = item.subtitle == "Theme" && item.label == state.config.theme;
            let detail = if active_theme { "Active".to_string() } else { item.subtitle.clone() };
            row_button(("qm", i), item.label.clone(), detail, i == state.focused, c, cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.quick_menu_click(i, cx);
                }))
        })
        .collect();

    div()
        .id("quick-menu")
        .occlude()
        .size_full()
        .absolute()
        .top_0()
        .left_0()
        .flex()
        .child(
            div()
                .id("quick-menu-dim")
                .flex_1()
                .h_full()
                .bg(hex(&c.bg_overlay))
                .on_click(cx.listener(|this, _, _, cx| this.go_home(cx))),
        )
        .child(
            div()
                .w(px(460.))
                .h_full()
                .relative()
                .left(px(slide))
                .bg(hex(&c.bg_elevated))
                .border_l_1()
                .border_color(hex(&c.line()))
                .shadow_2xl()
                .flex()
                .flex_col()
                .p_6()
                .gap_3()
                .child(
                    div()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.accent_primary))
                        .child("NANO MENU"),
                )
                .child(
                    div()
                        .text_size(gpui_kit::rems(30. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.text_primary))
                        .child("Quick Access"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .pb_2()
                        .text_size(gpui_kit::rems(17. / 16.))
                        .text_color(hex(&c.text_secondary))
                        .child(crate::ui::components::icons::icon(crate::ui::components::icons::Icon::Cloud, 20., &c.text_secondary))
                        .child(SharedString::from(state.cloud_status.clone())),
                )
                .child(
                    div()
                        .id("quick-menu-list")
                        .track_scroll(&crate::ui::components::motion::follow_scroll("quick-menu", state.focused))
                        .flex_1()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(items),
                )
                .child(status_line(&state.status, c))
                .child(hint_row(&[("A", "Select"), ("B", "Close")], c)),
        )
}

impl Default for QuickMenuState {
    fn default() -> Self {
        Self::new(&NanoConfig::default())
    }
}
