//! Tic-Tac-Toe rules and the computer opponent's search settings.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// A player's mark. X always moves first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mark {
    /// First player.
    X,
    /// Second player.
    O,
}

impl Mark {
    /// The other player's mark.
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::X => Self::O,
            Self::O => Self::X,
        }
    }

    /// "X" or "O".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::O => "O",
        }
    }
}

/// Why a move was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// Squares are numbered 0 to 8.
    #[error("square {0} is not on the board")]
    OffBoard(usize),
    /// The square already holds a mark.
    #[error("that square is taken")]
    Occupied,
    /// Someone has won or the board is full.
    #[error("the game is over")]
    GameOver,
}

/// The eight winning lines: rows, columns, then diagonals. Squares are numbered 0 to 8,
/// left to right and top to bottom.
pub const LINES: [[usize; 3]; 8] = [
    [0, 1, 2],
    [3, 4, 5],
    [6, 7, 8],
    [0, 3, 6],
    [1, 4, 7],
    [2, 5, 8],
    [0, 4, 8],
    [2, 4, 6],
];

/// A Tic-Tac-Toe position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct TicTacToe {
    squares: [Option<Mark>; 9],
}

impl TicTacToe {
    /// An empty board with X to move.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The mark on each square, 0 to 8.
    #[must_use]
    pub const fn squares(&self) -> &[Option<Mark>; 9] {
        &self.squares
    }

    /// Whose turn it is.
    #[must_use]
    pub fn to_move(&self) -> Mark {
        // X moves first, so X is to move whenever both have made the same number of moves.
        if self.squares.iter().flatten().count().is_multiple_of(2) {
            Mark::X
        } else {
            Mark::O
        }
    }

    /// The winning line, if a player has three in a row.
    #[must_use]
    pub fn winning_line(&self) -> Option<[usize; 3]> {
        LINES.into_iter().find(|&[a, b, c]| {
            self.squares[a].is_some()
                && self.squares[a] == self.squares[b]
                && self.squares[b] == self.squares[c]
        })
    }

    /// The winner, if any.
    #[must_use]
    pub fn winner(&self) -> Option<Mark> {
        self.winning_line()
            .and_then(|[square, _, _]| self.squares[square])
    }

    /// Whether the game has ended in a win or a full board.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.winner().is_some() || self.squares.iter().all(Option::is_some)
    }

    /// Place the mark of the player to move on `square`.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError`] if the square is off the board or taken, or the game is over.
    pub fn place(&mut self, square: usize) -> Result<(), MoveError> {
        if self.is_over() {
            return Err(MoveError::GameOver);
        }
        let mark = self.to_move();
        let slot = self
            .squares
            .get_mut(square)
            .ok_or(MoveError::OffBoard(square))?;
        if slot.is_some() {
            return Err(MoveError::Occupied);
        }
        *slot = Some(mark);
        Ok(())
    }
}

impl SearchGame for TicTacToe {
    type Move = usize;

    /// Search depth and random-move chance for each difficulty.
    ///
    /// Hard searches all nine plies, so it never loses.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (2, 0.4),
            Difficulty::Medium => (3, 0.1),
            Difficulty::Hard => (9, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<usize> {
        if self.is_over() {
            return Vec::new();
        }
        (0..9)
            .filter(|&square| self.squares[square].is_none())
            .collect()
    }

    fn play(&self, square: usize) -> Self {
        let mut next = *self;
        // The search only plays moves from `legal_moves`, which are always accepted.
        let _ = next.place(square);
        next
    }

    fn side_to_move(&self) -> u8 {
        match self.to_move() {
            Mark::X => 0,
            Mark::O => 1,
        }
    }

    fn terminal_score(&self) -> Option<i32> {
        if self.winner().is_some() {
            // Whoever just moved made the line, so the side to move has lost.
            Some(-WIN_SCORE)
        } else if self.is_over() {
            Some(0)
        } else {
            None
        }
    }

    fn evaluate(&self) -> i32 {
        // Count lines still open for each side: a cheap measure of chances.
        let me = Some(self.to_move());
        let them = Some(self.to_move().other());
        LINES
            .iter()
            .map(|line| {
                let mine = line.iter().any(|&s| self.squares[s] == me);
                let theirs = line.iter().any(|&s| self.squares[s] == them);
                i32::from(mine && !theirs) - i32::from(theirs && !mine)
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::ai::best_move;

    fn position(squares: &[usize]) -> TicTacToe {
        let mut game = TicTacToe::new();
        for &square in squares {
            game.place(square).expect("legal test move");
        }
        game
    }

    #[test]
    fn players_alternate_and_rows_win() {
        let game = position(&[0, 3, 1, 4, 2]);

        assert_eq!(game.winner(), Some(Mark::X));
        assert_eq!(game.winning_line(), Some([0, 1, 2]));
        assert!(game.is_over());
    }

    #[test]
    fn illegal_moves_are_refused() {
        let mut game = position(&[4]);

        assert_eq!(game.place(4), Err(MoveError::Occupied));
        assert_eq!(game.place(9), Err(MoveError::OffBoard(9)));
        let mut won = position(&[0, 3, 1, 4, 2]);
        assert_eq!(won.place(8), Err(MoveError::GameOver));
    }

    #[test]
    fn full_board_without_a_line_is_a_draw() {
        let game = position(&[0, 1, 2, 4, 3, 5, 7, 6, 8]);

        assert!(game.is_over());
        assert_eq!(game.winner(), None);
        assert_eq!(game.terminal_score(), Some(0));
    }

    #[test]
    fn hard_ai_takes_a_win_and_blocks_a_loss() {
        let mut rng = StdRng::seed_from_u64(5);
        let (depth, chance) = TicTacToe::ai_settings(Difficulty::Hard);

        // X (to move) can win at 2.
        let win = position(&[0, 3, 1, 4]);
        // O (to move) must block X at 2.
        let block = position(&[0, 4, 1]);

        assert_eq!(best_move(&win, depth, chance, &mut rng), Some(2));
        assert_eq!(best_move(&block, depth, chance, &mut rng), Some(2));
    }

    #[test]
    fn hard_ai_never_loses_against_every_reply() {
        // Explore every sequence of moves by the opponent against the Hard AI (playing O).
        fn explore(game: TicTacToe, rng: &mut StdRng) {
            if game.is_over() {
                assert_ne!(game.winner(), Some(Mark::X), "AI lost: {game:?}");
                return;
            }
            for square in game.legal_moves() {
                let after_human = game.play(square);
                if after_human.is_over() {
                    assert_ne!(after_human.winner(), Some(Mark::X), "AI lost");
                    continue;
                }
                let reply = best_move(&after_human, 9, 0.0, rng).expect("moves left");
                explore(after_human.play(reply), rng);
            }
        }

        explore(TicTacToe::new(), &mut StdRng::seed_from_u64(1));
    }
}
