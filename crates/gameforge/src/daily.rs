//! Daily challenge: one Sudoku, one Minesweeper board and one Solitaire deal per day, the
//! same for everyone on that day, with a completion streak for each.
//!
//! Days are counted in UTC, so a new challenge starts at midnight UTC.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use gameforge_core::GameId;
use gameforge_core::klondike::DrawMode;
use gameforge_core::minesweeper::BoardConfig;
use gameforge_core::sudoku::Level;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::klondike::KlondikeGame;
use crate::games::minesweeper::MinesweeperGame;
use crate::games::sudoku::SudokuGame;
use crate::stats::key;

/// Key under which daily results are stored.
const STORAGE_KEY: &str = "daily";

/// Seconds in a day.
const DAY_SECONDS: u64 = 24 * 60 * 60;

/// The games offered each day, in the order the Daily screen lists them.
pub const GAMES: [GameId; 3] = [GameId::Sudoku, GameId::Minesweeper, GameId::Klondike];

/// A day, counted from 1 January 1970 (UTC).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Day(u64);

impl Day {
    /// Today, by the system clock in UTC. A clock set before 1970 counts as day 0.
    #[must_use]
    pub fn today() -> Self {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        Self(seconds / DAY_SECONDS)
    }

    /// The calendar date as text, such as "2026-12-24".
    #[must_use]
    pub fn date(self) -> String {
        // Howard Hinnant's days-to-civil conversion: count in 400-year eras starting in
        // March, so leap days fall at the end of each year.
        let days = self.0 + 719_468;
        let era = days / 146_097;
        let day_of_era = days % 146_097;
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let month_index = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * month_index + 2) / 5 + 1;
        let month = if month_index < 10 {
            month_index + 3
        } else {
            month_index - 9
        };
        let year = year_of_era + era * 400 + u64::from(month <= 2);
        format!("{year}-{month:02}-{day:02}")
    }

    /// The day before this one, or `None` for day 0.
    fn previous(self) -> Option<Self> {
        self.0.checked_sub(1).map(Self)
    }

    /// The seed of game `id`'s challenge on this day: the same everywhere, different for
    /// each game and day.
    #[must_use]
    pub fn seed(self, id: GameId) -> u64 {
        // SplitMix64's mixing step spreads neighbouring days across the whole seed range.
        let mut mixed = self
            .0
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(id as u64);
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }
}

/// Today's challenge for game `id` on `day`, or `None` if `id` has no daily challenge.
///
/// # Arguments
///
/// * `id` - One of [`GAMES`].
/// * `day` - The day whose deal to create.
#[must_use]
pub fn create(id: GameId, day: Day) -> Option<Box<dyn Game>> {
    let seed = day.seed(id);
    // `Box<dyn Game>` holds any game behind one type, like a Python variable holding any
    // object with the right methods.
    let game: Box<dyn Game> = match id {
        GameId::Sudoku => Box::new(SudokuGame::new(Level::Medium, seed)),
        GameId::Minesweeper => Box::new(MinesweeperGame::new(seed, BoardConfig::INTERMEDIATE)),
        GameId::Klondike => Box::new(KlondikeGame::new(seed, DrawMode::One)),
        _ => return None,
    };
    Some(game)
}

/// One game's daily results.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The last day its challenge was completed.
    last: Option<Day>,
    /// Days in a row completed, up to `last`.
    streak: u32,
    /// The longest run of days.
    best: u32,
}

impl Entry {
    /// Whether the challenge of `day` is done.
    #[must_use]
    pub fn done_on(&self, day: Day) -> bool {
        self.last == Some(day)
    }

    /// Days in a row completed, still alive on `day` (done today or yesterday).
    #[must_use]
    pub fn streak(&self, day: Day) -> u32 {
        let alive = self.last == Some(day) || (self.last.is_some() && self.last == day.previous());
        if alive { self.streak } else { 0 }
    }

    /// The longest run of days completed.
    #[must_use]
    pub const fn best(&self) -> u32 {
        self.best
    }
}

/// Daily results for every game, saved between sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Daily {
    /// Results by game, keyed by the game's identifier name, such as "Sudoku".
    entries: BTreeMap<String, Entry>,
}

impl Daily {
    /// Read saved results, starting empty when none are saved or they are unreadable.
    ///
    /// # Arguments
    ///
    /// * `storage` - eframe's persistent storage, or `None` when persistence is unavailable.
    #[must_use]
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        storage
            .and_then(|storage| eframe::get_value(storage, STORAGE_KEY))
            .unwrap_or_default()
    }

    /// Write the results to persistent storage.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, self);
    }

    /// Mark game `id`'s challenge of `day` complete, extending its streak. Completing the
    /// same day again changes nothing.
    ///
    /// # Returns
    ///
    /// Whether this call completed it.
    pub fn complete(&mut self, id: GameId, day: Day) -> bool {
        let entry = self.entries.entry(key(id)).or_default();
        if entry.last >= Some(day) {
            return false;
        }
        entry.streak = if entry.last.is_some() && entry.last == day.previous() {
            entry.streak + 1
        } else {
            1
        };
        entry.best = entry.best.max(entry.streak);
        entry.last = Some(day);
        true
    }

    /// Game `id`'s results; empty if it was never completed.
    #[must_use]
    pub fn get(&self, id: GameId) -> Entry {
        self.entries.get(&key(id)).copied().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::MemoryStorage;

    #[test]
    fn seeds_differ_by_game_and_day_and_repeat_for_the_same_pair() {
        let day = Day(20_000);

        assert_eq!(day.seed(GameId::Sudoku), Day(20_000).seed(GameId::Sudoku));
        assert_ne!(day.seed(GameId::Sudoku), day.seed(GameId::Minesweeper));
        assert_ne!(day.seed(GameId::Sudoku), Day(20_001).seed(GameId::Sudoku));
    }

    #[test]
    fn days_convert_to_calendar_dates() {
        assert_eq!(Day(0).date(), "1970-01-01");
        assert_eq!(Day(11_016).date(), "2000-02-29");
        assert_eq!(Day(20_811).date(), "2026-12-24");
    }

    #[test]
    fn every_daily_game_is_created_with_its_day_seed() {
        let day = Day(20_000);

        for id in GAMES {
            let game = create(id, day).expect("daily game");
            assert_eq!(game.seed(), Some(day.seed(id)));
        }
        assert!(create(GameId::Chess, day).is_none());
    }

    #[test]
    fn streaks_grow_on_consecutive_days_and_reset_after_a_gap() {
        let mut daily = Daily::default();

        daily.complete(GameId::Sudoku, Day(10));
        daily.complete(GameId::Sudoku, Day(11));
        daily.complete(GameId::Sudoku, Day(11));
        assert_eq!(daily.get(GameId::Sudoku).streak(Day(12)), 2);
        assert_eq!(daily.get(GameId::Sudoku).streak(Day(13)), 0);
        daily.complete(GameId::Sudoku, Day(14));

        let entry = daily.get(GameId::Sudoku);
        assert!(entry.done_on(Day(14)));
        assert_eq!((entry.streak(Day(14)), entry.best()), (1, 2));
    }

    #[test]
    fn results_load_back_unchanged() {
        let mut storage = MemoryStorage::default();
        let mut daily = Daily::default();
        daily.complete(GameId::Klondike, Day(5));

        daily.save(&mut storage);

        assert_eq!(Daily::load(Some(&storage)), daily);
        assert_eq!(Daily::load(None), Daily::default());
    }
}
