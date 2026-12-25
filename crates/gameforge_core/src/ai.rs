//! Computer opponents for two-player games: minimax search with alpha-beta pruning.
//!
//! A game implements [`SearchGame`]; [`best_move`] then searches its move tree. The moves
//! at the root are searched in parallel with rayon, one task per move, so the search uses
//! every CPU core.

use rand::Rng;
use rand::seq::IndexedRandom;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Score of a won position. Wins found sooner score higher (see [`best_move`]).
pub const WIN_SCORE: i32 = 1_000_000;

/// How strongly the computer plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum Difficulty {
    /// Often plays a random move; looks one move ahead otherwise.
    Easy,
    /// Searches a few moves ahead.
    #[default]
    Medium,
    /// Searches as deep as the game allows in reasonable time.
    Hard,
}

impl Difficulty {
    /// All levels, easiest first.
    pub const ALL: [Self; 3] = [Self::Easy, Self::Medium, Self::Hard];

    /// Display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Medium => "Medium",
            Self::Hard => "Hard",
        }
    }
}

/// A two-player, perfect-information game the search can explore.
///
/// `Send + Sync` let positions be shared with rayon worker threads; `Clone` lets each
/// search branch own its copy.
pub trait SearchGame: Clone + Send + Sync {
    /// One move, such as a square index. Small and `Copy`, like an integer.
    type Move: Copy + Send + Sync;

    /// Every legal move for the side to move; empty when the game is over.
    fn legal_moves(&self) -> Vec<Self::Move>;

    /// The moves the search explores, best first when the game can tell. The default is
    /// every legal move; a game with too many to search, such as Gomoku on its 225 points,
    /// returns the promising few instead. Never empty while [`Self::legal_moves`] is not.
    fn search_moves(&self) -> Vec<Self::Move> {
        self.legal_moves()
    }

    /// The position after `mv`.
    #[must_use]
    fn play(&self, mv: Self::Move) -> Self;

    /// Which player (0 or 1) moves next. Games with extra turns, such as Mancala, may
    /// return the same player twice in a row.
    fn side_to_move(&self) -> u8;

    /// `Some(score)` when the game is over, from the point of view of the side to move:
    /// `WIN_SCORE` for a win, `-WIN_SCORE` for a loss, 0 for a draw.
    fn terminal_score(&self) -> Option<i32>;

    /// Heuristic value of an unfinished position for the side to move; higher is better.
    fn evaluate(&self) -> i32;

    /// Search depth (or strength level) and random-move chance for the computer at each
    /// difficulty, the first two arguments of [`Self::choose_move`].
    fn ai_settings(difficulty: Difficulty) -> (u32, f64)
    where
        Self: Sized;

    /// Choose a move for the side to move, with the arguments of [`best_move`].
    ///
    /// The default runs [`best_move`]. A game whose move tree is too wide to search well,
    /// such as Dots and Boxes, overrides this with its own strategy and may read `depth`
    /// as a strength level instead. `where Self: Sized` is needed because the method is
    /// generic over the random number generator.
    fn choose_move<R: Rng + ?Sized>(
        &self,
        depth: u32,
        random_chance: f64,
        rng: &mut R,
    ) -> Option<Self::Move>
    where
        Self: Sized,
    {
        best_move(self, depth, random_chance, rng)
    }
}

