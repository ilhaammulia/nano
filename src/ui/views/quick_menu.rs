//! Quick menu view: slide-over overlay opened via Guide/Select.
//! Offers theme hot-swap, SFX toggle, cloud status, and manual library scan.

use crate::core::config::NanoConfig;
use crate::ui::components::buttons::{hex, nano_button};
use crate::ui::NanoShell;
use gpui_kit::component::label::Label;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px};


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
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let items: Vec<_> = state
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let label = format!("{}  ·  {}", item.label, item.subtitle);
            nano_button(("qm", i), label, i == state.focused, c, cx)
                .w_full()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.quick_menu_click(i, cx);
                }))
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
                .w(px(420.))
                .bg(hex(&c.bg_elevated))
                .rounded(px(12.))
                .border_2()
                .border_color(hex(&c.focus_ring))
                .flex()
                .flex_col()
                .p_6()
                .gap_3()
                .child(Label::new("Quick Access"))
                .child(Label::new(format!("Cloud: {}", state.cloud_status)))
                .child(div().flex().flex_col().gap_2().children(items)),
        )
}

impl Default for QuickMenuState {
    fn default() -> Self {
        Self::new(&NanoConfig::default())
    }
}
