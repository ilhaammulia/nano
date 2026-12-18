//! Pure domain types and helpers for library filtering, sorting, and import progress.

use crate::domain::models::Game;

/// Filter applied to the library list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LibraryFilter {
    #[default]
    All,
    PlayStation2,
    PSP,
    Nintendo3DS,
    Favorites,
    RecentlyPlayed,
}

/// Sort order for the library list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LibrarySort {
    #[default]
    TitleAZ,
    LastPlayed,
    Rating,
    ReleaseYear,
}

/// State for the library view: filters + sorts the full game list.
#[derive(Clone, Debug, Default)]
pub struct LibraryState {
    pub filter: LibraryFilter,
    pub sort: LibrarySort,
    /// Index of the focused game in the filtered list.
    pub focused: usize,
    pub games: Vec<Game>,
    /// Title search typed with the on-screen keyboard (empty = no search).
    pub query: String,
    /// Games per filter, in tab order: All, PS2, PSP, 3DS, Favorites, Recently Played.
    pub counts: [usize; 6],
}

impl LibraryState {
    /// Rebuild the filtered + sorted game list from the full library.
    pub fn refresh(&mut self, all: &[Game]) {
        let mut out: Vec<Game> = all.iter().cloned().collect();
        self.counts = [
            all.len(),
            all.iter().filter(|g| g.platform == "PS2").count(),
            all.iter().filter(|g| g.platform == "PSP").count(),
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
            LibraryFilter::PSP => out.retain(|g| g.platform == "PSP"),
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
            LibrarySort::Rating => {
                out.sort_by(|a, b| b.rating.partial_cmp(&a.rating).unwrap_or(std::cmp::Ordering::Equal));
            }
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
            LibraryFilter::PSP => 2,
            LibraryFilter::Nintendo3DS => 3,
            LibraryFilter::Favorites => 4,
            LibraryFilter::RecentlyPlayed => 5,
        }
    }

    /// Jump to the tab at `index` (wraps). The caller must call `refresh` after.
    pub fn set_filter_index(&mut self, index: usize) {
        self.filter = [
            LibraryFilter::All,
            LibraryFilter::PlayStation2,
            LibraryFilter::PSP,
            LibraryFilter::Nintendo3DS,
            LibraryFilter::Favorites,
            LibraryFilter::RecentlyPlayed,
        ][index % 6];
        self.focused = 0;
    }

    /// Cycle to the next filter. The caller must call `refresh` with the full list after.
    pub fn next_filter(&mut self) {
        self.filter = match self.filter {
            LibraryFilter::All => LibraryFilter::PlayStation2,
            LibraryFilter::PlayStation2 => LibraryFilter::PSP,
            LibraryFilter::PSP => LibraryFilter::Nintendo3DS,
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

/// What the progress panel shows while a long job runs. Shared between the worker thread
/// and the UI, which polls it every frame.
#[derive(Debug, Clone, Default)]
pub struct ProgressState {
    pub active: bool,
    pub title: String,
    pub done: usize,
    /// 0 while the total is still unknown.
    pub total: usize,
    pub detail: String,
}

/// Outcome of a batch add.
#[derive(Debug, Default, Clone)]
pub struct AddReport {
    pub added: usize,
    /// Ids of the newly added games (used to fetch their metadata).
    pub added_ids: Vec<String>,
    pub already_present: usize,
    pub failed: Vec<String>,
}

impl AddReport {
    pub fn summary(&self) -> String {
        let mut s = format!("Added {} game(s)", self.added);
        if self.already_present > 0 {
            s.push_str(&format!(", {} already in library", self.already_present));
        }
        if !self.failed.is_empty() {
            s.push_str(&format!(", {} failed ({})", self.failed.len(), self.failed[0]));
        }
        s
    }
}
