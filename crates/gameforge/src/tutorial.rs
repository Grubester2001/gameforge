//! First-launch tutorials: the first time each game opens, a short welcome shows its goal
//! and points to the Help window. Which games have been opened is saved between sessions.

use std::collections::BTreeSet;

use eframe::egui::{self, Align2};
use gameforge_core::{GameId, GameInfo};
use serde::{Deserialize, Serialize};

use crate::stats::key;

/// Key under which the opened games are stored.
const STORAGE_KEY: &str = "tutorials";

/// The games whose tutorial has been shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tutorials {
    /// Saved keys of the games already opened, such as "Chess".
    seen: BTreeSet<String>,
}

impl Tutorials {
    /// Read the saved list, starting empty when none is saved or it is unreadable.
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

    /// Write the list to persistent storage.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, self);
    }

    /// Note that game `id` is opening, returning whether this is its first time (so its
    /// tutorial should show).
    pub fn first_visit(&mut self, id: GameId) -> bool {
        // `insert` returns false when the set already held the key.
        self.seen.insert(key(id))
    }

    /// Show every tutorial again the next time each game opens.
    pub fn reset(&mut self) {
        self.seen.clear();
    }

    /// Whether every tutorial would show again.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.seen.is_empty()
    }
}

/// What the player chose in a tutorial window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Open the Help window.
    Help,
    /// Close the tutorial and play.
    Play,
}

/// The welcome shown on a game's first launch: its goal, a pointer to Help, and the
/// keyboard basics. Returns the player's choice, if they made one this frame.
///
/// # Arguments
///
/// * `ctx` - The egui context to show the window in.
/// * `info` - The game being opened.
pub fn show(ctx: &egui::Context, info: &GameInfo) -> Option<Choice> {
    let mut choice = None;
    egui::Window::new(format!("Welcome to {}", info.name()))
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.strong("Goal");
            ui.label(info.help().goal());
            ui.add_space(8.0);
            ui.label(
                "Help, at the top of the screen, explains the rules, scoring and controls \
                 whenever you need them. Arrow keys and Enter also play every game.",
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Open Help").clicked() {
                    choice = Some(Choice::Help);
                }
                if ui.button("Start playing").clicked() {
                    choice = Some(Choice::Play);
                }
            });
        });
    choice
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::MemoryStorage;

    #[test]
    fn each_game_is_new_once_until_reset() {
        let mut tutorials = Tutorials::default();

        assert!(tutorials.first_visit(GameId::Chess));
        assert!(!tutorials.first_visit(GameId::Chess));
        assert!(tutorials.first_visit(GameId::Reversi));
        tutorials.reset();

        assert!(tutorials.is_empty());
        assert!(tutorials.first_visit(GameId::Chess));
    }

    #[test]
    fn seen_games_load_back_unchanged() {
        let mut storage = MemoryStorage::default();
        let mut tutorials = Tutorials::default();
        tutorials.first_visit(GameId::Hearts);

        tutorials.save(&mut storage);

        assert_eq!(Tutorials::load(Some(&storage)), tutorials);
        assert_eq!(Tutorials::load(None), Tutorials::default());
    }
}
