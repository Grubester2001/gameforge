//! Reversi on bitboards.
//!
//! Each color is one `u64`, bit `row * 8 + column` (row 0 at the top). Legal moves for all
//! squares at once come from shifting the player's discs across runs of opposing discs in
//! each of the 8 directions, a few bit operations per direction.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Squares per side.
pub const SIZE: usize = 8;
/// The move that passes the turn when no placement is legal.
pub const PASS: u8 = 64;

/// Every square except column 0, and every square except column 7.
const NOT_FIRST_COLUMN: u64 = 0xfefe_fefe_fefe_fefe;
const NOT_LAST_COLUMN: u64 = 0x7f7f_7f7f_7f7f_7f7f;

/// Move one step in direction `direction` (0 to 7), dropping discs that would wrap
/// around the edge of the board.
const fn shift(board: u64, direction: usize) -> u64 {
    match direction {
        0 => (board << 1) & NOT_FIRST_COLUMN, // right
        1 => (board >> 1) & NOT_LAST_COLUMN,  // left
        2 => board << 8,                      // down
        3 => board >> 8,                      // up
        4 => (board << 9) & NOT_FIRST_COLUMN, // down-right
        5 => (board << 7) & NOT_LAST_COLUMN,  // down-left
        6 => (board >> 7) & NOT_FIRST_COLUMN, // up-right
        _ => (board >> 9) & NOT_LAST_COLUMN,  // up-left
    }
}

/// Every empty square where `own` may place a disc against `other`.
fn legal_mask(own: u64, other: u64) -> u64 {
    let empty = !(own | other);
    (0..8).fold(0, |moves, direction| {
        // Opposing discs reachable in a line from one of ours; a line holds at most 6.
        let mut line = shift(own, direction) & other;
        for _ in 0..5 {
            line |= shift(line, direction) & other;
        }
        moves | (shift(line, direction) & empty)
    })
}

/// The opposing discs flipped by placing at `square`.
fn flips(own: u64, other: u64, square: u8) -> u64 {
    let placed = 1u64 << square;
    (0..8).fold(0, |flipped, direction| {
        let mut line = 0;
        let mut cursor = shift(placed, direction);
        while cursor & other != 0 {
            line |= cursor;
            cursor = shift(cursor, direction);
        }
        if cursor & own != 0 {
            flipped | line
        } else {
            flipped
        }
    })
}

/// Square values for the evaluation: corners are great, the squares next to them poor.
const SQUARE_WEIGHTS: [i32; 64] = [
    100, -20, 10, 5, 5, 10, -20, 100, //
    -20, -50, -2, -2, -2, -2, -50, -20, //
    10, -2, 1, 1, 1, 1, -2, 10, //
    5, -2, 1, 0, 0, 1, -2, 5, //
    5, -2, 1, 0, 0, 1, -2, 5, //
    10, -2, 1, 1, 1, 1, -2, 10, //
    -20, -50, -2, -2, -2, -2, -50, -20, //
    100, -20, 10, 5, 5, 10, -20, 100,
];

/// Why a move was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The square does not flip any disc, is taken, or is off the board.
    #[error("square {0} is not a legal move")]
    Illegal(u8),
    /// Passing is only allowed with no legal placement.
    #[error("you can only pass when no move is possible")]
    CannotPass,
    /// Neither player can move.
    #[error("the game is over")]
    GameOver,
}

/// A Reversi position. Player 0 is Dark and moves first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reversi {
    discs: [u64; 2],
    to_move: u8,
}

impl Default for Reversi {
    fn default() -> Self {
        Self::new()
    }
}

impl Reversi {
    /// The starting position: four discs in the center.
    #[must_use]
    pub const fn new() -> Self {
        // Dark on d5 and e4, Light on d4 and e5 (rows counted from the top).
        let dark = (1 << (3 * 8 + 4)) | (1 << (4 * 8 + 3));
        let light = (1 << (3 * 8 + 3)) | (1 << (4 * 8 + 4));
        Self {
            discs: [dark, light],
            to_move: 0,
        }
    }

    /// The player (0 Dark, 1 Light) whose turn it is.
    #[must_use]
    pub const fn to_move(&self) -> u8 {
        self.to_move
    }

