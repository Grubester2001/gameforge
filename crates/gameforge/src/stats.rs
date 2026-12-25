//! Win, loss and draw records for every game, kept between sessions.

use std::collections::BTreeMap;

use gameforge_core::GameId;
use serde::{Deserialize, Serialize};

/// Key under which the records are saved in eframe's storage.
const STORAGE_KEY: &str = "stats";

/// How a finished game (or hand, in games played hand by hand) went for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The player won or solved it.
    Won,
    /// The player lost.
    Lost,
    /// Nobody won, or the win was shared.
    Drawn,
}

impl Outcome {
    /// The outcome of a net result: ahead wins, behind loses, level draws.
    #[must_use]
    pub fn from_balance(balance: i32) -> Self {
        match balance.cmp(&0) {
            std::cmp::Ordering::Greater => Self::Won,
            std::cmp::Ordering::Less => Self::Lost,
            std::cmp::Ordering::Equal => Self::Drawn,
        }
    }

    /// The outcome for seat 0 (the player) given the seats sharing the best score.
    #[must_use]
    pub fn from_leaders(leaders: &[usize]) -> Self {
        match leaders {
            [0] => Self::Won,
            _ if leaders.contains(&0) => Self::Drawn,
            _ => Self::Lost,
        }
    }
}

/// How many of the latest results a record keeps for its trend chart, as a byte.
const RECENT_COUNT: u8 = 30;
/// How many of the latest results a record keeps for its trend chart.
pub const RECENT: usize = RECENT_COUNT as usize;

/// The latest [`RECENT`] results, packed into bits so a record stays small and `Copy`
/// (copied like a number, with no heap memory). Bit 0 is the newest result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Recent {
    /// Bit set: that result was a win.
    won: u32,
    /// Bit set: that result was a draw. A result in neither mask was a loss.
    drawn: u32,
    /// Results kept, up to [`RECENT`].
    len: u8,
}

impl Recent {
    /// Keep `outcome` as the newest result, forgetting the oldest past [`RECENT`].
    fn push(&mut self, outcome: Outcome) {
        let keep = (1_u32 << RECENT) - 1;
        self.won = (self.won << 1 | u32::from(outcome == Outcome::Won)) & keep;
        self.drawn = (self.drawn << 1 | u32::from(outcome == Outcome::Drawn)) & keep;
        self.len = (self.len + 1).min(RECENT_COUNT);
    }

    /// The kept results, oldest first.
    fn iter(self) -> impl Iterator<Item = Outcome> + Clone {
        (0..self.len).rev().map(move |age| {
            if self.won >> age & 1 == 1 {
                Outcome::Won
            } else if self.drawn >> age & 1 == 1 {
                Outcome::Drawn
            } else {
                Outcome::Lost
            }
        })
    }
}

/// One game's record.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    won: u32,
    lost: u32,
    drawn: u32,
    /// Wins in a row, up to the latest result.
    streak: u32,
    best_streak: u32,
    /// The latest results, for the trend chart. Records saved before it start empty.
    recent: Recent,
    /// Tournaments won. Records saved before tournaments start at 0.
    tournaments: u32,
}

impl Record {
    /// Count one more result.
    pub fn add(&mut self, outcome: Outcome) {
        self.recent.push(outcome);
        match outcome {
            Outcome::Won => {
                self.won += 1;
                self.streak += 1;
                self.best_streak = self.best_streak.max(self.streak);
            }
            Outcome::Lost => {
                self.lost += 1;
                self.streak = 0;
            }
            Outcome::Drawn => {
                self.drawn += 1;
                self.streak = 0;
            }
        }
    }

    /// Games finished.
    #[must_use]
    pub const fn played(&self) -> u32 {
        self.won + self.lost + self.drawn
    }

    /// Games won.
    #[must_use]
    pub const fn won(&self) -> u32 {
        self.won
    }

    /// Games lost.
    #[must_use]
    pub const fn lost(&self) -> u32 {
        self.lost
    }

    /// Games drawn.
    #[must_use]
    pub const fn drawn(&self) -> u32 {
        self.drawn
    }

    /// Wins in a row up to the latest result.
    #[must_use]
    pub const fn streak(&self) -> u32 {
        self.streak
    }

    /// The longest run of wins.
    #[must_use]
    pub const fn best_streak(&self) -> u32 {
        self.best_streak
    }

    /// Tournaments won.
    #[must_use]
    pub const fn tournaments(&self) -> u32 {
        self.tournaments
    }

    /// The latest results (up to [`RECENT`]), oldest first.
    pub fn recent(&self) -> impl Iterator<Item = Outcome> + Clone {
        self.recent.iter()
    }

