use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct SemanticColorTokens {
    pub bg_base: String,
    pub bg_elevated: String,
    pub bg_surface: String,
    pub bg_overlay: String,
    pub text_primary: String,
    pub text_secondary: String,
    pub text_muted: String,
    pub accent_primary: String,
    pub accent_secondary: String,
    pub focus_ring: String,
    pub status_success: String,
    pub status_warning: String,
    pub status_danger: String,
    /// 1px borders and dividers (flat design: depth comes from borders, not shadows).
    #[serde(default)]
    pub border: String,
    /// Fill of quiet buttons and tabs, and its hover. Named palettes set their own steps here.
    #[serde(default)]
    pub soft_fill: String,
    #[serde(default)]
    pub soft_fill_hover: String,
    /// Console badge colours. Named palettes use their own hues.
    #[serde(default = "default_tag_blue")]
    pub tag_blue: String,
    #[serde(default = "default_tag_orange")]
    pub tag_orange: String,
    #[serde(default = "default_tag_teal")]
    pub tag_teal: String,
    #[serde(default = "default_tag_purple")]
    pub tag_purple: String,
    #[serde(default = "default_tag_red")]
    pub tag_red: String,
}

fn default_tag_blue() -> String {
    "#7FA8FF".into()
}
fn default_tag_orange() -> String {
    "#F2B35E".into()
}
fn default_tag_teal() -> String {
    "#5CCFC0".into()
}
fn default_tag_purple() -> String {
    "#B29BFF".into()
}
fn default_tag_red() -> String {
    "#FF8E8E".into()
}

impl SemanticColorTokens {
    /// Border color: the theme's own, or a soft blend of surface and text.
    pub fn line(&self) -> String {
        if self.border.is_empty() && !self.soft_fill.is_empty() {
            self.soft_fill.clone()
        } else if self.border.is_empty() {
            crate::ui::mix(&self.bg_surface, &self.text_primary, 0.14)
        } else {
            self.border.clone()
        }
    }

    /// Resting fill for quiet buttons, wells and tabs: one small step up from a panel.
    pub fn soft(&self) -> String {
        if !self.soft_fill.is_empty() {
            return self.soft_fill.clone();
        }
        crate::ui::mix(&self.bg_surface, &self.text_primary, 0.07)
    }

    /// Hover fill that goes with [`Self::soft`].
    pub fn soft_hover(&self) -> String {
        if !self.soft_fill_hover.is_empty() {
            return self.soft_fill_hover.clone();
        }
        if !self.soft_fill.is_empty() {
            return crate::ui::mix(&self.soft_fill, &self.text_primary, 0.08);
        }
        crate::ui::mix(&self.bg_surface, &self.text_primary, 0.13)
    }

    /// Fill of the row or card that has focus: the panel colour warmed by the accent.
    pub fn focus_fill(&self) -> String {
        crate::ui::mix(&self.bg_elevated, &self.accent_primary, 0.08)
    }

    /// Small facts and counts use the muted colour on panels. Several palettes pick one meant
    /// for code comments, too faint for that, so lift it towards the text colour until it reads.
    fn keep_muted_readable(&mut self) {
        for _ in 0..20 {
            if contrast(&self.text_muted, &self.bg_elevated) >= MIN_MUTED_CONTRAST {
                return;
            }
            self.text_muted = crate::ui::mix(&self.text_muted, &self.text_primary, 0.06);
        }
    }

