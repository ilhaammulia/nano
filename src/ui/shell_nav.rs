//! Navigation, tabs, Game Hub actions, context menus, and on-screen keyboard handlers for NanoShell.

use super::*;

impl NanoShell {
    /// Open the side panel with its slide-in animation.
    pub(crate) fn open_quick_menu(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() != Some(&View::QuickMenu) {
            self.nav.push(View::QuickMenu);
            cx.global::<AudioPlayer>().play_side_menu(true);
        }
        self.quick_menu_opened = Some(crate::ui::components::busy::anim_ms());
    }

    /// Close the on-screen keyboard without changing the text that was typed.
    pub(crate) fn close_keyboard(&mut self, cx: &mut Context<Self>) {
        cx.global::<AudioPlayer>().play_modal(false);
        self.keyboard_state = None;
        self.keyboard_edit = None;
        cx.notify();
    }

    /// The search button in the Library header: open the search modal with the on-screen keyboard.
    pub(crate) fn open_library(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() != Some(&View::Library) {
            self.refresh_library();
            self.nav.push(View::Library);
            cx.global::<AudioPlayer>().play_tab();
        }
        cx.notify();
    }

    /// Which title-bar tab the current screen belongs to (the deepest main section in the stack).
    pub(crate) fn active_tab(&self) -> usize {
        self.nav
            .as_slice()
            .iter()
            .rev()
            .find_map(|v| match v {
                View::Home => Some(0),
                View::Library => Some(1),
                View::Emulators => Some(2),
                View::Saves => Some(3),
                View::Settings => Some(4),
                _ => None,
            })
            .unwrap_or(0)
    }

