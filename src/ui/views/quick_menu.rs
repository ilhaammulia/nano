//! Quick menu view: slide-over console panel opened via Guide/Select.
//! Grouped into sections: themes (with colour swatches), system toggles, library tools
//! and shortcuts to the full screens.

use crate::core::config::NanoConfig;
use crate::ui::components::buttons::{alpha, hex};
use crate::ui::components::steam::{hint_row, status_line};
use crate::ui::theme::SemanticColorTokens;
use crate::ui::NanoShell;
use gpui_kit::prelude::*;
use gpui_kit::Context;
use gpui_kit::{div, px, FontWeight, SharedString, Stateful, Div};


/// A quick menu item.
#[derive(Debug, Clone)]
pub struct QuickMenuItem {
    pub label: String,
    pub subtitle: String,
    /// Group heading this item is listed under.
    pub section: &'static str,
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

/// One-line cloud summary for the Quick Menu row: account and server, or "Not signed in".
fn cloud_detail(config: &NanoConfig) -> String {
    let server = config.cloud.server_url.trim();
    let user = config.cloud.username.trim();
    if server.is_empty() || config.cloud.token.trim().is_empty() {
        "Not signed in".into()
    } else if user.is_empty() {
        server.to_string()
    } else {
        format!("{user} · {server}")
    }
}

fn item(
    label: &str,
    subtitle: &str,
    section: &'static str,
    action: QuickAction,
) -> QuickMenuItem {
    QuickMenuItem {
        label: label.into(),
        subtitle: subtitle.into(),
        section,
        action,
    }
}

impl QuickMenuState {
    pub fn new(config: &NanoConfig) -> Self {
        let items = vec![
            item("Nano Dark", "Theme", "Appearance", QuickAction::ThemeNanoDark),
            item("Dracula", "Theme", "Appearance", QuickAction::ThemeDracula),
            item("Catppuccin Mocha", "Theme", "Appearance", QuickAction::ThemeCatppuccin),
            item("Nord", "Theme", "Appearance", QuickAction::ThemeNord),
            item("Tokyo Night", "Theme", "Appearance", QuickAction::ThemeTokyoNight),
            item("Gruvbox Dark", "Theme", "Appearance", QuickAction::ThemeGruvbox),
            item(
                if config.ui_sounds { "UI sounds: On" } else { "UI sounds: Off" },
                "Chimes for navigation and actions",
                "System",
                QuickAction::ToggleSounds,
            ),
            item("Cloud sync", &cloud_detail(config), "System", QuickAction::CloudStatus),
            item("Scan library", "Import ROMs from folder", "Library", QuickAction::ScanLibrary),
            item("ROM manager", "Import / export .nanopack", "Library", QuickAction::RomManager),
            item("Add games", "Browse for ISO, CHD or CSO files", "Library", QuickAction::AddGames),
            item("Library", "Browse and filter all games", "Go to", QuickAction::Library),
            item("Emulators", "Install and set up emulators", "Go to", QuickAction::Emulators),
            item("Saves", "Back up and restore saves", "Go to", QuickAction::Saves),
            item("Settings", "Theme, sound, cloud", "Go to", QuickAction::Settings),
            item("Close", "Return to Home", "Go to", QuickAction::Close),
        ];

        Self {
            items,
            focused: 0,
            config: config.clone(),
            cloud_status: "Not signed in".into(),
            status: String::new(),
        }
    }

