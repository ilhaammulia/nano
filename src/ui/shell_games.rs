//! Game list loading, focus, favorites, library refresh, and view layout helpers for NanoShell.

use super::*;

impl NanoShell {
    /// Load every game from SQLite once.
    pub(crate) fn load_all_games(db: &Arc<Mutex<rusqlite::Connection>>) -> Vec<Game> {
        db.lock()
            .ok()
            .and_then(|conn| {
                let repo = crate::infrastructure::database::SqliteGameRepository(&conn);
                crate::application::LibraryUseCase::new(&repo)
                    .load_games(None)
                    .ok()
            })
            .unwrap_or_default()
    }

    /// Derive the Home ribbon slice from the already-loaded `all_games` cache.
    pub(crate) fn ribbon_games(all: &[Game], ribbon: usize) -> Vec<Game> {
        let mut games: Vec<Game> = match ribbon {
            1 => all.iter().filter(|g| g.last_played_at.is_some()).cloned().collect(),
            2 => all.iter().filter(|g| g.is_favorite).cloned().collect(),
            _ => all.to_vec(),
        };
        if ribbon == 1 {
            games.sort_by(|a, b| b.last_played_at.cmp(&a.last_played_at));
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
        self.all_games = Self::load_all_games(&self.db);
        self.library_generation = self.library_generation.wrapping_add(1);
        if let Some(cur_id) = self.current_game.as_ref().map(|g| g.id.as_str()) {
            if let Some(updated) = self.all_games.iter().find(|g| g.id == cur_id) {
                self.current_game = Some(updated.clone());
            }
        }
        self.games = Self::ribbon_games(&self.all_games, self.ribbon);
        if self.focused >= self.games.len() {
            self.focused = self.games.len().saturating_sub(1);
        }
        self.hero_pending_since = Some(crate::ui::components::busy::anim_ms());
        self.refresh_library();
    }

    /// Re-apply the library filter/sort over the cached `all_games` slice (zero SQLite queries).
    pub(crate) fn refresh_library(&mut self) {
        self.library_scrolled_to = None;
        self.library_state
            .ensure_cached(&self.all_games, self.library_generation);
    }

    /// Refresh every list that shows the library after the database changed, loading SQLite once.
    pub(crate) fn after_library_change(&mut self) {
        self.reload_games();
        self.rom_manager_state.set_games(self.all_games.clone());
    }

    pub(crate) fn set_ribbon(&mut self, index: usize) {
        self.ribbon = index % RIBBONS.len();
        self.focused = 0;
        self.notice.clear();
        self.games = Self::ribbon_games(&self.all_games, self.ribbon);
        self.home_focus.set_items(Vec::new());
        self.hero_pending_since = Some(crate::ui::components::busy::anim_ms());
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
