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
