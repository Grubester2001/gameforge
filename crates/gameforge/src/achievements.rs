//! Achievements across games, earned from the saved stats and daily challenge results and
//! kept once earned (with the day they were earned), even if those records are reset.

use std::collections::BTreeMap;

use gameforge_core::{CATALOG, Category, GameId};
use serde::{Deserialize, Serialize};

use crate::daily::{self, Daily, Day};
use crate::stats::Stats;

/// Key under which earned achievements are stored.
const STORAGE_KEY: &str = "achievements";

/// What an achievement's test can look at.
#[derive(Debug, Clone, Copy)]
pub struct Progress<'a> {
    /// Every game's wins, losses and streaks.
    pub stats: &'a Stats,
    /// Daily challenge results.
    pub daily: &'a Daily,
    /// Today, for tests about the current day.
    pub today: Day,
}

impl Progress<'_> {
    /// Whether game `id` has been won at least once.
    fn has_won(&self, id: GameId) -> bool {
        self.stats.get(id).won() > 0
    }

    /// How many different games have been won.
    fn games_won(&self) -> usize {
        CATALOG
            .iter()
            .filter(|info| self.has_won(info.id()))
            .count()
    }

    /// Whether every game in `category` has been won.
    fn won_all_of(&self, category: Category) -> bool {
        category.games().all(|info| self.has_won(info.id()))
    }

    /// How many different games have had a tournament won.
    fn games_with_tournament_won(&self) -> usize {
        CATALOG
            .iter()
            .filter(|info| self.stats.get(info.id()).tournaments() > 0)
            .count()
    }

    /// The longest winning streak in any game.
    fn best_streak(&self) -> u32 {
        CATALOG
            .iter()
            .map(|info| self.stats.get(info.id()).best_streak())
            .max()
            .unwrap_or(0)
    }
}

/// One achievement: its saved key, name, how to earn it and the test that says so.
#[derive(Debug, Clone, Copy)]
pub struct Achievement {
    /// Saved key; never changes once released.
    pub key: &'static str,
    /// Display name.
    pub name: &'static str,
    /// How to earn it.
    pub description: &'static str,
    /// Whether `progress` earns it.
    earned: fn(&Progress<'_>) -> bool,
}

/// Every achievement, in the order the Achievements screen lists them.
pub const ALL: [Achievement; 13] = [
    Achievement {
        key: "first_win",
        name: "First win",
        description: "Win any game.",
        earned: |progress| progress.games_won() > 0,
    },
    Achievement {
        key: "well_rounded",
        name: "Well rounded",
        description: "Win a game in every category.",
        earned: |progress| {
            Category::ALL
                .into_iter()
                .all(|category| category.games().any(|info| progress.has_won(info.id())))
        },
    },
    Achievement {
        key: "collector",
        name: "Collector",
        description: "Win 10 different games.",
        earned: |progress| progress.games_won() >= 10,
    },
    Achievement {
        key: "completionist",
        name: "Completionist",
        description: "Win 25 different games.",
        earned: |progress| progress.games_won() >= 25,
    },
    Achievement {
        key: "card_shark",
        name: "Card shark",
        description: "Win every card game.",
        earned: |progress| progress.won_all_of(Category::Card),
    },
    Achievement {
        key: "board_master",
        name: "Board master",
        description: "Win every board game.",
        earned: |progress| progress.won_all_of(Category::Board),
    },
    Achievement {
        key: "on_a_roll",
        name: "On a roll",
        description: "Win 5 in a row of one game.",
        earned: |progress| progress.best_streak() >= 5,
    },
    Achievement {
        key: "unstoppable",
        name: "Unstoppable",
        description: "Win 10 in a row of one game.",
        earned: |progress| progress.best_streak() >= 10,
    },
    Achievement {
        key: "champion",
        name: "Champion",
        description: "Win a tournament.",
        earned: |progress| progress.games_with_tournament_won() > 0,
    },
    Achievement {
        key: "grand_champion",
        name: "Grand champion",
        description: "Win a tournament in 5 different games.",
        earned: |progress| progress.games_with_tournament_won() >= 5,
    },
    Achievement {
        key: "regular",
        name: "Regular",
        description: "Finish 100 games.",
        earned: |progress| {
            CATALOG
                .iter()
                .map(|info| progress.stats.get(info.id()).played())
                .sum::<u32>()
                >= 100
        },
    },
    Achievement {
        key: "daily_triple",
        name: "Daily triple",
        description: "Complete all three daily challenges on one day.",
        earned: |progress| {
            daily::GAMES
                .into_iter()
                .all(|id| progress.daily.get(id).done_on(progress.today))
        },
    },
    Achievement {
        key: "daily_habit",
        name: "Daily habit",
        description: "Complete a daily challenge 7 days in a row.",
        earned: |progress| {
            daily::GAMES
                .into_iter()
                .any(|id| progress.daily.get(id).best() >= 7)
        },
    },
];

/// The achievements earned so far, saved between sessions.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Achievements {
    /// The day each earned achievement was earned, by key.
    earned: BTreeMap<String, Day>,
}

