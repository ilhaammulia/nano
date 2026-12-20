//! Game list loading, focus, favorites, library refresh, and view layout helpers for NanoShell.

use super::*;

impl NanoShell {
    pub(crate) fn load_games(db: &Arc<Mutex<rusqlite::Connection>>, ribbon: usize) -> Vec<Game> {
        let mut games = db
            .lock()
            .ok()
            .and_then(|conn| {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo)
                    .load_games(None)
                    .ok()
            })
            .unwrap_or_default();
        match ribbon {
            1 => {
                games.retain(|g| g.last_played_at.is_some());
                games.sort_by(|a, b| b.last_played_at.cmp(&a.last_played_at));
            }
            2 => games.retain(|g| g.is_favorite),
            _ => {}
        }
        games
    }

    /// Remove a game: its ROM file and its library entry go. Save files, save states,
    /// memory cards and the emulator settings are never touched.
    pub(crate) fn remove_game(&mut self, game: Game, cx: &mut Context<Self>) {
        let rom = std::path::Path::new(&game.rom_path);
        let rom_note = match std::fs::remove_file(rom) {
            Ok(()) => "ROM deleted",
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "ROM was already gone",
            Err(_) => "ROM file could not be deleted",
        };
        let result = match self.db.lock() {
            Ok(conn) => {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo).delete_game(&game.id)
            }
            Err(_) => Err("database is busy".to_string()),
        };
        match result {
            Ok(_) => {
                self.after_library_change();
                self.announce(&format!(
                    "Removed {} from the library. {rom_note}; saves are kept.",
                    game.title
                ));
            }
            Err(e) => self.announce(&format!("Could not remove {}: {e}", game.title)),
        }
        cx.notify();
    }

    pub(crate) fn reload_games(&mut self) {
        self.games = Self::load_games(&self.db, self.ribbon);
        if self.focused >= self.games.len() {
            self.focused = self.games.len().saturating_sub(1);
        }
        self.hero_pending_since = Some(crate::ui::components::busy::anim_ms());
        // Library view shows all games with its own filter/sort.
        self.refresh_library();
    }

    /// Re-load the full game list and re-apply the library filter/sort.
    pub(crate) fn refresh_library(&mut self) {
        self.library_scrolled_to = None;
        if let Ok(conn) = self.db.lock() {
            let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
            if let Ok(all) = crate::application::LibraryUseCase::new(&repo).load_games(None) {
                if let Some(cur_id) = self.current_game.as_ref().map(|g| g.id.as_str()) {
                    if let Some(updated) = all.iter().find(|g| g.id == cur_id) {
                        self.current_game = Some(updated.clone());
                    }
                }
                self.library_state.refresh(&all);
            }
        }
    }

    /// Refresh every list that shows the library after the database changed.
    pub(crate) fn after_library_change(&mut self) {
        self.reload_games();
        if let Ok(conn) = self.db.lock() {
            self.rom_manager_state.refresh_games(&conn);
        }
    }

    pub(crate) fn set_ribbon(&mut self, index: usize) {
        self.ribbon = index % RIBBONS.len();
        self.focused = 0;
        self.notice.clear();
        self.games = Self::load_games(&self.db, self.ribbon);
        self.home_focus.set_items(Vec::new());
        self.hero_pending_since = Some(crate::ui::components::busy::anim_ms());
        self.refresh_library();
    }

    /// Move home focus in a direction and debounce the hero backdrop swap so rapid
    /// Left/Right navigation never decodes skipped games' backdrops.
    pub(crate) fn move_home_focus(&mut self, dir: MoveDir, _cx: &mut Context<Self>) -> usize {
        let prev = self.focused;
        self.home_focus.move_dir(dir);
        let focused = self.home_focus.focused();
        self.focused = focused;
        let game_count = self.games.len();
        if focused != prev && focused < game_count {
            self.hero_pending_since = Some(crate::ui::components::busy::anim_ms());
        }
        // Scrolling the shelf to follow focus happens in `render` when `focused` changes.
        focused
    }

    pub(crate) fn toggle_favorite(&mut self) {
        let Some(game) = self.games.get(self.focused).cloned() else {
            return;
        };
        let now_fav = !game.is_favorite;
        let result = match self.db.lock() {
            Ok(conn) => {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo).set_favorite(&game.id, now_fav)
            }
            Err(e) => Err(e.to_string()),
        };
        match result {
            Ok(_) => {
                self.notice = format!(
                    "{} {}",
                    game.title,
                    if now_fav { "added to Favorites" } else { "removed from Favorites" }
                );
                self.reload_games();
                if let Some(pos) = self.games.iter().position(|g| g.id == game.id) {
                    self.focused = pos;
                }
            }
            Err(e) => self.notice = format!("Could not update favorite: {e}"),
        }
    }

    /// Scale a size by `ui_scale` (1.0 at 800p, ~1.2 at 1080p, 2.0 at 4K).
    pub(crate) fn spx(&self, v: f32) -> gpui_kit::Pixels {
        px(v * self.ui_scale)
    }

    /// The Library list's inner scroll position, shared with the drag-to-scroll helper.
    pub(crate) fn library_base(&self) -> ScrollHandle {
        self.library_scroll.0.borrow().base_handle.clone()
    }
}
