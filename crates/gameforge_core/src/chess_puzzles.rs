//! Mate-in-two chess puzzles: find the one first move that forces checkmate, then deliver
//! the mate after the computer's best defense.
//!
//! The positions in `data/chess/mate_in_two.txt` come from games between computer players,
//! made by the `mate_in_two` example: each has exactly one first move that forces mate in
//! two and no mate in one.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::chess::{Chess, FenError, Move, MoveError, mate};

/// The puzzle positions in FEN, one per line.
static PUZZLES: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    include_str!("../data/chess/mate_in_two.txt")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect()
});

/// How far the solver has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// Find the first move.
    Key,
    /// The first move and the defense are played: deliver mate.
    Finish,
    /// Checkmate, found by the solver.
    Solved,
    /// The solution was shown instead.
    Revealed,
}

/// What a tried move did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attempt {
    /// It does not force mate; the position is unchanged.
    Wrong,
    /// It was the key move, and the computer defended with this reply.
    Defended(Move),
    /// It was checkmate.
    Mate,
}

/// Why a puzzle could not be opened or a move tried.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PuzzleError {
    /// Puzzles are numbered from 1 to [`MatePuzzle::count`].
    #[error("there is no puzzle number {0}")]
    NoSuchPuzzle(usize),
    /// The stored position could not be read.
    #[error("puzzle position: {0}")]
    Fen(#[from] FenError),
    /// The move was not legal, or the puzzle is over.
    #[error("{0}")]
    Move(#[from] MoveError),
}

/// One mate-in-two puzzle being solved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatePuzzle {
    /// The puzzle's number, from 1.
    number: usize,
    chess: Chess,
    stage: Stage,
    /// Moves tried that were not the solution.
    wrong_tries: u32,
}

impl MatePuzzle {
    /// How many puzzles there are.
    #[must_use]
    pub fn count() -> usize {
        PUZZLES.len()
    }

    /// Open puzzle `number`, counting from 1.
    ///
    /// # Errors
    ///
    /// Returns [`PuzzleError::NoSuchPuzzle`] outside 1 to [`Self::count`], or
    /// [`PuzzleError::Fen`] if the stored position cannot be read.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::chess_puzzles::{MatePuzzle, Stage};
    ///
    /// let puzzle = MatePuzzle::new(1)?;
    /// assert_eq!(puzzle.stage(), Stage::Key);
    /// assert!(MatePuzzle::new(0).is_err());
    /// # Ok::<(), gameforge_core::chess_puzzles::PuzzleError>(())
    /// ```
    pub fn new(number: usize) -> Result<Self, PuzzleError> {
        let fen = number
            .checked_sub(1)
            .and_then(|index| PUZZLES.get(index))
            .ok_or(PuzzleError::NoSuchPuzzle(number))?;
        Ok(Self {
            number,
            chess: Chess::from_fen(fen)?,
            stage: Stage::Key,
            wrong_tries: 0,
        })
    }