    /// The owner of square `square` (`row * 8 + column`), if any.
    #[must_use]
    pub fn disc(&self, square: u8) -> Option<u8> {
        let mask = 1u64.checked_shl(u32::from(square))?;
        (0..2).find(|&player| self.discs[usize::from(player)] & mask != 0)
    }

    /// Discs of each player.
    #[must_use]
    pub fn counts(&self) -> [u32; 2] {
        self.discs.map(u64::count_ones)
    }

    fn own_and_other(&self) -> (u64, u64) {
        let me = usize::from(self.to_move);
        (self.discs[me], self.discs[1 - me])
    }

    /// Squares where the player to move may place a disc, as a bitmask.
    #[must_use]
    pub fn legal_squares(&self) -> u64 {
        let (own, other) = self.own_and_other();
        legal_mask(own, other)
    }

    /// Whether the player to move has no placement but the opponent does.
    #[must_use]
    pub fn must_pass(&self) -> bool {
        let (own, other) = self.own_and_other();
        legal_mask(own, other) == 0 && legal_mask(other, own) != 0
    }

    /// Whether neither player can place a disc.
    #[must_use]
    pub fn is_over(&self) -> bool {
        let (own, other) = self.own_and_other();
        legal_mask(own, other) == 0 && legal_mask(other, own) == 0
    }

    /// The player with more discs once the game is over; `None` for a draw or while
    /// playing.
    #[must_use]
    pub fn winner(&self) -> Option<u8> {
        if !self.is_over() {
            return None;
        }
        let [dark, light] = self.counts();
        match dark.cmp(&light) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// Place a disc at `square`, or pass with [`PASS`].
    ///
    /// # Errors
    ///
    /// [`MoveError`] when the game is over, the square flips nothing, or the player tries
    /// to pass while a placement is available.
    pub fn play_move(&mut self, square: u8) -> Result<(), MoveError> {
        if self.is_over() {
            return Err(MoveError::GameOver);
        }
        let (own, other) = self.own_and_other();
        let legal = legal_mask(own, other);
        if square == PASS {
            if legal != 0 {
                return Err(MoveError::CannotPass);
            }
        } else {
            let placed = 1u64
                .checked_shl(u32::from(square))
                .filter(|&bit| legal & bit != 0)
                .ok_or(MoveError::Illegal(square))?;
            let flipped = flips(own, other, square);
            let me = usize::from(self.to_move);
            self.discs[me] |= placed | flipped;
            self.discs[1 - me] &= !flipped;
        }
        self.to_move = 1 - self.to_move;
        Ok(())
    }
}

impl SearchGame for Reversi {
    type Move = u8;