    #[allow(dead_code)]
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

/// Small 44×30 preview of a theme: its surface colour with the two accent stripes.
fn swatch(primary: &str, secondary: &str, surface: &str, c: &SemanticColorTokens) -> Div {
    div()
        .w(px(44.))
        .h(px(30.))
        .flex_none()
        .flex()
        .flex_col()
        .rounded(px(3.))
        .overflow_hidden()
        .bg(hex(surface))
        .border_1()
        .border_color(hex(&c.line()))
        .child(div().h(px(13.)).w_full().bg(hex(primary)))
        .child(div().h(px(6.)).w_full().bg(hex(secondary)))
}

/// One tall console-style menu row: optional swatch on the left, label, then a value or
/// an ACTIVE badge. The focused row gets the accent tint, focus ring and a lifted shadow.
fn menu_row(
    id: impl Into<gpui_kit::ElementId>,
    label: SharedString,
    detail: SharedString,
    focused: bool,
    pop: f32,
    swatch_colors: Option<(&str, &str, &str)>,
    badge: bool,
    c: &SemanticColorTokens,
) -> Stateful<Div> {
    let hover_bg = crate::ui::mix(&c.bg_elevated, &c.text_primary, 0.06);
    let focused_bg = crate::ui::mix(&c.bg_elevated, &c.accent_primary, 0.20 + 0.22 * (1.0 - pop));
    div()
        .id(id)
        .relative()
        .left(px(if focused { (1.0 - pop) * 12.0 } else { 0.0 }))
        .w_full()
        .h(px(54.))
        .flex_none()
        .flex()
        .items_center()
        .gap_4()
        .px_4()
        .rounded(px(10.))
        .bg(if focused { hex(&focused_bg) } else { hex(&c.bg_surface) })
        .border_3()
        .border_color(if focused { hex(&c.focus_ring) } else { hex(&alpha(&c.bg_base, "00")) })
        .when(focused, |d| d.shadow_md())
        .text_color(hex(&c.text_primary))
        .cursor_pointer()
        .when(!focused, move |d| d.hover(move |s| s.bg(hex(&hover_bg))))
        .when_some(swatch_colors, |d, (p, s, bg)| d.child(swatch(p, s, bg, c)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(gpui_kit::rems(24. / 16.))
                .font_weight(FontWeight::MEDIUM)
                .child(label),
        )
        .when(badge, |d| {
            d.child(
                div()
                    .flex_none()
                    .px_3()
                    .py_1()
                    .rounded(px(3.))
                    .bg(hex(&c.accent_primary))
                    .text_color(hex(&c.on_fill(&c.accent_primary)))
                    .text_size(gpui_kit::rems(14. / 16.))
                    .font_weight(FontWeight::BOLD)
                    .child(detail.clone()),
            )
        })
        .when(!badge, |d| {
            d.child(
                div()
                    .flex_none()
                    .max_w(px(210.))
                    .overflow_hidden()
                    .text_ellipsis()
                    .text_size(gpui_kit::rems(18. / 16.))
                    .text_color(hex(&c.text_secondary))
                    .child(detail),
            )
        })
}

/// Section heading: a short accent tick, then the group name in small capitals.
fn section_heading(title: &str, first: bool, c: &SemanticColorTokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .pl_1()
        .when(!first, |d| d.pt_5())
        .pb_2()
        .child(div().w(px(4.)).h(px(16.)).rounded(px(2.)).bg(hex(&c.accent_primary)))
        .child(
            div()
                .text_size(gpui_kit::rems(14. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_secondary))
                .child(SharedString::from(title.to_uppercase())),
        )
}

/// Render the quick menu as a console side panel on the right. The dimmed area on the
/// left closes it. `scale` matches the window's UI scale so handhelds get a narrower panel.
pub fn quick_menu_view(
    state: &QuickMenuState,
    c: &SemanticColorTokens,
    slide: f32,
    scale: f32,
    cx: &mut Context<NanoShell>,
) -> impl IntoElement {
    let panel_w = (560. * scale).clamp(460., 620.);

    // Build rows, inserting a heading whenever the section changes, and track the
    // real child index of the focused row so D-pad scrolling reaches the very bottom.
    let mut children = Vec::new();
    let mut focused_child_idx = 0usize;
    let mut last_section = "";
    let mut first_row_in_section = true;
    for (i, item) in state.items.iter().enumerate() {
        if item.section != last_section {
            children.push(section_heading(item.section, last_section.is_empty(), c).into_any_element());
            last_section = item.section;
            first_row_in_section = true;
        }
        if !first_row_in_section {
            children.push(div().flex_none().h(px(10.)).into_any_element());
        }
        first_row_in_section = false;

        let focused = i == state.focused;
        if focused {
            focused_child_idx = children.len();
        }
        let pop = if focused {
            crate::ui::components::motion::focus_pop("quick-menu", i, 150)
        } else {
            1.0
        };
        let is_theme = item.subtitle == "Theme";
        let active_theme = is_theme && item.label == state.config.theme;

        if is_theme {
            let colors = crate::ui::theme::builtin_swatch(&item.label);
            children.push(
                menu_row(
                    ("qm", i),
                    item.label.clone().into(),
                    if active_theme { "ACTIVE".into() } else { "Theme".into() },
                    focused,
                    pop,
                    colors,
                    active_theme,
                    c,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.quick_menu_click(i, cx)))
                .into_any_element(),
            );
        } else {
            let on = item.label.ends_with("On");
            let badge = item.action == QuickAction::ToggleSounds;
            let detail = if item.action == QuickAction::ToggleSounds {
                if on { "ON".into() } else { "OFF".into() }
            } else {
                item.subtitle.clone().into()
            };
            children.push(
                menu_row(("qm", i), item.label.clone().into(), detail, focused, pop, None, badge, c)
                    .on_click(cx.listener(move |this, _, _, cx| this.quick_menu_click(i, cx)))
                    .into_any_element(),
            );
        }
    }

    let list = div()
        .id("quick-menu-list")
        .track_scroll(&crate::ui::components::motion::follow_scroll("quick-menu", focused_child_idx))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px_6()
        .pt_5()
        .pb_4()
        .flex()
        .flex_col()
        .children(children);

    // Header: kicker, big title, cloud line.
    let header = div()
        .flex_none()
        .px_8()
        .pt_7()
        .pb_5()
        .bg(hex(&crate::ui::mix(&c.bg_elevated, &c.bg_surface, 0.55)))
        .border_b_1()
        .border_color(hex(&c.line()))
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().w(px(4.)).h(px(18.)).rounded(px(2.)).bg(hex(&c.accent_primary)))
                .child(
                    div()
                        .text_size(gpui_kit::rems(14. / 16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(&c.accent_primary))
                        .child("NANO MENU"),
                ),
        )
        .child(
            div()
                .text_size(gpui_kit::rems(36. / 16.))
                .font_weight(FontWeight::BOLD)
                .text_color(hex(&c.text_primary))
                .child("Quick Access"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .pt_1()
                .text_size(gpui_kit::rems(18. / 16.))
                .text_color(hex(&c.text_secondary))
                .child(crate::ui::components::icons::icon(
                    crate::ui::components::icons::Icon::Cloud,
                    20.,
                    &c.text_secondary,
                ))
                .child(SharedString::from(format!("Cloud sync · {}", state.cloud_status))),
        );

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
                .w(px(panel_w))
                .h_full()
                .relative()
                .left(px(slide))
                .bg(hex(&c.bg_elevated))
                .border_l_1()
                .border_color(hex(&c.line()))
                .shadow_2xl()
                .flex()
                .flex_col()
                .child(header)
                .child(list)
                .child(
                    div()
                        .flex_none()
                        .px_8()
                        .py_4()
                        .border_t_1()
                        .border_color(hex(&c.line()))
                        .bg(hex(&c.bg_base))
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(status_line(&state.status, c))
                        .child({
                            let pad_type = crate::ui::components::glyphs::current_type(
                                cx.global::<crate::input::gamepad::Gamepad>().state(),
                            );
                            let accept = crate::ui::components::glyphs::hint_key_glyph("A", pad_type);
                            let back = crate::ui::components::glyphs::hint_key_glyph("B", pad_type);
                            hint_row(&[(accept.as_str(), "Select"), (back.as_str(), "Close")], c)
                        }),
                ),
        )
}

impl Default for QuickMenuState {
    fn default() -> Self {
        Self::new(&NanoConfig::default())
    }
}