    /// Readable text color for a solid `fill` (light text on dark fills and the reverse).
    pub fn on_fill(&self, fill: &str) -> String {
        let v = u32::from_str_radix(fill.trim_start_matches('#').get(..6).unwrap_or("000000"), 16).unwrap_or(0);
        let (r, g, b) = ((v >> 16) & 0xFF, (v >> 8) & 0xFF, v & 0xFF);
        let luma = 0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32;
        if luma > 140.0 { self.bg_base.clone() } else { self.text_primary.clone() }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ThemeStyle {
    pub card_radius_px: f32,
    pub focus_glow_blur_px: f32,
    pub backdrop_blur_strength: f32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NanoTheme {
    pub name: String,
    pub author: String,
    pub is_dark: bool,
    pub colors: SemanticColorTokens,
    pub style: ThemeStyle,
}

/// Lowest contrast between muted text and a raised panel.
const MIN_MUTED_CONTRAST: f32 = 4.2;

/// WCAG contrast ratio of two `#RRGGBB` colours (1 = same, 21 = black on white).
fn contrast(a: &str, b: &str) -> f32 {
    let luminance = |s: &str| {
        let v = u32::from_str_radix(s.trim_start_matches('#').get(..6).unwrap_or("000000"), 16).unwrap_or(0);
        let part = |shift: u32| {
            let x = ((v >> shift) & 0xFF) as f32 / 255.0;
            if x <= 0.03928 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub struct ThemeEngine {
    builtin: Vec<NanoTheme>,
    active_index: usize,
}

impl ThemeEngine {
    pub fn load_builtin() -> Self {
        let raw: [&str; 7] = [
            include_str!("../../assets/themes/nano-dark.toml"),
            include_str!("../../assets/themes/ember.toml"),
            include_str!("../../assets/themes/dracula.toml"),
            include_str!("../../assets/themes/catppuccin-mocha.toml"),
            include_str!("../../assets/themes/nord.toml"),
            include_str!("../../assets/themes/tokyo-night.toml"),
            include_str!("../../assets/themes/gruvbox-dark.toml"),
        ];
        let builtin = raw
            .iter()
            .filter_map(|s| toml::from_str::<NanoTheme>(s).ok())
            .map(|mut theme| {
                theme.colors.keep_muted_readable();
                theme
            })
            .collect();
        Self { builtin, active_index: 0 }
    }

    pub fn active(&self) -> Option<&NanoTheme> {
        self.builtin.get(self.active_index)
    }

    /// Hot-swap theme without restarting (Phase 1 requirement).
    pub fn set_active(&mut self, index: usize) -> bool {
        if index < self.builtin.len() {
            self.active_index = index;
            true
        } else {
            false
        }
    }
}

/// Colours for a built-in theme's Quick Menu swatch: (accent_primary, accent_secondary, surface).
/// `None` for unknown names.
pub fn builtin_swatch(name: &str) -> Option<(&'static str, &'static str, &'static str)> {
    use std::sync::OnceLock;
    static BUILTIN: OnceLock<Vec<NanoTheme>> = OnceLock::new();
    let themes = BUILTIN.get_or_init(|| ThemeEngine::load_builtin().builtin);
    themes.iter().find(|t| t.name == name).map(|t| {
        (
            t.colors.accent_primary.as_str(),
            t.colors.accent_secondary.as_str(),
            t.colors.bg_surface.as_str(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_theme_loads_with_readable_muted_text() {
        let themes = ThemeEngine::load_builtin().builtin;
        assert_eq!(themes.len(), 7);
        for t in &themes {
            let ratio = contrast(&t.colors.text_muted, &t.colors.bg_elevated);
            assert!(ratio >= MIN_MUTED_CONTRAST, "{}: {ratio}", t.name);
        }
    }

    /// The pickers choose a theme by its place in `THEMES`, so both lists must agree.
    #[test]
    fn theme_names_match_the_loaded_themes() {
        let loaded: Vec<String> = ThemeEngine::load_builtin().builtin.into_iter().map(|t| t.name).collect();
        assert_eq!(loaded, crate::ui::THEMES);
    }

    /// A theme named after a known palette may only use that palette's published colours.
    #[test]
    fn named_themes_use_their_official_palette() {
        let palettes: [(&str, &str, &str); 5] = [
            (
                "Catppuccin Mocha",
                include_str!("../../assets/themes/catppuccin-mocha.toml"),
                "f5e0dc f2cdcd f5c2e7 cba6f7 f38ba8 eba0ac fab387 f9e2af a6e3a1 94e2d5 89dceb 74c7ec 89b4fa \
                 b4befe cdd6f4 bac2de a6adc8 9399b2 7f849c 6c7086 585b70 45475a 313244 1e1e2e 181825 11111b",
            ),
            (
                // The last four are the panel, sidebar and dim text tones of Dracula's own app themes.
                "Dracula",
                include_str!("../../assets/themes/dracula.toml"),
                "282a36 44475a f8f8f2 6272a4 8be9fd 50fa7b ffb86c ff79c6 bd93f9 ff5555 f1fa8c \
                 343746 21222c 191a21 bfbfbf",
            ),
            (
                "Nord",
                include_str!("../../assets/themes/nord.toml"),
                "2e3440 3b4252 434c5e 4c566a d8dee9 e5e9f0 eceff4 8fbcbb 88c0d0 81a1c1 5e81ac bf616a \
                 d08770 ebcb8b a3be8c b48ead",
            ),
            (
                "Tokyo Night",
                include_str!("../../assets/themes/tokyo-night.toml"),
                "1a1b26 16161e 24283b 292e42 7aa2f7 7dcfff 565f89 737aa2 c0caf5 a9b1d6 3b4261 9ece6a \
                 73daca bb9af7 ff9e64 9d7cd8 f7768e 414868 e0af68",
            ),
            (
                "Gruvbox Dark",
                include_str!("../../assets/themes/gruvbox-dark.toml"),
                "1d2021 282828 32302f 3c3836 504945 665c54 7c6f64 928374 fbf1c7 ebdbb2 d5c4a1 bdae93 \
                 a89984 fb4934 b8bb26 fabd2f 83a598 d3869b 8ec07c fe8019",
            ),
        ];
        for (name, source, palette) in palettes {
            assert!(source.contains(&format!("name = \"{name}\"")), "{name}");
            for value in source.split('"').filter(|v| v.starts_with('#') && v.len() >= 7) {
                let base = value[1..7].to_lowercase();
                assert!(palette.contains(&base), "{name}: {value} is not in its palette");
            }
        }
    }
}
