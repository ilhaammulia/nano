//! Keyboard and gamepad input handling for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn handle_key(&mut self, key: &str, cx: &mut Context<Self>) {
        // One place for UI sounds: every input path (controller, keyboard, on-screen keys
        // and mouse clicks that call handle_key) makes the same tone for the same action.
        // Nothing played here while the boot splash is still up or an emulator is in front.
        if self.boot_started.is_none() && self.launching.is_none() {
            let audio = cx.global::<AudioPlayer>();
            let in_quick_menu = self.nav.current() == Some(&View::QuickMenu);
            let keyboard_open = self.keyboard_state.is_some();
            match key {
                // The sounds row: switching off plays the off clip here; switching on plays
                // the on clip from set_sounds once the player is enabled.
                "enter" if in_quick_menu
                    && matches!(self.quick_menu_state.activate(), Some(QuickAction::ToggleSounds)) =>
                {
                    if self.cfg().ui_sounds {
                        audio.play_toggle(false);
                    }
                }
                "enter" if keyboard_open => audio.play_typing(),
                "enter" => audio.play_select(),
                "escape" | "menu" | "tab" if keyboard_open => {} // the keyboard branch closes with its own clip
                "escape" | "menu" | "tab" if in_quick_menu => audio.play_side_menu(false),
                "menu" | "tab" if self.nav.current() == Some(&View::Home) => {} // open_quick_menu plays the slide-in clip itself
                "escape" | "menu" => audio.play_back(),
                "guide" => audio.play_modal(!self.show_guide),
                "up" | "down" | "left" | "right" => audio.play_navigate(),
                "lb" | "rb" | "pageup" | "pagedown" => audio.play_tab(),
                _ => {}
            }
        }
        // While a game runs, Guide opens the in-game menu over it.
        if self.launch_handle.is_some() {
            if key == "guide" {
                if self.in_game_menu.is_some() {
                    self.resume_game(cx);
                } else {
                    self.open_game_menu(cx);
                }
                return;
            }
            if let Some(index) = self.in_game_menu {
                let last = components::game_menu::ROWS.len() - 1;
                match key {
                    "up" => self.in_game_menu = Some(index.saturating_sub(1)),
                    "down" => self.in_game_menu = Some((index + 1).min(last)),
                    "escape" => self.resume_game(cx),
                    "enter" => match index {
                        0 => self.resume_game(cx),
                        1 => self.sync_from_game_menu(cx),
                        _ => self.quit_from_game_menu(cx),
                    },
                    _ => {}
                }
                cx.notify();
                return;
            }
        }
        // Guide button toggles the controller legend from anywhere.
        if key == "guide" {
            self.show_guide = !self.show_guide;
            cx.notify();
            return;
        }
        if self.show_guide {
            if matches!(key, "escape" | "enter") {
                self.show_guide = false;
                cx.notify();
            }
            return;
        }
        // Dismiss the boot splash on any input.
        if self.boot_started.is_some() {
            self.boot_started = None;
            cx.notify();
            return;
        }
        // When the on-screen keyboard is active, route all input to it.
        if let Some(ref mut kb) = self.keyboard_state {
            match key {
                "up" | "down" | "left" | "right" => {
                    kb.move_focus(match key {
                        "up" => MoveDir::Up,
                        "down" => MoveDir::Down,
                        "left" => MoveDir::Left,
                        _ => MoveDir::Right,
                    });
                }
                "enter" => {
                    if let Some(action) = kb.activate() {
                        match action {
                            KeyboardAction::Done => {
                                cx.global::<AudioPlayer>().play_modal(false);
                                let was_rawg = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RawgQuery)
                                );
                                let was_key = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RawgKey)
                                );
                                let was_tgdb = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::GamesDbKey)
                                );
                                let was_ra_user = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RaUsername)
                                );
                                let was_ra_key = matches!(
                                    self.keyboard_edit.map(|e| e.target),
                                    Some(KeyboardTarget::RaApiKey)
                                );
                                self.keyboard_state = None;
                                self.keyboard_edit = None;
                                if was_key {
                                    self.save_rawg_key(cx);
                                }
                                if was_tgdb {
                                    self.save_tgdb_key(cx);
                                }
                                if was_ra_user {
                                    self.save_ra_username(cx);
                                }
                                if was_ra_key {
                                    self.save_ra_key(cx);
                                }
                                if was_rawg {
                                    if let Some(q) = self.rawg_picker.as_ref().map(|p| p.query.clone()) {
                                        self.run_rawg_search(q, cx);
                                    }
                                }
                            }
                            KeyboardAction::Backspace => {
                                if let Some(edit) = self.keyboard_edit {
                                    self.backspace_keyboard_target(edit);
                                    cx.notify();
                                }
                            }
                            KeyboardAction::ShiftToggled => {}
                            KeyboardAction::Typed(ch) => {
                                if let Some(edit) = self.keyboard_edit {
                                    self.type_into_keyboard_target(edit, &ch.to_string());
                                    cx.notify();
                                }
                            }
                        }
                    }
                }
                "escape" | "menu" => {
                    self.keyboard_state = None;
                    self.keyboard_edit = None;
                    cx.global::<AudioPlayer>().play_modal(false);
                }
                _ => return,
            }
            cx.notify();
            return;
        }
        // Gamepad/controller navigation for the RAWG picker modal when the OSK is closed.
        if self.rawg_picker.is_some() && self.keyboard_state.is_none() {
            match key {
                "up" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = p.focused.saturating_sub(1);
                        }
                    }
                }
                "down" => {
                    if let Some(p) = self.rawg_picker.as_mut() {
                        if !p.results.is_empty() {
                            p.focused = (p.focused + 1).min(p.results.len() - 1);
                        }
                    }
                }
                "x" => self.open_rawg_query_keyboard(cx),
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
                "escape" | "menu" => self.rawg_picker = None,
                _ => return,
            }
            cx.notify();
            return;
        }
        // Game options menu (card menu or Game Hub "More"): the D-pad, stick and keyboard move
        // inside it, A / Enter runs the highlighted entry, B / Esc / Menu closes it.
        if let Some((idx, _)) = self.context_menu {
            let in_hub = self.nav.current() == Some(&View::GameHub) && self.current_game.is_some();
            let menu_count = if in_hub {
                crate::ui::views::game_detail::HUB_CONTEXT_ITEMS.len()
            } else {
                5
            };
            match key {
                "up" => {
                    self.context_menu_focus = if self.context_menu_focus == 0 {
                        menu_count - 1
                    } else {
                        self.context_menu_focus - 1
                    };
                }
                "down" => {
                    self.context_menu_focus = (self.context_menu_focus + 1) % menu_count;
                }
                "enter" => {
                    let focus = self.context_menu_focus;
                    if in_hub {
                        if let Some(game) = self.current_game.clone() {
                            self.run_detail_context_item(game, focus, cx);
                        } else {
                            self.context_menu = None;
                        }
                    } else {
                        self.activate_card_menu_item(idx, focus, cx);
                    }
                }
                "escape" | "menu" => self.context_menu = None,
                // Anything else is ignored while the menu is open, so a stray button never
                // acts on the screen behind it.
                _ => {}
            }
            cx.notify();
            return;
        }
        match key {
            "tab_prev" => {
                self.cycle_tab(-1, cx);
                return;
            }
            "tab_next" => {
                self.cycle_tab(1, cx);
                return;
            }
            _ => {}
        }

        match self.nav.current() {
            Some(View::Home) => match key {
                "right" => {
                    self.move_home_focus(MoveDir::Right, cx);
                }
                "left" => {
                    self.move_home_focus(MoveDir::Left, cx);
                }
                "rb" | "pagedown" => self.set_ribbon(self.ribbon + 1),
                "lb" | "pageup" => self.set_ribbon(self.ribbon + RIBBONS.len() - 1),
                "enter" => {
                    if self.focused >= self.games.len() {
                        if self.focused == self.games.len() {
                            self.open_library(cx);
                        } else {
                            self.pick_games(false);
                            cx.notify();
                        }
                    } else if let Some(game) = self.games.get(self.focused).cloned() {
                        self.launch_game_hub(game, cx);
                    }
                }
                "x" => self.open_library(cx),
                "y" | "f" => self.toggle_favorite(),
                "select" | "c" => {
                    if !self.games.is_empty() {
                        self.context_menu_focus = 0;
                        let pos = gpui_kit::point(px((self.win_w * 0.5 - 120.0).max(24.0)), px(180.0));
                        self.open_card_menu(self.focused, pos, cx);
                    }
                }
                "menu" | "tab" => self.open_quick_menu(cx),
                _ => return,
            },
            Some(View::QuickMenu) => match key {
                "up" | "left" => self.quick_menu_state.move_focus(-1),
                "down" | "right" => self.quick_menu_state.move_focus(1),
                "enter" => {
                    if let Some(action) = self.quick_menu_state.activate() {
                        self.run_quick_action(action, cx);
                    }
                }
                "escape" | "menu" | "tab" => self.nav.clear_to_home(),
                _ => return,
            },
            Some(View::GameHub) => match key {
                "escape" | "menu" => {
                    self.nav.pop();
                    self.current_game = None;
                }
                "up" => self.hub_focus = self.hub_focus.saturating_sub(1),
                "down" => {
                    self.hub_focus = (self.hub_focus + 1).min(crate::ui::views::game_detail::HUB_ACTIONS - 1)
                }
                "enter" => self.hub_activate(self.hub_focus, cx),
                _ => return,
            },
            Some(View::Library) => match key {
                "up" => self.library_state.step(0, -1, self.library_cols),
                "down" => self.library_state.step(0, 1, self.library_cols),
                "left" => self.library_state.step(-1, 0, self.library_cols),
                "right" => self.library_state.step(1, 0, self.library_cols),
                "lb" | "pageup" => {
                    let i = self.library_state.filter_index();
                    self.library_state.set_filter_index(i + 5);
                    self.refresh_library();
                }
                "rb" | "pagedown" => {
                    let i = self.library_state.filter_index();
                    self.library_state.set_filter_index(i + 1);
                    self.refresh_library();
                }
                "y" => {
                    self.library_state.next_sort();
                    self.refresh_library();
                }
                "x" | "f" => self.open_search(cx),
                "enter" => {
                    if let Some(game) = self.library_state.games.get(self.library_state.focused).cloned()
                    {
                        self.launch_game_hub(game, cx);
                    }
                }
                "escape" | "menu" => {
                    self.nav.pop();
                }
                _ => return,
            },
            Some(View::Settings) => match key {
                "up" | "down" => {
                    if self.settings_state.in_category {
                        self.settings_state.move_option_focus(if key == "up" { -1 } else { 1 });
                    } else {
                        self.settings_state.move_category_focus(if key == "up" { -1 } else { 1 });
                    }
                }
                "left" => {
                    if self.settings_state.in_category {
                        self.settings_state.in_category = false;
                    }
                }
                "right" => {
                    if !self.settings_state.in_category {
                        self.settings_state.in_category = true;
                        self.settings_state.option_focused = 0;
                    }
                }
                "enter" => {
                    if self.settings_state.in_category {
                        if let Some(action) = self.settings_state.activate_option() {
                            self.run_settings_action(action, cx);
                        }
                    } else {
                        self.settings_state.in_category = true;
                        self.settings_state.option_focused = 0;
                    }
                }
                "escape" | "menu" => {
                    if self.settings_state.in_category {
                        self.settings_state.in_category = false;
                    } else {
                        let _ = self.nav.pop();
                    }
                }
                _ => return,
            },
            Some(View::Emulators) => {
                let cols = crate::ui::views::emulators::grid_cols(self.win_w);
                match key {
                    "up" => self.emulators_state.move_focus(0, -1, cols),
                    "down" => self.emulators_state.move_focus(0, 1, cols),
                    "left" => self.emulators_state.move_focus(-1, 0, cols),
                    "right" => self.emulators_state.move_focus(1, 0, cols),
                    "enter" => self.run_emulator_action(),
                    "escape" | "menu" => {
                        if self.emulators_state.menu.is_some() {
                            self.emulators_state.menu = None;
                        } else {
                            let _ = self.nav.pop();
                        }
                    }
                    _ => return,
                }
            }
            Some(View::CloudLogin) => match key {
                "up" => self.cloud_login_state.move_focus(-1),
                "down" | "tab" => self.cloud_login_state.move_focus(1),
                "y" if self.cloud_login_state.focused == 2 => {
                    self.cloud_login_state.reveal_password =
                        !self.cloud_login_state.reveal_password;
                }
                "x" if self.cloud_login_state.focused < 3 => {
                    let target = match self.cloud_login_state.focused {
                        0 => KeyboardTarget::CloudServer,
                        1 => KeyboardTarget::CloudUsername,
                        _ => KeyboardTarget::CloudPassword,
                    };
                    self.keyboard_state = Some(KeyboardState::default());
                    self.keyboard_edit = Some(KeyboardEdit {
                        target,
                        field: self.cloud_login_state.focused,
                    });
                }
                "enter" | "start" => match self.cloud_login_state.focused {
                    0..=1 => self.cloud_login_state.move_focus(1),
                    2 | 3 => {
                        self.cloud_login_state.focused = 3;
                        self.submit_cloud_login(cx);
                    }
                    _ => { let _ = self.nav.pop(); }
                },
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            Some(View::Discord) => match key {
                "up" => {
                    self.discord_state.focused =
                        (self.discord_state.focused + Self::DISCORD_ROWS - 1) % Self::DISCORD_ROWS
                }
                "down" | "tab" => {
                    self.discord_state.focused = (self.discord_state.focused + 1) % Self::DISCORD_ROWS
                }
                "x" if self.discord_state.focused == 1 => self.discord_open_keyboard(cx),
                "enter" => match self.discord_state.focused {
                    0 => self.discord_toggle(),
                    1 => self.discord_open_keyboard(cx),
                    3 => { let _ = self.nav.pop(); }
                    _ => self.save_discord(cx),
                },
                "start" => self.save_discord(cx),
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            Some(View::Saves) => {
                if let Some(menu) = self.saves_state.menu.clone() {
                    // The save options popup is open: move inside it, Enter runs the entry.
                    let n = self.saves_state.menu_entries(menu.card).len() as isize;
                    match key {
                        "up" | "left" if n > 0 => {
                            if let Some(m) = self.saves_state.menu.as_mut() {
                                m.focused = (menu.focused as isize - 1).rem_euclid(n) as usize;
                            }
                        }
                        "down" | "right" if n > 0 => {
                            if let Some(m) = self.saves_state.menu.as_mut() {
                                m.focused = (menu.focused as isize + 1).rem_euclid(n) as usize;
                            }
                        }
                        "enter" => self.save_menu_click(menu.focused, cx),
                        "escape" | "menu" => self.close_save_menu(cx),
                        _ => return,
                    }
                } else {
                    let cols = if self.win_w >= crate::ui::views::saves::SAVES_TWO_COLUMN_W { 2 } else { 1 };
                    match key {
                        "up" => self.saves_state.move_focus(0, -1, cols),
                        "down" => self.saves_state.move_focus(0, 1, cols),
                        "left" => self.saves_state.move_focus(-1, 0, cols),
                        "right" => self.saves_state.move_focus(1, 0, cols),
                        // A, Enter, or Y open what you can do; B / Menu go back.
                        "enter" | "y" => {
                            let card = self.saves_state.focused;
                            self.open_save_menu(card, None, cx);
                        }
                        "escape" | "menu" => { let _ = self.nav.pop(); }
                        _ => return,
                    }
                }
            }
            Some(View::RomManager) => match key {
                "up" => self.rom_manager_state.move_vertical(-1),
                "down" => self.rom_manager_state.move_vertical(1),
                "left" => self.rom_manager_state.focus_games(),
                "right" => self.rom_manager_state.focus_actions(),
                "lb" => self.rom_manager_state.cycle_filter(-1),
                "rb" => self.rom_manager_state.cycle_filter(1),
                "enter" => self.run_rom_action(cx),
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            Some(View::FileBrowser) => match key {
                "up" | "left" => self.file_browser_state.move_focus(-1),
                "down" | "right" => self.file_browser_state.move_focus(1),
                "enter" => self.file_browser_pick(cx),
                "start" => self.file_browser_add(cx),
                "x" => self.file_browser_state.select_all_games(),
                "y" => self.file_browser_state.toggle_select(),
                "backspace" => {
                    if !self.file_browser_state.go_up() {
                        let _ = self.nav.pop();
                    }
                }
                "escape" | "menu" => { let _ = self.nav.pop(); }
                _ => return,
            },
            None => return,
        }
        cx.notify();
    }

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
