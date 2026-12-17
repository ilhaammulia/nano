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
}

impl SemanticColorTokens {
    /// Border color: the theme's own, or a soft blend of surface and text.
    pub fn line(&self) -> String {
        if self.border.is_empty() {
            crate::ui::mix(&self.bg_surface, &self.text_primary, 0.14)
        } else {
            self.border.clone()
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

pub struct ThemeEngine {
    builtin: Vec<NanoTheme>,
    active_index: usize,
}

impl ThemeEngine {
    pub fn load_builtin() -> Self {
        let raw: [&str; 6] = [
            include_str!("../../assets/themes/nano-dark.toml"),
            include_str!("../../assets/themes/dracula.toml"),
            include_str!("../../assets/themes/catppuccin-mocha.toml"),
            include_str!("../../assets/themes/nord.toml"),
            include_str!("../../assets/themes/tokyo-night.toml"),
            include_str!("../../assets/themes/gruvbox-dark.toml"),
        ];
        let builtin = raw
            .iter()
            .filter_map(|s| toml::from_str::<NanoTheme>(s).ok())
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
