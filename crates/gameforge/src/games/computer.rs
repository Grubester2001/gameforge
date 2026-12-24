//! Turn management for two-player games: undo history, and computer opponents that
//! think on a background thread so the window keeps drawing (and animating) while a deep
//! search runs.

use std::thread::JoinHandle;

use gameforge_core::ai::{Difficulty, SearchGame};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use super::Opponent;
use crate::stats::Outcome;

/// A computer move being searched on its own thread.
///
/// Dropping it abandons the result; the thread finishes its search and exits on its own.
#[derive(Debug)]
pub struct Thinking<M> {
    handle: JoinHandle<Option<M>>,
}

impl<M: Send + 'static> Thinking<M> {
    /// Start choosing a move in `game` for its side to move.
    ///
    /// # Arguments
    ///
    /// * `game` - The position, moved to the search thread.
    /// * `(depth, random_chance)` - Search settings, as from a game's `ai_settings`.
    /// * `seed` - Seeds the random choices, so tests can repeat a game.
    pub fn start<G>(game: G, (depth, random_chance): (u32, f64), seed: u64) -> Self
    where
        // `'static` means the position owns all its data, so it can move to another
        // thread; `SearchGame` already requires `Send + Sync`.
        G: SearchGame<Move = M> + 'static,
    {
        let handle = std::thread::spawn(move || {
            let mut rng = StdRng::seed_from_u64(seed);
            game.choose_move(depth, random_chance, &mut rng)
        });
        Self { handle }
    }

    /// The search result if the thread is done, or the still-running search back.
    ///
    /// # Errors
    ///
    /// Returns `Err(self)` while the search is still running, so the caller can keep it.
    pub fn try_finish(self) -> Result<Option<M>, Self> {
        if self.handle.is_finished() {
            // A search that panicked counts as having no move.
            Ok(self.handle.join().ok().flatten())
        } else {
            Err(self)
        }
    }
}

/// Search settings (depth, random-move chance) for each difficulty, as a game's
/// `ai_settings` function provides them.
pub type AiSettings = fn(Difficulty) -> (u32, f64);

/// A game between the player and either the computer or a second player.
///
/// It holds the position, the positions before each human move (for undo), and the
/// computer's search while it runs. The computer, when there is one, plays side 1.
#[derive(Debug)]
pub struct Match<G: SearchGame> {
    position: G,
    history: Vec<G>,
    opponent: Opponent,
    rng: StdRng,
    thinking: Option<Thinking<G::Move>>,
    ai_settings: AiSettings,
}

/// The side the computer plays; the player always has side 0 and moves first.
const COMPUTER_SIDE: u8 = 1;