impl Achievements {
    /// Read the earned achievements, starting with none when none are saved or they are
    /// unreadable.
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

    /// Write the earned achievements to persistent storage.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, self);
    }

    /// Earn every achievement that `progress` now qualifies for.
    ///
    /// # Returns
    ///
    /// The achievements earned by this call, to announce.
    pub fn update(&mut self, progress: &Progress<'_>) -> Vec<&'static Achievement> {
        let newly: Vec<&'static Achievement> = ALL
            .iter()
            .filter(|achievement| {
                !self.earned.contains_key(achievement.key) && (achievement.earned)(progress)
            })
            .collect();
        for achievement in &newly {
            self.earned
                .insert(achievement.key.to_owned(), progress.today);
        }
        newly
    }

    /// The day `achievement` was earned, or `None` while it is still locked.
    #[must_use]
    pub fn earned_on(&self, achievement: &Achievement) -> Option<Day> {
        self.earned.get(achievement.key).copied()
    }

    /// How many achievements are earned.
    #[must_use]
    pub fn count(&self) -> usize {
        self.earned.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::MemoryStorage;
    use crate::stats::Outcome;

    fn keys(earned: &[&Achievement]) -> Vec<&'static str> {
        earned.iter().map(|achievement| achievement.key).collect()
    }

    /// Progress over `stats` and `daily` on `today`. A function, not a closure, so each
    /// call borrows `stats` only for that call.
    fn progress<'a>(stats: &'a Stats, daily: &'a Daily, today: Day) -> Progress<'a> {
        Progress {
            stats,
            daily,
            today,
        }
    }

    #[test]
    fn tournaments_unlock_champion_then_grand_champion() {
        let mut stats = Stats::default();
        let daily = Daily::default();
        let mut achievements = Achievements::default();
        let today = Day::today();
        let games = [
            GameId::Chess,
            GameId::Go,
            GameId::Reversi,
            GameId::Checkers,
            GameId::Hex,
        ];
        for id in games {
            stats.record(id, Outcome::Won);
        }
        achievements.update(&progress(&stats, &daily, today));

        stats.record_tournament(GameId::Chess);
        stats.record_tournament(GameId::Chess);
        assert_eq!(
            keys(&achievements.update(&progress(&stats, &daily, today))),
            ["champion"]
        );
        for id in games {
            stats.record_tournament(id);
        }
        assert_eq!(
            keys(&achievements.update(&progress(&stats, &daily, today))),
            ["grand_champion"]
        );
    }

    #[test]
    fn keys_are_unique() {
        let mut keys: Vec<_> = ALL.iter().map(|achievement| achievement.key).collect();
        keys.sort_unstable();
        keys.dedup();

        assert_eq!(keys.len(), ALL.len());
    }

    #[test]
    fn a_first_win_is_earned_once_and_streaks_unlock_on_a_roll() {
        let mut stats = Stats::default();
        let daily = Daily::default();
        let mut achievements = Achievements::default();
        let today = Day::today();
        assert!(
            achievements
                .update(&progress(&stats, &daily, today))
                .is_empty()
        );

        stats.record(GameId::Chess, Outcome::Won);
        assert_eq!(
            keys(&achievements.update(&progress(&stats, &daily, today))),
            ["first_win"]
        );
        assert!(
            achievements
                .update(&progress(&stats, &daily, today))
                .is_empty()
        );
        for _ in 0..4 {
            stats.record(GameId::Chess, Outcome::Won);
        }

        assert_eq!(
            keys(&achievements.update(&progress(&stats, &daily, today))),
            ["on_a_roll"]
        );
        assert_eq!(achievements.earned_on(&ALL[0]), Some(today));
        assert_eq!(achievements.count(), 2);
    }

    #[test]
    fn all_three_dailies_on_one_day_earn_the_triple() {
        let stats = Stats::default();
        let mut daily = Daily::default();
        let mut achievements = Achievements::default();
        let today = Day::today();

        for id in daily::GAMES {
            daily.complete(id, today);
        }
        let earned = achievements.update(&Progress {
            stats: &stats,
            daily: &daily,
            today,
        });

        assert_eq!(keys(&earned), ["daily_triple"]);
    }

    #[test]
    fn earned_achievements_load_back_unchanged() {
        let mut storage = MemoryStorage::default();
        let mut stats = Stats::default();
        stats.record(GameId::Reversi, Outcome::Won);
        let mut achievements = Achievements::default();
        achievements.update(&Progress {
            stats: &stats,
            daily: &Daily::default(),
            today: Day::today(),
        });

        achievements.save(&mut storage);

        assert_eq!(Achievements::load(Some(&storage)), achievements);
        assert_eq!(Achievements::load(None), Achievements::default());
    }
}
