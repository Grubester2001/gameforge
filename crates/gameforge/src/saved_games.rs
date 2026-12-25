//! Games in progress, kept between visits and between sessions: leaving a game (or closing
//! the app) saves it, and opening that game again picks up where it was left.

use std::collections::BTreeMap;

use gameforge_core::GameId;
use serde::{Deserialize, Serialize};

use crate::game::{Game, restore_game};
use crate::stats::key;

/// Key under which the saved games are stored.
const STORAGE_KEY: &str = "saved_games";

/// The saved game of each game that has one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedGames {
    /// Each game's state as text, under its saved key, such as "Chess".
    games: BTreeMap<String, String>,
}

impl SavedGames {
    /// Read the saved games, starting empty when none are saved or they are unreadable.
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

    /// Write the saved games to persistent storage.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, self);
    }

    /// Keep `game` as game `id`'s saved game while it goes on, or forget the saved game
    /// once it is over or cannot be saved (a network game).
    ///
    /// # Arguments
    ///
    /// * `id` - Which game this is.
    /// * `game` - Its current state.
    pub fn keep(&mut self, id: GameId, game: &dyn Game) {
        match game.outcome().is_none().then(|| game.snapshot()).flatten() {
            Some(saved) => self.games.insert(key(id), saved),
            None => self.games.remove(&key(id)),
        };
    }

    /// Take game `id`'s saved game out, ready to play on.
    ///
    /// # Returns
    ///
    /// The saved game, or `None` when there is none or it no longer loads (a save from an
    /// older version, for one).
    pub fn resume(&mut self, id: GameId) -> Option<Box<dyn Game>> {
        restore_game(id, &self.games.remove(&key(id))?)
    }
}

#[cfg(test)]
mod tests {
    use gameforge_core::random_seed;

    use super::*;
    use crate::game::create_game;
    use crate::games::Opponent;
    use crate::games::tictactoe::TicTacToeGame;

    #[test]
    fn a_kept_game_resumes_once() {
        let mut saved = SavedGames::default();
        let game = create_game(GameId::Sudoku);

        saved.keep(GameId::Sudoku, game.as_ref());
        let resumed = saved.resume(GameId::Sudoku).expect("the kept game resumes");

        assert_eq!(resumed.snapshot(), game.snapshot());
        assert!(
            saved.resume(GameId::Sudoku).is_none(),
            "taken out once resumed"
        );
        assert!(
            saved.resume(GameId::Chess).is_none(),
            "nothing kept for Chess"
        );
    }

    #[test]
    fn a_network_game_is_not_kept() {
        let mut saved = SavedGames::default();
        saved.keep(GameId::TicTacToe, create_game(GameId::TicTacToe).as_ref());
        // Choosing LAN sets up the network game, still waiting to connect.
        let network = TicTacToeGame::new(random_seed(), Opponent::Lan);

        saved.keep(GameId::TicTacToe, &network);

        assert!(saved.resume(GameId::TicTacToe).is_none());
    }

    #[test]
    fn saved_games_survive_storage() {
        let mut saved = SavedGames::default();
        saved.keep(GameId::Klondike, create_game(GameId::Klondike).as_ref());

        let text = ron::to_string(&saved).expect("saved games serialize");
        let loaded: SavedGames = ron::from_str(&text).expect("and load back");

        assert_eq!(loaded, saved);
    }
}