    /// Search depth and random-move chance for a computer at `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (2, 0.3),
            Difficulty::Medium => (5, 0.05),
            Difficulty::Hard => (8, 0.0),
        }
    }

    /// Corners first and the squares next to corners last, so alpha-beta prunes early.
    fn legal_moves(&self) -> Vec<u8> {
        if self.is_over() {
            return Vec::new();
        }
        let legal = self.legal_squares();
        if legal == 0 {
            return vec![PASS];
        }
        let mut moves: Vec<u8> = (0..64u8)
            .filter(|&square| legal & (1 << square) != 0)
            .collect();
        moves.sort_by_key(|&square| -SQUARE_WEIGHTS[usize::from(square)]);
        moves
    }

    fn play(&self, square: u8) -> Self {
        let mut next = *self;
        // The search only plays legal moves.
        let _ = next.play_move(square);
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move
    }

    fn terminal_score(&self) -> Option<i32> {
        if !self.is_over() {
            return None;
        }
        let counts = self.counts();
        let me = usize::from(self.to_move);
        Some(match counts[me].cmp(&counts[1 - me]) {
            std::cmp::Ordering::Greater => WIN_SCORE,
            std::cmp::Ordering::Less => -WIN_SCORE,
            std::cmp::Ordering::Equal => 0,
        })
    }

    /// Square weights plus mobility: having more moves than the opponent matters most
    /// in the middle game.
    fn evaluate(&self) -> i32 {
        let (own, other) = self.own_and_other();
        let weight = |board: u64| -> i32 {
            (0..64)
                .filter(|&square| board & (1 << square) != 0)
                .map(|square| SQUARE_WEIGHTS[square])
                .sum()
        };
        let mobility = |a: u64, b: u64| i32::try_from(legal_mask(a, b).count_ones()).unwrap_or(0);
        weight(own) - weight(other) + 5 * (mobility(own, other) - mobility(other, own))
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::ai::best_move;

    const fn square(row: u8, column: u8) -> u8 {
        row * 8 + column
    }

    #[test]
    fn opening_has_four_symmetric_moves() {
        let game = Reversi::new();
        let expected = [square(2, 3), square(3, 2), square(4, 5), square(5, 4)];

        let mut moves = game.legal_moves();
        moves.sort_unstable();

        assert_eq!(moves, expected);
        assert_eq!(game.counts(), [2, 2]);
    }

    /// Positions reachable in exactly `depth` moves.
    fn perft(game: &Reversi, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        game.legal_moves()
            .into_iter()
            .map(|mv| perft(&game.play(mv), depth - 1))
            .sum()
    }

    #[test]
    fn move_counts_match_the_published_perft_values() {
        let expected = [4, 12, 56, 244, 1396, 8200, 55092];
        for (depth, &count) in (1..).zip(&expected) {
            assert_eq!(perft(&Reversi::new(), depth), count, "depth {depth}");
        }
    }

    #[test]
    fn a_move_flips_the_sandwiched_disc() {
        let mut game = Reversi::new();

        game.play_move(square(2, 3)).expect("legal opening");

        assert_eq!(game.disc(square(3, 3)), Some(0));
        assert_eq!(game.counts(), [4, 1]);
        assert_eq!(game.to_move(), 1);
    }

    #[test]
    fn illegal_moves_and_early_passes_are_refused() {
        let mut game = Reversi::new();

        assert_eq!(game.play_move(0), Err(MoveError::Illegal(0)));
        assert_eq!(game.play_move(square(3, 3)), Err(MoveError::Illegal(27)));
        assert_eq!(game.play_move(PASS), Err(MoveError::CannotPass));
        assert_eq!(game.play_move(99), Err(MoveError::Illegal(99)));
    }

    #[test]
    fn shifts_never_wrap_around_the_edges() {
        let right_edge = 1u64 << 7;
        let left_edge = 1u64 << 8;

        assert_eq!(shift(right_edge, 0), 0);
        assert_eq!(shift(left_edge, 1), 0);
        assert_eq!(shift(right_edge, 4), 0);
        assert_eq!(shift(left_edge, 7), 0);
    }

    #[test]
    fn a_player_without_moves_passes() {
        // Dark owns a1 and b1 is Light's; Light has a disc it cannot use, and Dark can
        // capture b1 from c1. Light then has no disc to move with.
        let game = Reversi {
            discs: [1 << square(0, 0), 1 << square(0, 1)],
            to_move: 1,
        };

        assert!(game.must_pass());
        assert_eq!(game.legal_moves(), [PASS]);
        let passed = game.play(PASS);
        assert_eq!(passed.to_move(), 0);
        assert_eq!(passed.legal_moves(), [square(0, 2)]);
    }

    #[test]
    fn game_ends_when_neither_side_can_move() {
        let game = Reversi {
            discs: [0b111, 0],
            to_move: 1,
        };

        assert!(game.is_over());
        assert_eq!(game.winner(), Some(0));
        assert_eq!(game.terminal_score(), Some(-WIN_SCORE));
    }

    #[test]
    fn computer_takes_an_available_corner() {
        // Light can take the a1 corner by flipping b2 (Dark) toward c3 (Light).
        let game = Reversi {
            discs: [1 << square(1, 1) | 1 << square(4, 4), 1 << square(2, 2)],
            to_move: 1,
        };
        let mut rng = StdRng::seed_from_u64(2);

        assert_eq!(best_move(&game, 3, 0.0, &mut rng), Some(0));
    }

    #[test]
    fn random_games_keep_64_squares_or_fewer_and_end() {
        let mut rng = StdRng::seed_from_u64(9);
        for _ in 0..20 {
            let mut game = Reversi::new();
            let mut plies = 0;
            while let Some(mv) = best_move(&game, 1, 1.0, &mut rng) {
                game = game.play(mv);
                plies += 1;
                assert_eq!(game.discs[0] & game.discs[1], 0);
            }
            assert!(game.is_over());
            assert!(plies <= 120);
        }
    }
}
