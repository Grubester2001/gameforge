//! Interactive lessons for a first game: a short course of one-move steps on a real board.
//!
//! Each step sets up a position, explains one rule and asks for a move that uses it, such
//! as "castle" or "capture the white stone". A move that does not do what the step asks
//! is refused with the board unchanged; the right move is played and the step is done.
//! The same course logic serves every game (chess, Go and shogi) through the [`Course`]
//! trait.

pub mod chess;
pub mod go;
pub mod shogi;

use std::fmt::Debug;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// One step of a course.
///
/// `S` is how the position is written (a FEN string for chess, diagram rows for Go) and
/// `G` what the move must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step<S: 'static, G: 'static> {
    /// A short heading, such as "The rook".
    pub title: &'static str,
    /// The explanation of the rule.
    pub text: &'static str,
    /// What to do, in a few words, such as "Move the rook to a8".
    pub task: &'static str,
    /// The starting position.
    pub setup: S,
    /// What the move must do.
    pub goal: G,
    /// Said once the step is done.
    pub done: &'static str,
}

/// A game board that lessons can be played on.
///
/// A trait is like an abstract base class in Python: each board type supplies these
/// methods, and [`Lesson`] is written once against them.
pub trait Course: Sized {
    /// A move on this board.
    type Move: Copy + PartialEq + Debug + Serialize + DeserializeOwned;
    /// How a step's position is written.
    type Setup: 'static;
    /// What a step's move must do.
    type Goal: Copy + 'static;

    /// The steps of the course, in order.
    const STEPS: &'static [Step<Self::Setup, Self::Goal>];

    /// The board a step starts from.
    fn set_up(setup: &Self::Setup) -> Self;

    /// Every legal move for the side the learner plays.
    fn legal_moves(&self) -> Vec<Self::Move>;

    /// Whether the legal move `mv` does what `goal` asks.
    fn meets(&self, goal: Self::Goal, mv: Self::Move) -> bool;

    /// Play the legal move `mv`.
    fn play(&mut self, mv: Self::Move);
}

/// How far the learner has got with a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// Waiting for the move.
    Trying,
    /// The learner played the right move.
    Done,
    /// The move was shown instead.
    Shown,
}

/// Why a step could not be opened or a move tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum LessonError {
    /// Steps are numbered from 1 to [`Lesson::count`].
    #[error("there is no lesson number {0}")]
    NoSuchStep(usize),
    /// The move breaks the rules of the game.
    #[error("that move is not allowed")]
    Illegal,
    /// The step is already over.
    #[error("this lesson is over")]
    Over,
}

/// One step of a course in progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lesson<C: Course> {
    /// The step's number, from 1.
    number: usize,
    board: C,
    stage: Stage,
    /// The move that finished the step.
    played: Option<C::Move>,
    /// Moves tried that did not do what the step asks.
    wrong_tries: u32,
}

impl<C: Course> Lesson<C> {
    /// How many steps the course has.
    #[must_use]
    pub const fn count() -> usize {
        C::STEPS.len()
    }

    /// Open step `number`, counting from 1.
    ///
    /// # Errors
    ///
    /// Returns [`LessonError::NoSuchStep`] outside 1 to [`Self::count`].
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::chess::Chess;
    /// use gameforge_core::lessons::Lesson;
    ///
    /// let lesson = Lesson::<Chess>::new(1)?;
    /// assert_eq!(lesson.step().title, "The rook");
    /// # Ok::<(), gameforge_core::lessons::LessonError>(())
    /// ```
    pub fn new(number: usize) -> Result<Self, LessonError> {
        let step = number
            .checked_sub(1)
            .and_then(|index| C::STEPS.get(index))
            .ok_or(LessonError::NoSuchStep(number))?;
        Ok(Self {
            number,
            board: C::set_up(&step.setup),
            stage: Stage::Trying,
            played: None,
            wrong_tries: 0,
        })
    }

