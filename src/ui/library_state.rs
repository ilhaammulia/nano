//! Library filter, sort, and view-state logic.

use crate::core::models::Game;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum LibraryFilter {
    #[default]
    All,
    PlayStation2,
    PlayStation1,
    PSP,
    GameCube,
    Nintendo3DS,
    Android,
    Favorites,
    RecentlyPlayed,
}

/// Number of filter tabs, see [`LibraryFilter`].
pub(crate) const FILTER_COUNT: usize = 9;

/// Sort order for the library list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum LibrarySort {
    #[default]
    TitleAZ,
    LastPlayed,
    Rating,
    ReleaseYear,
}

/// State for the library view: caches filtered + sorted indices into the master `all_games` list
/// so filter tabs, sorting, and search never re-clone thousands of `Game` structs or re-query SQLite.
#[derive(Clone, Debug, Default)]
pub(crate) struct LibraryState {
    pub filter: LibraryFilter,
    pub sort: LibrarySort,
    /// Index of the focused game in `filtered_indices`.
    pub focused: usize,
    /// Cached indices into the master `all_games` slice.
    pub filtered_indices: Vec<usize>,
    /// Title search typed with the on-screen keyboard (empty = no search).
    pub query: String,
    /// Games per filter, in tab order: All, PS2, PS1, PSP, GC, 3DS, Android, Favorites, Recently Played.
    pub counts: [usize; FILTER_COUNT],
    counts_generation: Option<u64>,
    cache_key: Option<(u64, LibraryFilter, LibrarySort, String)>,
}

