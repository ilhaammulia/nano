//! Discord Rich Presence setup and configuration handlers for NanoShell.

use super::*;

impl NanoShell {
    /// Push the saved Discord settings to the presence worker and the Settings screen.
    pub(crate) fn apply_discord_config(&mut self) {
        let cfg = self.cfg().discord;
        self.presence.set_client_id(&cfg.effective_id());
        self.settings_state.discord_enabled = cfg.is_on();
        self.settings_state.discord_custom_id = cfg.client_id.trim().to_string();
    }

    /// Open the Discord setup screen, prefilled with the saved settings.
    pub(crate) fn open_discord_setup(&mut self) {
        let cfg = self.cfg().discord;
        self.discord_state = crate::ui::views::discord_setup::DiscordState {
            enabled: cfg.is_on(),
            id: cfg.client_id.trim().to_string(),
            builtin: !crate::discord::DEFAULT_APP_ID.is_empty(),
            focused: 0,
            status: String::new(),
        };
        self.nav.push(View::Discord);
    }

    pub(crate) fn save_discord(&mut self, cx: &mut Context<Self>) {
        let id = self.discord_state.id.trim().to_string();
        let enabled = self.discord_state.enabled;
        if !id.is_empty() && !crate::discord::valid_app_id(&id) {
            self.discord_state.status = "The Application ID is a long number (about 18 digits)".into();
            return;
        }
        let path = self.data_dir.join("nano.toml");
        let _ = crate::application::SettingsUseCase::update_and_save(
            &self.config,
            &path,
            |cfg| {
                cfg.discord.client_id = id.clone();
                cfg.discord.enabled = Some(enabled);
            },
        );
        self.apply_discord_config();
        let usable = !self.cfg().discord.effective_id().is_empty();
        self.settings_state.status = if !enabled {
            "Discord status turned off".into()
        } else if !usable {
            "Discord status is on but needs an Application ID to connect".into()
        } else {
            "Discord status is on. It shows when you play a game".into()
        };
        let _ = self.nav.pop();
        cx.notify();
    }

    pub(crate) fn discord_state_focus(&mut self, i: usize) {
        self.discord_state.focused = i;
    }

    pub(crate) fn discord_save_click(&mut self, cx: &mut Context<Self>) {
        self.save_discord(cx);
    }

    pub(crate) fn discord_back(&mut self) {
        let _ = self.nav.pop();
    }

    /// Focus order on the Discord screen: 0 switch, 1 custom ID field, 2 save, 3 back.
    pub(crate) const DISCORD_ROWS: usize = 4;

    pub(crate) fn discord_toggle(&mut self) {
        self.discord_state.enabled = !self.discord_state.enabled;
    }

    pub(crate) fn discord_open_keyboard(&mut self, cx: &mut Context<Self>) {
        self.discord_state.focused = 1;
        self.keyboard_state = Some(KeyboardState::default());
        self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::DiscordId, field: 0 });
        cx.notify();
    }

    pub(crate) fn discord_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let m = &ev.keystroke.modifiers;
        // X opens the on-screen keyboard for the custom ID field.
        if key == "x" && self.discord_state.focused == 1 {
            self.discord_open_keyboard(cx);
            return;
        }
        match key {
            "escape" => { let _ = self.nav.pop(); }
            "tab" | "down" => {
                self.discord_state.focused = (self.discord_state.focused + 1) % Self::DISCORD_ROWS
            }
            "up" => {
                self.discord_state.focused =
                    (self.discord_state.focused + Self::DISCORD_ROWS - 1) % Self::DISCORD_ROWS
            }
            "enter" => match self.discord_state.focused {
                0 => self.discord_toggle(),
                1 => self.discord_open_keyboard(cx),
                3 => { let _ = self.nav.pop(); }
                _ => self.save_discord(cx),
            },
            " " | "space" if self.discord_state.focused == 0 => self.discord_toggle(),
            "backspace" if self.discord_state.focused == 1 => {
                self.discord_state.id.pop();
            }
            "v" if (m.control || m.platform) && self.discord_state.focused == 1 => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.discord_state.type_text(&text);
                }
            }
            _ => {
                if self.discord_state.focused == 1 && !(m.control || m.platform || m.alt) {
                    if let Some(t) = ev.keystroke.key_char.clone() {
                        self.discord_state.type_text(&t);
                    }
                }
            }
        }
        cx.notify();
    }
}