    /// The step's number, from 1.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.number
    }

    /// The step being played.
    #[must_use]
    pub fn step(&self) -> &'static Step<C::Setup, C::Goal> {
        // `new` checked the number, and it never changes.
        &C::STEPS[self.number - 1]
    }

    /// The board as it stands.
    #[must_use]
    pub const fn board(&self) -> &C {
        &self.board
    }

    /// How far the learner has got.
    #[must_use]
    pub const fn stage(&self) -> Stage {
        self.stage
    }

    /// The move that finished the step, once it is over.
    #[must_use]
    pub const fn played(&self) -> Option<C::Move> {
        self.played
    }

    /// Moves tried that did not do what the step asks.
    #[must_use]
    pub const fn wrong_tries(&self) -> u32 {
        self.wrong_tries
    }

    /// Whether the step is over, done or shown.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Done | Stage::Shown)
    }

    /// Whether this is the last step of the course.
    #[must_use]
    pub const fn is_last(&self) -> bool {
        self.number == Self::count()
    }

    /// The moves the learner may try now: none once the step is over.
    #[must_use]
    pub fn legal_moves(&self) -> Vec<C::Move> {
        if self.is_over() {
            Vec::new()
        } else {
            self.board.legal_moves()
        }
    }

    /// Try `mv`: it is played if it does what the step asks.
    ///
    /// # Returns
    ///
    /// Whether the move was right. A wrong move leaves the board unchanged.
    ///
    /// # Errors
    ///
    /// Returns [`LessonError::Over`] once the step is over and [`LessonError::Illegal`] for
    /// a move the rules forbid.
    pub fn try_move(&mut self, mv: C::Move) -> Result<bool, LessonError> {
        if self.is_over() {
            return Err(LessonError::Over);
        }
        if !self.board.legal_moves().contains(&mv) {
            return Err(LessonError::Illegal);
        }
        if !self.board.meets(self.step().goal, mv) {
            self.wrong_tries += 1;
            return Ok(false);
        }
        self.finish(mv, Stage::Done);
        Ok(true)
    }

    /// A move that does what the step asks.
    ///
    /// # Returns
    ///
    /// `None` once the step is over.
    #[must_use]
    pub fn solution_move(&self) -> Option<C::Move> {
        let goal = self.step().goal;
        self.legal_moves()
            .into_iter()
            .find(|&mv| self.board.meets(goal, mv))
    }

    /// Play the solution for the learner and mark the step shown.
    pub fn reveal(&mut self) {
        if let Some(mv) = self.solution_move() {
            self.finish(mv, Stage::Shown);
        }
    }

    /// Play `mv` and end the step at `stage`.
    fn finish(&mut self, mv: C::Move, stage: Stage) {
        self.board.play(mv);
        self.played = Some(mv);
        self.stage = stage;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A toy board for the course logic: pick a number from 0 to 9; the goal is an even one.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Numbers(Vec<u8>);

    impl Course for Numbers {
        type Move = u8;
        type Setup = ();
        type Goal = u8;

        const STEPS: &'static [Step<(), u8>] = &[
            Step {
                title: "Even",
                text: "Pick an even number.",
                task: "Pick an even number",
                setup: (),
                goal: 2,
                done: "Even.",
            },
            Step {
                title: "Threes",
                text: "Pick a multiple of three.",
                task: "Pick a multiple of three",
                setup: (),
                goal: 3,
                done: "Three.",
            },
        ];

        fn set_up((): &()) -> Self {
            Self(Vec::new())
        }

        fn legal_moves(&self) -> Vec<u8> {
            (1..10).collect()
        }

        fn meets(&self, goal: u8, mv: u8) -> bool {
            mv.is_multiple_of(goal)
        }

        fn play(&mut self, mv: u8) {
            self.0.push(mv);
        }
    }

    #[test]
    fn steps_are_numbered_from_one() {
        assert_eq!(Lesson::<Numbers>::count(), 2);
        assert!(Lesson::<Numbers>::new(2).is_ok_and(|lesson| lesson.is_last()));
        assert_eq!(Lesson::<Numbers>::new(0), Err(LessonError::NoSuchStep(0)));
        assert_eq!(Lesson::<Numbers>::new(3), Err(LessonError::NoSuchStep(3)));
    }

    #[test]
    fn a_wrong_move_is_counted_and_not_played() -> Result<(), LessonError> {
        let mut lesson = Lesson::<Numbers>::new(1)?;

        assert!(!lesson.try_move(3)?);

        assert_eq!(lesson.wrong_tries(), 1);
        assert_eq!(lesson.board().0, Vec::<u8>::new());
        assert_eq!(lesson.stage(), Stage::Trying);
        Ok(())
    }

    #[test]
    fn the_right_move_finishes_the_step() -> Result<(), LessonError> {
        let mut lesson = Lesson::<Numbers>::new(2)?;

        assert!(lesson.try_move(6)?);

        assert_eq!(lesson.stage(), Stage::Done);
        assert_eq!(lesson.board().0, [6]);
        assert_eq!(lesson.try_move(9), Err(LessonError::Over));
        assert_eq!(lesson.legal_moves(), Vec::<u8>::new());
        Ok(())
    }

    #[test]
    fn illegal_moves_are_refused() -> Result<(), LessonError> {
        let mut lesson = Lesson::<Numbers>::new(1)?;

        assert_eq!(lesson.try_move(12), Err(LessonError::Illegal));
        assert_eq!(lesson.wrong_tries(), 0);
        Ok(())
    }

    #[test]
    fn reveal_plays_the_first_right_move() -> Result<(), LessonError> {
        let mut lesson = Lesson::<Numbers>::new(2)?;

        assert_eq!(lesson.solution_move(), Some(3));
        lesson.reveal();

        assert_eq!(lesson.stage(), Stage::Shown);
        assert_eq!(lesson.board().0, [3]);
        assert_eq!(lesson.played(), Some(3));
        assert_eq!(lesson.solution_move(), None);
        Ok(())
    }
}
