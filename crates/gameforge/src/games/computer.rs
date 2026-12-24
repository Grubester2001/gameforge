//! Computer opponents that think on a background thread, so the window keeps drawing
//! (and animating) while a deep search runs.

use std::thread::JoinHandle;

use gameforge_core::ai::{SearchGame, best_move};
use rand::SeedableRng;
use rand::rngs::StdRng;

/// A computer move being searched on its own thread.
///
/// Dropping it abandons the result; the thread finishes its search and exits on its own.
#[derive(Debug)]
pub struct Thinking<M> {
    handle: JoinHandle<Option<M>>,
}

impl<M: Send + 'static> Thinking<M> {
    /// Start searching `game` for its side to move.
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
            best_move(&game, depth, random_chance, &mut rng)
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
}