impl LibraryState {
    /// Ensure `counts` and `filtered_indices` match `(generation, filter, sort, query)`.
    /// Returns `true` if the index list was rebuilt.
    pub fn ensure_cached(&mut self, all: &[Game], generation: u64) -> bool {
        if self.counts_generation != Some(generation) {
            let mut counts = [all.len(), 0, 0, 0, 0, 0, 0, 0, 0];
            for g in all {
                match g.platform.as_str() {
                    "PS2" => counts[1] += 1,
                    "PS1" => counts[2] += 1,
                    "PSP" => counts[3] += 1,
                    "GC" => counts[4] += 1,
                    "3DS" => counts[5] += 1,
                    "Android" => counts[6] += 1,
                    _ => {}
                }
                if g.is_favorite {
                    counts[7] += 1;
                }
                if g.last_played_at.is_some() {
                    counts[8] += 1;
                }
            }
            self.counts = counts;
            self.counts_generation = Some(generation);
        }

        let q = self.query.trim().to_lowercase();
        let next_key = (generation, self.filter, self.sort, q);
        if self.cache_key.as_ref() == Some(&next_key) {
            if self.focused >= self.filtered_indices.len() {
                self.focused = self.filtered_indices.len().saturating_sub(1);
            }
            return false;
        }

        let q_ref = next_key.3.as_str();
        let has_q = !q_ref.is_empty();
        let filter = self.filter;
        let mut indices: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, g)| match filter {
                LibraryFilter::PlayStation2 => g.platform == "PS2",
                LibraryFilter::PlayStation1 => g.platform == "PS1",
                LibraryFilter::PSP => g.platform == "PSP",
                LibraryFilter::GameCube => g.platform == "GC",
                LibraryFilter::Nintendo3DS => g.platform == "3DS",
                LibraryFilter::Android => g.platform == "Android",
                LibraryFilter::Favorites => g.is_favorite,
                LibraryFilter::RecentlyPlayed => g.last_played_at.is_some(),
                LibraryFilter::All => true,
            })
            .filter(|(_, g)| !has_q || g.title.to_lowercase().contains(q_ref))
            .map(|(i, _)| i)
            .collect();

        match self.sort {
            LibrarySort::TitleAZ => {
                indices.sort_by(|&a, &b| all[a].title.cmp(&all[b].title));
            }
            LibrarySort::LastPlayed => {
                indices.sort_by(|&a, &b| all[b].last_played_at.cmp(&all[a].last_played_at));
            }
            LibrarySort::Rating => {
                indices.sort_by(|&a, &b| {
                    all[b]
                        .rating
                        .partial_cmp(&all[a].rating)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            }
            LibrarySort::ReleaseYear => {
                indices.sort_by(|&a, &b| all[b].release_year.cmp(&all[a].release_year));
            }
        }

        self.filtered_indices = indices;
        self.cache_key = Some(next_key);
        if self.focused >= self.filtered_indices.len() {
            self.focused = self.filtered_indices.len().saturating_sub(1);
        }
        true
    }

    pub fn len(&self) -> usize {
        self.filtered_indices.len()
    }

    pub fn game_at<'a>(&self, all: &'a [Game], pos: usize) -> Option<&'a Game> {
        self.filtered_indices.get(pos).and_then(|&idx| all.get(idx))
    }

    /// Move focus in the filtered list (wraps around).
    #[allow(dead_code)]
    pub fn move_focus(&mut self, delta: isize) {
        if self.filtered_indices.is_empty() {
            return;
        }
        let n = self.filtered_indices.len() as isize;
        self.focused = (self.focused as isize + delta).rem_euclid(n) as usize;
    }

    /// Move in the cover grid: `dx` columns left/right, `dy` rows up/down. Stops at the edges.
    pub fn step(&mut self, dx: isize, dy: isize, cols: usize) {
        let n = self.filtered_indices.len() as isize;
        if n == 0 {
            return;
        }
        let target = self.focused as isize + dx + dy * cols as isize;
        if (0..n).contains(&target) {
            self.focused = target as usize;
        }
    }

    /// Position of the current filter in the tab row.
    pub fn filter_index(&self) -> usize {
        match self.filter {
            LibraryFilter::All => 0,
            LibraryFilter::PlayStation2 => 1,
            LibraryFilter::PlayStation1 => 2,
            LibraryFilter::PSP => 3,
            LibraryFilter::GameCube => 4,
            LibraryFilter::Nintendo3DS => 5,
            LibraryFilter::Android => 6,
            LibraryFilter::Favorites => 7,
            LibraryFilter::RecentlyPlayed => 8,
        }
    }

    /// Jump to the tab at `index` (wraps). The caller must call `refresh` after.
    pub fn set_filter_index(&mut self, index: usize) {
        self.filter = [
            LibraryFilter::All,
            LibraryFilter::PlayStation2,
            LibraryFilter::PlayStation1,
            LibraryFilter::PSP,
            LibraryFilter::GameCube,
            LibraryFilter::Nintendo3DS,
            LibraryFilter::Android,
            LibraryFilter::Favorites,
            LibraryFilter::RecentlyPlayed,
        ][index % FILTER_COUNT];
        self.focused = 0;
    }

    /// Cycle to the next filter. The caller must call `refresh` with the full list after.
    pub fn next_filter(&mut self) {
        self.filter = match self.filter {
            LibraryFilter::All => LibraryFilter::PlayStation2,
            LibraryFilter::PlayStation2 => LibraryFilter::PlayStation1,
            LibraryFilter::PlayStation1 => LibraryFilter::PSP,
            LibraryFilter::PSP => LibraryFilter::GameCube,
            LibraryFilter::GameCube => LibraryFilter::Nintendo3DS,
            LibraryFilter::Nintendo3DS => LibraryFilter::Android,
            LibraryFilter::Android => LibraryFilter::Favorites,
            LibraryFilter::Favorites => LibraryFilter::RecentlyPlayed,
            LibraryFilter::RecentlyPlayed => LibraryFilter::All,
        };
    }

    /// Cycle to the next sort order.
    pub fn next_sort(&mut self) {
        self.sort = match self.sort {
            LibrarySort::TitleAZ => LibrarySort::LastPlayed,
            LibrarySort::LastPlayed => LibrarySort::Rating,
            LibrarySort::Rating => LibrarySort::ReleaseYear,
            LibrarySort::ReleaseYear => LibrarySort::TitleAZ,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, title: &str, platform: &str, fav: bool, year: Option<i32>) -> Game {
        Game {
            id: id.to_string(),
            igdb_id: None,
            title: title.to_string(),
            summary: None,
            genres: Vec::new(),
            release_year: year,
            rating: None,
            platform: platform.to_string(),
            rom_path: format!("/roms/{id}.iso"),
            emulator_id: "pcsx2".to_string(),
            cover_path: None,
            backdrop_path: None,
            is_favorite: fav,
            playtime_seconds: 0,
            last_played_at: None,
        }
    }

    #[test]
    fn caches_filtered_indices_and_invalidates_only_on_change() {
        let all = vec![
            game("1", "Zelda", "3DS", true, Some(2011)),
            game("2", "God of War", "PS2", false, Some(2005)),
            game("3", "Gran Turismo", "PS2", true, Some(2001)),
        ];
        let mut st = LibraryState::default();
        assert!(st.ensure_cached(&all, 1));
        assert_eq!(st.filtered_indices, vec![1, 2, 0]);
        assert_eq!(st.counts[0], 3);
        assert_eq!(st.counts[1], 2);
        assert_eq!(st.counts[5], 1);
        assert_eq!(st.counts[7], 2);

        // Every tab index leads to its own filter and back.
        for i in 0..FILTER_COUNT {
            st.set_filter_index(i);
            assert_eq!(st.filter_index(), i);
        }
        st.set_filter_index(0);

        // Same generation, filter, sort, query -> cache hit!
        assert!(!st.ensure_cached(&all, 1));

        // Changing query invalidates and filters by index without cloning.
        st.query = "god".into();
        assert!(st.ensure_cached(&all, 1));
        assert_eq!(st.filtered_indices, vec![1]);
        assert_eq!(st.game_at(&all, 0).map(|g| g.title.as_str()), Some("God of War"));
    }

    #[test]
    fn each_console_tab_counts_and_shows_its_own_platform() {
        for (i, e) in crate::emulator::registry::EMULATORS.iter().enumerate() {
            let all = vec![game("1", "Only", e.platform, false, None)];
            let mut st = LibraryState::default();
            st.set_filter_index(i + 1);
            st.ensure_cached(&all, 1);
            assert_eq!((st.len(), st.counts[i + 1]), (1, 1), "{}", e.platform);
        }
        assert_eq!(FILTER_COUNT, crate::emulator::registry::EMULATORS.len() + 3);
    }
}