    /// Share of finished games won, from 0 to 1, or `None` before any are finished.
    #[must_use]
    pub fn win_rate(&self) -> Option<f64> {
        (self.played() > 0).then(|| f64::from(self.won) / f64::from(self.played()))
    }
}

/// Records for every game played, saved between sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    /// Records by game, keyed by the game's identifier name (such as "Chess") so saved
    /// files stay readable and survive games being added.
    records: BTreeMap<String, Record>,
}

/// The saved key for `id`, such as "Chess", shared by everything saved per game.
pub(crate) fn key(id: GameId) -> String {
    format!("{id:?}")
}

impl Stats {
    /// Read saved records, starting empty when none are saved or they are unreadable.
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

    /// Write the records to persistent storage.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, self);
    }

    /// Count a result for game `id`.
    pub fn record(&mut self, id: GameId, outcome: Outcome) {
        self.records.entry(key(id)).or_default().add(outcome);
    }

    /// Count a tournament won in game `id`. Its final game is counted by [`Self::record`].
    pub fn record_tournament(&mut self, id: GameId) {
        self.records.entry(key(id)).or_default().tournaments += 1;
    }

    /// Game `id`'s record; empty if it has never been finished.
    #[must_use]
    pub fn get(&self, id: GameId) -> Record {
        self.records.get(&key(id)).copied().unwrap_or_default()
    }

    /// Forget game `id`'s record.
    pub fn reset(&mut self, id: GameId) {
        self.records.remove(&key(id));
    }

    /// Forget every record.
    pub fn reset_all(&mut self) {
        self.records.clear();
    }

    /// Whether no game has a record.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::MemoryStorage;

    #[test]
    fn records_count_results_and_streaks() {
        let mut record = Record::default();

        for outcome in [
            Outcome::Won,
            Outcome::Won,
            Outcome::Lost,
            Outcome::Won,
            Outcome::Drawn,
        ] {
            record.add(outcome);
        }

        assert_eq!(
            (record.played(), record.won(), record.lost(), record.drawn()),
            (5, 3, 1, 1)
        );
        assert_eq!((record.streak(), record.best_streak()), (0, 2));
        assert_eq!(record.win_rate(), Some(0.6));
        assert_eq!(Record::default().win_rate(), None);
    }

    #[test]
    fn tournaments_count_per_game_and_old_records_start_at_zero() {
        let mut stats = Stats::default();

        stats.record_tournament(GameId::Chess);
        stats.record_tournament(GameId::Chess);
        let old: Record = ron::from_str("(won: 2)").expect("an old record still loads");

        assert_eq!(stats.get(GameId::Chess).tournaments(), 2);
        assert_eq!(stats.get(GameId::Go).tournaments(), 0);
        assert_eq!((old.won(), old.tournaments()), (2, 0));
    }

    #[test]
    fn recent_results_keep_the_latest_thirty_oldest_first() {
        let mut record = Record::default();
        record.add(Outcome::Drawn);
        for _ in 0..RECENT {
            record.add(Outcome::Lost);
        }
        record.add(Outcome::Won);

        let recent: Vec<Outcome> = record.recent().collect();

        assert_eq!(recent.len(), RECENT);
        assert_eq!(
            recent.first(),
            Some(&Outcome::Lost),
            "the draw fell off the end"
        );
        assert_eq!(recent.last(), Some(&Outcome::Won));
        assert_eq!(Record::default().recent().count(), 0);
    }

    #[test]
    fn outcomes_from_balances_and_leaders() {
        assert_eq!(Outcome::from_balance(3), Outcome::Won);
        assert_eq!(Outcome::from_balance(-1), Outcome::Lost);
        assert_eq!(Outcome::from_balance(0), Outcome::Drawn);
        assert_eq!(Outcome::from_leaders(&[0]), Outcome::Won);
        assert_eq!(Outcome::from_leaders(&[2, 0]), Outcome::Drawn);
        assert_eq!(Outcome::from_leaders(&[1]), Outcome::Lost);
    }

    #[test]
    fn stats_save_load_and_reset() {
        let mut storage = MemoryStorage::default();
        let mut stats = Stats::default();
        stats.record(GameId::Chess, Outcome::Won);
        stats.record(GameId::Sudoku, Outcome::Won);

        stats.save(&mut storage);
        let mut loaded = Stats::load(Some(&storage));

        assert_eq!(loaded, stats);
        assert_eq!(loaded.get(GameId::Chess).won(), 1);
        loaded.reset(GameId::Chess);
        assert_eq!(loaded.get(GameId::Chess), Record::default());
        loaded.reset_all();
        assert!(loaded.is_empty());
        assert_eq!(Stats::load(None), Stats::default());
    }
}