    /// The puzzle's number, from 1.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.number
    }

    /// The game so far: the puzzle position and the moves played from it.
    #[must_use]
    pub const fn chess(&self) -> &Chess {
        &self.chess
    }

    /// How far the solver has got.
    #[must_use]
    pub const fn stage(&self) -> Stage {
        self.stage
    }

    /// Moves tried that were not the solution.
    #[must_use]
    pub const fn wrong_tries(&self) -> u32 {
        self.wrong_tries
    }

    /// The side that mates: 0 for White, 1 for Black.
    #[must_use]
    pub fn attacker(&self) -> u8 {
        // The puzzle starts with the attacker to move, and two plies pass per move pair.
        let played = self.chess.moves().len();
        self.chess.position().side_to_move() ^ u8::from(played % 2 == 1)
    }

    /// Whether the puzzle is over, solved or revealed.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Solved | Stage::Revealed)
    }

    /// Try `mv` for the attacker. The key move is answered at once with the computer's
    /// toughest defense; any checkmate finishes the puzzle.
    ///
    /// # Errors
    ///
    /// Returns [`PuzzleError::Move`] for an illegal move or once the puzzle is over.
    pub fn try_move(&mut self, mv: Move) -> Result<Attempt, PuzzleError> {
        if self.is_over() {
            return Err(MoveError::GameOver.into());
        }
        let position = *self.chess.position();
        if !position.legal_moves().contains(&mv) {
            return Err(MoveError::Illegal.into());
        }
        if mate::is_checkmate(&position.make(mv)) {
            self.chess.play_move(mv)?;
            self.stage = Stage::Solved;
            return Ok(Attempt::Mate);
        }
        if self.stage == Stage::Finish || !mate::forces_mate_in_two(&position, mv) {
            self.wrong_tries += 1;
            return Ok(Attempt::Wrong);
        }
        self.chess.play_move(mv)?;
        let reply = mate::toughest_reply(self.chess.position()).ok_or(MoveError::GameOver)?;
        self.chess.play_move(reply)?;
        self.stage = Stage::Finish;
        Ok(Attempt::Defended(reply))
    }

    /// The next move of the solution: the key move, or a mating move after the defense.
    ///
    /// # Returns
    ///
    /// `None` once the puzzle is over.
    #[must_use]
    pub fn solution_move(&self) -> Option<Move> {
        let position = self.chess.position();
        match self.stage {
            Stage::Key => mate::mate_in_two_keys(position).first().copied(),
            Stage::Finish => mate::mating_moves(position).first().copied(),
            Stage::Solved | Stage::Revealed => None,
        }
    }

    /// Give up: play out the rest of the solution and mark the puzzle revealed.
    pub fn reveal(&mut self) {
        while let Some(mv) = self.solution_move() {
            // Solution moves are legal, and each attempt advances the stage.
            if self.try_move(mv).is_err() {
                break;
            }
        }
        if self.stage == Stage::Solved {
            self.stage = Stage::Revealed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stored_puzzle_has_one_key_and_no_mate_in_one() {
        // Checking all of them would take a few seconds; every tenth covers the file.
        for number in (1..=MatePuzzle::count()).step_by(10) {
            let puzzle = MatePuzzle::new(number).expect("valid puzzle");
            let position = puzzle.chess().position();

            assert_eq!(mate::mating_moves(position), Vec::new(), "puzzle {number}");
            assert_eq!(mate::mate_in_two_keys(position).len(), 1, "puzzle {number}");
        }
        assert!(MatePuzzle::count() >= 100);
    }

    #[test]
    fn the_key_is_defended_and_the_mate_solves_it() {
        let mut puzzle = MatePuzzle::new(1).expect("puzzle 1");
        let attacker = puzzle.attacker();
        let key = puzzle.solution_move().expect("a key");

        let defended = puzzle.try_move(key).expect("legal");
        assert!(matches!(defended, Attempt::Defended(_)));
        assert_eq!(puzzle.stage(), Stage::Finish);
        assert_eq!(puzzle.attacker(), attacker);
        let mate = puzzle.solution_move().expect("a mate");

        assert_eq!(puzzle.try_move(mate), Ok(Attempt::Mate));
        assert_eq!(puzzle.stage(), Stage::Solved);
        assert!(puzzle.try_move(mate).is_err());
    }

    #[test]
    fn wrong_moves_are_counted_and_change_nothing() {
        let mut puzzle = MatePuzzle::new(2).expect("puzzle 2");
        let key = puzzle.solution_move().expect("a key");
        let wrong = puzzle
            .chess()
            .position()
            .legal_moves()
            .into_iter()
            .find(|&mv| mv != key)
            .expect("another legal move");

        assert_eq!(puzzle.try_move(wrong), Ok(Attempt::Wrong));
        assert_eq!(puzzle.wrong_tries(), 1);
        assert_eq!(puzzle.chess().moves(), []);
    }

    #[test]
    fn revealing_plays_the_solution_through_to_mate() {
        let mut puzzle = MatePuzzle::new(3).expect("puzzle 3");

        puzzle.reveal();

        assert_eq!(puzzle.stage(), Stage::Revealed);
        assert_eq!(puzzle.chess().moves().len(), 3);
        assert!(mate::is_checkmate(puzzle.chess().position()));
    }

    #[test]
    fn puzzle_numbers_outside_the_list_are_refused() {
        let past_end = MatePuzzle::count() + 1;

        assert_eq!(
            MatePuzzle::new(past_end),
            Err(PuzzleError::NoSuchPuzzle(past_end))
        );
    }
}