/// Choose a move for the side to move from its [`SearchGame::search_moves`].
///
/// # Arguments
///
/// * `game` - The current position.
/// * `depth` - How many moves ahead to search (at least 1).
/// * `random_chance` - Probability (0.0 to 1.0) of playing a random searched move instead,
///   which makes easy opponents beatable.
/// * `rng` - Source of randomness for the random move and for breaking ties between moves
///   with equal scores.
///
/// # Returns
///
/// The chosen move, or `None` if there are no legal moves.
///
/// # Examples
///
/// ```
/// use gameforge_core::ai::{SearchGame, best_move};
/// use gameforge_core::tictactoe::TicTacToe;
/// use rand::{SeedableRng, rngs::StdRng};
///
/// // X has two in the top row; O must block at square 2.
/// let game = [0, 4, 1].into_iter().fold(TicTacToe::new(), |game, square| game.play(square));
/// let mut rng = StdRng::seed_from_u64(1);
/// assert_eq!(best_move(&game, 9, 0.0, &mut rng), Some(2));
/// ```
pub fn best_move<G: SearchGame, R: Rng + ?Sized>(
    game: &G,
    depth: u32,
    random_chance: f64,
    rng: &mut R,
) -> Option<G::Move> {
    let moves = game.search_moves();
    if moves.is_empty() {
        return None;
    }
    if random_chance > 0.0 && rand::RngExt::random_bool(rng, random_chance.clamp(0.0, 1.0)) {
        return moves.choose(rng).copied();
    }
    let side = game.side_to_move();
    // Score every root move on its own thread; `par_iter` is rayon's parallel iterator.
    let scored: Vec<(G::Move, i32)> = moves
        .par_iter()
        .map(|&mv| {
            let child = game.play(mv);
            let score = search(
                &child,
                depth.saturating_sub(1),
                -WIN_SCORE * 2,
                WIN_SCORE * 2,
            );
            let for_us = if child.side_to_move() == side {
                score
            } else {
                -score
            };
            (mv, for_us)
        })
        .collect();
    let best = scored.iter().map(|&(_, score)| score).max()?;
    let tied: Vec<G::Move> = scored
        .into_iter()
        .filter(|&(_, score)| score == best)
        .map(|(mv, _)| mv)
        .collect();
    tied.choose(rng).copied()
}

/// Alpha-beta minimax returning the score for the side to move in `game`.
///
/// `alpha` is the best score the side to move is already guaranteed elsewhere and `beta`
/// the most the opponent will allow; branches outside that window are skipped.
fn search<G: SearchGame>(game: &G, depth: u32, mut alpha: i32, beta: i32) -> i32 {
    if let Some(score) = game.terminal_score() {
        // Prefer quicker wins and slower losses: remaining depth adds to a win's score.
        let depth_bonus = i32::try_from(depth).unwrap_or(0);
        return score.signum() * (score.abs() + depth_bonus);
    }
    if depth == 0 {
        return game.evaluate();
    }
    let side = game.side_to_move();
    let mut best = -WIN_SCORE * 2;
    for mv in game.search_moves() {
        let child = game.play(mv);
        // When the same player moves again, the child's score is already ours.
        let score = if child.side_to_move() == side {
            search(&child, depth - 1, alpha, beta)
        } else {
            -search(&child, depth - 1, -beta, -alpha)
        };
        best = best.max(score);
        alpha = alpha.max(score);
        if alpha >= beta {
            break;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    /// Take-away game: remove 1 to 3 counters; whoever takes the last counter wins.
    /// The side to move loses exactly when the pile is a multiple of 4.
    #[derive(Debug, Clone, Copy)]
    struct Nim {
        pile: u32,
        side: u8,
    }

    impl SearchGame for Nim {
        type Move = u32;

        fn ai_settings(_difficulty: Difficulty) -> (u32, f64) {
            (12, 0.0)
        }

        fn legal_moves(&self) -> Vec<u32> {
            (1..=3).filter(|&take| take <= self.pile).collect()
        }

        fn play(&self, take: u32) -> Self {
            Self {
                pile: self.pile - take,
                side: 1 - self.side,
            }
        }

        fn side_to_move(&self) -> u8 {
            self.side
        }

        fn terminal_score(&self) -> Option<i32> {
            // The previous player took the last counter, so the side to move has lost.
            (self.pile == 0).then_some(-WIN_SCORE)
        }

        fn evaluate(&self) -> i32 {
            0
        }
    }

    #[test]
    fn finds_the_winning_move_in_take_away() {
        let mut rng = StdRng::seed_from_u64(3);
        for pile in [5, 6, 7, 9, 10, 11] {
            let game = Nim { pile, side: 0 };

            let take = best_move(&game, 12, 0.0, &mut rng).expect("moves exist");

            assert_eq!((pile - take) % 4, 0, "pile {pile}: took {take}");
        }
    }

    #[test]
    fn no_moves_means_no_best_move() {
        let game = Nim { pile: 0, side: 0 };

        assert_eq!(
            best_move(&game, 3, 0.0, &mut StdRng::seed_from_u64(0)),
            None
        );
    }

    #[test]
    fn full_randomness_still_returns_a_legal_move() {
        let game = Nim { pile: 2, side: 0 };
        let mut rng = StdRng::seed_from_u64(9);

        for _ in 0..20 {
            let take = best_move(&game, 1, 1.0, &mut rng).expect("moves exist");
            assert!((1..=2).contains(&take));
        }
    }
}
