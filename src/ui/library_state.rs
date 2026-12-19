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
    Favorites,
    RecentlyPlayed,
}

/// Sort order for the library list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum LibrarySort {
    #[default]
    TitleAZ,
    LastPlayed,
    Rating,
    ReleaseYear,
}

/// State for the library view: filters + sorts the full game list.
#[derive(Clone, Debug, Default)]
pub(crate) struct LibraryState {
    pub filter: LibraryFilter,
    pub sort: LibrarySort,
    /// Index of the focused game in the filtered list.
    pub focused: usize,
    pub games: Vec<Game>,
    /// Title search typed with the on-screen keyboard (empty = no search).
    pub query: String,
    /// Games per filter, in tab order: All, PS2, PS1, PSP, GC, 3DS, Favorites, Recently Played.
    pub counts: [usize; 8],
}

impl LibraryState {
    /// Rebuild the filtered + sorted game list from the full library.
    pub fn refresh(&mut self, all: &[Game]) {
        let mut out: Vec<Game> = all.iter().cloned().collect();
        self.counts = [
            all.len(),
            all.iter().filter(|g| g.platform == "PS2").count(),
            all.iter().filter(|g| g.platform == "PS1").count(),
            all.iter().filter(|g| g.platform == "PSP").count(),
            all.iter().filter(|g| g.platform == "GC").count(),
            all.iter().filter(|g| g.platform == "3DS").count(),
            all.iter().filter(|g| g.is_favorite).count(),
            all.iter().filter(|g| g.last_played_at.is_some()).count(),
        ];
        let q = self.query.trim().to_lowercase();
        if !q.is_empty() {
            out.retain(|g| g.title.to_lowercase().contains(&q));
        }
        match self.filter {
            LibraryFilter::PlayStation2 => out.retain(|g| g.platform == "PS2"),
            LibraryFilter::PlayStation1 => out.retain(|g| g.platform == "PS1"),
            LibraryFilter::PSP => out.retain(|g| g.platform == "PSP"),
            LibraryFilter::GameCube => out.retain(|g| g.platform == "GC"),
            LibraryFilter::Nintendo3DS => out.retain(|g| g.platform == "3DS"),
            LibraryFilter::Favorites => out.retain(|g| g.is_favorite),
            LibraryFilter::RecentlyPlayed => {
                out.retain(|g| g.last_played_at.is_some());
            }
            LibraryFilter::All => {}
        }
        match self.sort {
            LibrarySort::TitleAZ => out.sort_by(|a, b| a.title.cmp(&b.title)),
            LibrarySort::LastPlayed => {
                out.sort_by(|a, b| b.last_played_at.cmp(&a.last_played_at));
            }
            LibrarySort::Rating => out.sort_by(|a, b| b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal)),
            LibrarySort::ReleaseYear => {
                out.sort_by(|a, b| b.release_year.cmp(&a.release_year));
            }
        }
        self.games = out;
        if self.focused >= self.games.len() {
            self.focused = self.games.len().saturating_sub(1);
        }
    }

    /// Move focus in the filtered list (wraps around).
    pub fn move_focus(&mut self, delta: isize) {
        if self.games.is_empty() {
            return;
        }
        let n = self.games.len() as isize;
        self.focused = (self.focused as isize + delta).rem_euclid(n) as usize;
    }

    /// Move in the cover grid: `dx` columns left/right, `dy` rows up/down. Stops at the edges.
    pub fn step(&mut self, dx: isize, dy: isize, cols: usize) {
        let n = self.games.len() as isize;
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
            LibraryFilter::Favorites => 6,
            LibraryFilter::RecentlyPlayed => 7,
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
            LibraryFilter::Favorites,
            LibraryFilter::RecentlyPlayed,
        ][index % 8];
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
            LibraryFilter::Nintendo3DS => LibraryFilter::Favorites,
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
