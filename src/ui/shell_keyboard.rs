//! Physical keyboard event routing (shortcuts, RAWG modal, OSK typing) for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        // Dismiss the boot splash on any input.
        if self.boot_started.is_some() {
            self.boot_started = None;
            cx.notify();
            return;
        }
        let key = ev.keystroke.key.as_str();
        if self.launching.is_some() {
            if key == "escape" {
                self.stop_emulator();
                cx.notify();
            }
            return;
        }
        // Section shortcuts: Ctrl+Tab / Ctrl+Shift+Tab cycle, Alt+1..5 jump.
        if self.rawg_picker.is_none() && self.keyboard_state.is_none() && self.context_menu.is_none() {
            let m = &ev.keystroke.modifiers;
            if m.control && key == "tab" {
                self.cycle_tab(if m.shift { -1 } else { 1 }, cx);
                return;
            }
            if m.alt {
                if let Some(d) = key.chars().next().and_then(|ch| ch.to_digit(10)) {
                    if key.len() == 1 && (1..=TABS.len() as u32).contains(&d) {
                        self.goto_tab(d as usize - 1, cx);
                        return;
                    }
                }
            }
        }
        // When the RAWG picker modal is open (and the on-screen keyboard is not), route navigation to it.
        if self.rawg_picker.is_some() && self.keyboard_state.is_none() {
            let m = &ev.keystroke.modifiers;
            match key {
                "up" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = p.focused.saturating_sub(1);
                        }
                    }
                    cx.notify();
                }
                "down" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = (p.focused + 1).min(p.results.len() - 1);
                        }
                    }
                    cx.notify();
                }
                "backspace" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        p.query.pop();
                        p.query_dirty = true;
                    }
                    cx.notify();
                }
                "delete" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        p.query.clear();
                        p.query_dirty = true;
                    }
                    cx.notify();
                }
                "v" if m.control || m.platform => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                        if let Some(p) = self.rawg_picker.as_mut() {
                            p.query.push_str(&text);
                            p.query_dirty = true;
                        }
                        cx.notify();
                    }
                }
                "enter" => {
                    let action = self.rawg_picker.as_ref().map(|p| {
                        if p.query_dirty || p.results.is_empty() {
                            (Some(p.query.clone()), None)
                        } else if !p.loading {
                            (None, p.results.get(p.focused).cloned().map(|h| (p.game.clone(), h)))
                        } else {
                            (None, None)
                        }
                    });
                    if let Some((Some(q), _)) = action {
                        self.run_rawg_search(q, cx);
                    } else if let Some((_, Some((target, match_game)))) = action {
                        self.apply_rawg_match(target, match_game, cx);
                    }
                }
                "escape" | "menu" => {
                    self.rawg_picker = None;
                    cx.notify();
                }
                _ => {
                    if !(m.control || m.platform || m.alt) {
                        if let Some(text) = ev.keystroke.key_char.clone().filter(|t| !t.is_empty()) {
                            if let Some(p) = self.rawg_picker.as_mut() {
                                p.query.push_str(&text);
                                p.query_dirty = true;
                            }
                            cx.notify();
                        }
                    }
                }
            }
            return;
        }
        // When the on-screen keyboard is active, route all input to it.
        if self.keyboard_state.is_some() {
            // A physical keyboard types and deletes directly into the active field.
            if let Some(edit) = self.keyboard_edit {
                let m = &ev.keystroke.modifiers;
                match key {
                    "backspace" => {
                        self.backspace_keyboard_target(edit);
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::LibrarySearch => {
                        self.library_state.query.clear();
                        self.library_state.focused = 0;
                        self.refresh_library();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RawgKey => {
                        self.rawg_key_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::GamesDbKey => {
                        self.tgdb_key_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RaUsername => {
                        self.ra_username_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RaApiKey => {
                        self.ra_key_draft.clear();
                        cx.notify();
                        return;
                    }
                    "delete" if edit.target == KeyboardTarget::RawgQuery => {
                        if let Some(ref mut p) = self.rawg_picker {
                            p.query.clear();
                            p.query_dirty = true;
                        }
                        cx.notify();
                        return;
                    }
                    "v" if m.control || m.platform => {
                        if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                            self.type_into_keyboard_target(edit, &text);
                            cx.notify();
                        }
                        return;
                    }
                    "up" | "down" | "left" | "right" | "enter" | "escape" | "menu" | "tab" => {}
                    _ => {
                        if !(m.control || m.platform || m.alt) {
                            if let Some(text) = ev.keystroke.key_char.clone().filter(|t| !t.is_empty()) {
                                self.type_into_keyboard_target(edit, &text);
                                cx.notify();
                                return;
                            }
                        }
                    }
                }
            }
            self.handle_key(key, cx);
            return;
        }
        if self.nav.current() == Some(&View::CloudLogin) {
            self.login_key(ev, cx);
            return;
        }
        if self.nav.current() == Some(&View::Discord) {
            self.discord_key(ev, cx);
            return;
        }
        self.handle_key(key, cx);
    }

}