impl<G> Match<G>
where
    G: SearchGame + 'static,
    G::Move: PartialEq + 'static,
{
    /// Start from `position` against `opponent`.
    ///
    /// # Arguments
    ///
    /// * `position` - The starting position; side 0 moves first.
    /// * `opponent` - The computer at a difficulty, or a second player.
    /// * `seed` - Seeds the computer's random choices.
    /// * `ai_settings` - The game's search settings per difficulty.
    #[must_use]
    pub fn new(position: G, opponent: Opponent, seed: u64, ai_settings: AiSettings) -> Self {
        Self {
            position,
            history: Vec::new(),
            opponent,
            rng: StdRng::seed_from_u64(seed),
            thinking: None,
            ai_settings,
        }
    }

    /// The current position.
    #[must_use]
    pub fn position(&self) -> &G {
        &self.position
    }

    /// Who the player faces.
    #[must_use]
    pub fn opponent(&self) -> Opponent {
        self.opponent
    }

    /// Whether the computer is searching for its move.
    #[must_use]
    pub fn is_thinking(&self) -> bool {
        self.thinking.is_some()
    }

    /// Whether a person may move now: the game goes on, and it is not the computer's turn.
    #[must_use]
    pub fn awaiting_human(&self) -> bool {
        self.thinking.is_none()
            && !self.position.legal_moves().is_empty()
            && (self.opponent == Opponent::Human || self.position.side_to_move() != COMPUTER_SIDE)
    }

    /// Play `mv` for the person to move, then let the computer reply if it is its turn.
    ///
    /// # Returns
    ///
    /// Whether the move was played; `false` if it is not legal or not a person's turn.
    pub fn play_human(&mut self, mv: G::Move) -> bool {
        if !self.awaiting_human() || !self.position.legal_moves().contains(&mv) {
            return false;
        }
        self.history.push(self.position.clone());
        self.position = self.position.play(mv);
        self.start_computer();
        true
    }

    fn start_computer(&mut self) {
        if let Opponent::Computer(difficulty) = self.opponent
            && self.position.side_to_move() == COMPUTER_SIDE
            && !self.position.legal_moves().is_empty()
        {
            let settings = (self.ai_settings)(difficulty);
            let seed = self.rng.random();
            self.thinking = Some(Thinking::start(self.position.clone(), settings, seed));
        }
    }

    /// Play the computer's move if its search has finished.
    ///
    /// # Returns
    ///
    /// The move played, or `None` while it is still thinking (or not its turn).
    pub fn poll_computer(&mut self) -> Option<G::Move> {
        match self.thinking.take()?.try_finish() {
            Ok(Some(mv)) => {
                self.position = self.position.play(mv);
                // Games with extra turns may hand the computer another move.
                self.start_computer();
                Some(mv)
            }
            Ok(None) => None,
            Err(still_running) => {
                self.thinking = Some(still_running);
                None
            }
        }
    }

    /// How the game ended for the player, or `None` while it goes on or between two people.
    #[must_use]
    pub fn outcome(&self) -> Option<Outcome> {
        if self.opponent == Opponent::Human {
            return None;
        }
        let score = self.position.terminal_score()?;
        // The score is from the side to move; flip it when that is the computer.
        let for_player = if self.position.side_to_move() == COMPUTER_SIDE {
            -score
        } else {
            score
        };
        Some(Outcome::from_balance(for_player))
    }

    /// Whether there is a move to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Return to the position before the person's last move, dropping the computer's
    /// reply to it (or its search).
    pub fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.position = previous;
            self.thinking = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use gameforge_core::tictactoe::TicTacToe;

    use super::*;

    #[test]
    fn finishes_with_the_search_result() {
        // X has two in the top row; the computer (O) must block at square 2.
        let game = [0, 4, 1]
            .into_iter()
            .fold(TicTacToe::new(), |game, square| game.play(square));
        let mut thinking = Thinking::start(game, (9, 0.0), 1);

        let reply = loop {
            match thinking.try_finish() {
                Ok(reply) => break reply,
                Err(still_running) => {
                    thinking = still_running;
                    std::thread::yield_now();
                }
            }
        };

        assert_eq!(reply, Some(2));
    }

    /// Poll until the computer has moved.
    fn wait_for_reply<G>(game: &mut Match<G>) -> G::Move
    where
        G: SearchGame + 'static,
        G::Move: PartialEq + 'static,
    {
        loop {
            if let Some(mv) = game.poll_computer() {
                return mv;
            }
            assert!(game.is_thinking(), "the computer stopped without a move");
            std::thread::yield_now();
        }
    }

    #[test]
    fn computer_replies_to_the_player_and_undo_drops_both() {
        let mut game = Match::new(
            TicTacToe::new(),
            Opponent::Computer(Difficulty::Hard),
            1,
            TicTacToe::ai_settings,
        );

        assert!(game.play_human(4));
        assert!(!game.awaiting_human());
        let reply = wait_for_reply(&mut game);

        assert_ne!(reply, 4);
        assert!(game.awaiting_human());
        game.undo();
        assert_eq!(*game.position(), TicTacToe::new());
        assert!(!game.can_undo());
    }

    #[test]
    fn illegal_moves_and_wrong_turns_are_refused() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Human, 1, TicTacToe::ai_settings);

        assert!(game.play_human(0));
        assert!(!game.play_human(0), "square taken");
        assert!(game.play_human(1), "a second person plays side 1");
        assert!(!game.is_thinking());
    }

    #[test]
    fn outcomes_are_from_the_players_side_and_only_against_the_computer() {
        let finished = |moves: &[usize], opponent| {
            let position = moves
                .iter()
                .fold(TicTacToe::new(), |game, &square| game.play(square));
            Match::new(position, opponent, 1, TicTacToe::ai_settings).outcome()
        };
        let computer = Opponent::Computer(Difficulty::Easy);

        assert_eq!(finished(&[0, 3, 1, 4, 2], computer), Some(Outcome::Won));
        assert_eq!(finished(&[3, 0, 4, 1, 8, 2], computer), Some(Outcome::Lost));
        assert_eq!(
            finished(&[0, 1, 2, 4, 3, 5, 7, 6, 8], computer),
            Some(Outcome::Drawn)
        );
        assert_eq!(finished(&[0, 3, 1, 4, 2], Opponent::Human), None);
        assert_eq!(finished(&[0, 3], computer), None);
    }
}