    /// Jump straight to a main section from anywhere (title-bar tab, LT/RT, Ctrl+Tab, Alt+1..5).
    pub(crate) fn goto_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        let target = match index {
            0 => View::Home,
            1 => View::Library,
            2 => View::Emulators,
            3 => View::Saves,
            _ => View::Settings,
        };
        if self.nav.len() == 1 && self.nav.current() == Some(&target) {
            return;
        }
        if self.nav.current() == Some(&target) {
            return;
        }
        self.context_menu = None;
        self.in_game_menu = None;
        self.nav.clear_to_home();
        cx.global::<AudioPlayer>().play_tab();
        match target {
            View::Library => {
                self.refresh_library();
                self.nav.push(View::Library);
            }
            View::Saves => self.open_saves(),
            View::Home => {}
            other => {
                self.nav.push(other);
            }
        }
        cx.notify();
    }

    pub(crate) fn cycle_tab(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = TABS.len() as isize;
        let next = (self.active_tab() as isize + delta).rem_euclid(n) as usize;
        self.goto_tab(next, cx);
    }

    pub(crate) fn open_search(&mut self, cx: &mut Context<Self>) {
        cx.global::<AudioPlayer>().play_modal(true);
        if self.nav.current() != Some(&View::Library) {
            self.refresh_library();
            self.nav.push(View::Library);
        }
        self.keyboard_state = Some(KeyboardState::default());
        self.keyboard_edit = Some(KeyboardEdit { target: KeyboardTarget::LibrarySearch, field: 0 });
        cx.notify();
    }

    /// Run one row of the Game Details action list.
    pub(crate) fn hub_activate(&mut self, index: usize, cx: &mut Context<Self>) {
        match index {
            0 => {
                if let Some(game) = self.current_game.clone() {
                    cx.global::<AudioPlayer>().play_launch();
                    self.launch_game(game);
                }
            }
            1 => self.hub_toggle_favorite(cx),
            2 => self.open_saves(),
            _ => self.open_detail_context_menu(cx),
        }
        cx.notify();
    }

    pub(crate) fn open_detail_context_menu(&mut self, cx: &mut Context<Self>) {
        let Some(ref game) = self.current_game else { return };
        if let Some(idx) = self.games.iter().position(|g| g.id == game.id) {
            self.context_menu_focus = 0;
            let pos = gpui_kit::point(px(320.0), px(340.0));
            self.context_menu = Some((idx, pos));
            cx.global::<AudioPlayer>().play_select();
            cx.notify();
        }
    }

    pub(crate) fn run_detail_context_item(&mut self, game: Game, item_idx: usize, cx: &mut Context<Self>) {
        self.context_menu = None;
        match item_idx {
            0 => self.fix_match_game(game, cx),
            1 => self.open_rawg_picker(game, cx),
            2 => {
                let target = std::path::Path::new(&game.rom_path);
                if let Err(e) = crate::infrastructure::saves_fs::reveal_file(target) {
                    self.notice = format!("Could not open folder: {e}");
                } else {
                    self.notice = format!("Showing {}", game.title);
                }
            }
            3 => {
                if self.current_game.as_ref().map(|g| g.id.as_str()) == Some(game.id.as_str()) {
                    self.hub_toggle_favorite(cx);
                } else if let Some(idx) = self.games.iter().position(|g| g.id == game.id) {
                    self.focused = idx;
                    self.toggle_favorite();
                }
            }
            4 => {
                self.remove_game(game, cx);
                if self.nav.current() == Some(&View::GameHub) {
                    self.nav.pop();
                }
                self.current_game = None;
            }
            _ => {}
        }
        cx.notify();
    }

    /// Favorite or unfavorite the game shown on the Game Details screen.
    pub(crate) fn hub_toggle_favorite(&mut self, cx: &mut Context<Self>) {
        let Some(game) = self.current_game.clone() else { return };
        let now_fav = !game.is_favorite;
        let saved = match self.db.lock() {
            Ok(conn) => {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo)
                    .set_favorite(&game.id, now_fav)
                    .is_ok()
            }
            Err(_) => false,
        };
        if saved {
            if let Some(g) = self.current_game.as_mut() {
                g.is_favorite = now_fav;
            }
            self.reload_games();
            self.announce(&format!(
                "{} {}",
                game.title,
                if now_fav { "added to Favorites" } else { "removed from Favorites" }
            ));
        }
        cx.notify();
    }

    /// Right click on a game card: focus it and open its menu.
    pub(crate) fn open_card_menu(
        &mut self,
        index: usize,
        position: gpui_kit::Point<gpui_kit::Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.focused = index;
        self.home_focus.set_focused(index);
        self.context_menu = Some((index, position));
        cx.notify();
    }

    /// Back one screen in the navigation stack (Back buttons).
    pub(crate) fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() == Some(&View::QuickMenu) {
            cx.global::<AudioPlayer>().play_side_menu(false);
        } else {
            cx.global::<AudioPlayer>().play_back();
        }
        let _ = self.nav.pop();
        cx.notify();
    }

    /// Back to the home screen (closing QuickMenu or explicit Home actions).
    pub(crate) fn go_home(&mut self, cx: &mut Context<Self>) {
        if self.nav.current() == Some(&View::QuickMenu) {
            cx.global::<AudioPlayer>().play_side_menu(false);
        } else {
            cx.global::<AudioPlayer>().play_back();
        }
        self.nav.clear_to_home();
        cx.notify();
    }

    /// Click on a cover tile: focus it, or open Game Hub if it already has focus.
    pub(crate) fn tile_clicked(&mut self, index: usize, cx: &mut Context<Self>) {
        if components::swipe::click_is_guarded(self.drag_ended) {
            return;
        }
        if self.focused == index {
            if let Some(game) = self.games.get(index).cloned() {
                self.launch_game_hub(game, cx);
            }
        } else {
            self.focused = index;
            self.home_focus.set_focused(index);
        }
        cx.notify();
    }

    /// Click an on-screen keyboard key: focus it and press it.
    pub(crate) fn keyboard_click(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(kb) = self.keyboard_state.as_mut() else { return };
        if index >= kb.key_count() {
            return;
        }
        kb.focused = index;
        self.handle_key("enter", cx);
    }

    /// Route keyboard input to the field identified by `edit`.
    pub(crate) fn type_into_keyboard_target(&mut self, edit: KeyboardEdit, text: &str) {
        match edit.target {
            KeyboardTarget::CloudServer => {
                self.cloud_login_state.type_into_field(edit.field, text);
            }
            KeyboardTarget::CloudUsername => {
                self.cloud_login_state.type_into_field(edit.field, text);
            }
            KeyboardTarget::CloudPassword => {
                self.cloud_login_state.type_into_field(edit.field, text);
            }
            KeyboardTarget::DiscordId => {
                self.discord_state.type_text(text);
            }
            KeyboardTarget::LibrarySearch => {
                self.library_state.query.push_str(text);
                self.library_state.focused = 0;
                self.refresh_library();
            }
            KeyboardTarget::RawgQuery => {
                if let Some(ref mut p) = self.rawg_picker {
                    p.query.push_str(text);
                    p.query_dirty = true;
                }
            }
            KeyboardTarget::RawgKey => {
                self.rawg_key_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
            KeyboardTarget::GamesDbKey => {
                self.tgdb_key_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
            KeyboardTarget::RaUsername => {
                self.ra_username_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
            KeyboardTarget::RaApiKey => {
                self.ra_key_draft.extend(text.chars().filter(|c| !c.is_whitespace() && !c.is_control()));
            }
        }
    }

    /// Backspace into the field identified by `edit`.
    pub(crate) fn backspace_keyboard_target(&mut self, edit: KeyboardEdit) {
        match edit.target {
            KeyboardTarget::CloudServer | KeyboardTarget::CloudUsername | KeyboardTarget::CloudPassword => {
                self.cloud_login_state.backspace_field(edit.field);
            }
            KeyboardTarget::DiscordId => {
                self.discord_state.backspace();
            }
            KeyboardTarget::LibrarySearch => {
                self.library_state.query.pop();
                self.library_state.focused = 0;
                self.refresh_library();
            }
            KeyboardTarget::RawgQuery => {
                if let Some(ref mut p) = self.rawg_picker {
                    p.query.pop();
                    p.query_dirty = true;
                }
            }
            KeyboardTarget::RawgKey => {
                self.rawg_key_draft.pop();
            }
            KeyboardTarget::GamesDbKey => {
                self.tgdb_key_draft.pop();
            }
            KeyboardTarget::RaUsername => {
                self.ra_username_draft.pop();
            }
            KeyboardTarget::RaApiKey => {
                self.ra_key_draft.pop();
            }
        }
    }
}
