//! What Chess Lessons, Go Lessons and Shogi Lessons share: the lesson bar, the
//! explanation above the board, the status line and the result. Each game adds only its
//! own board.

use eframe::egui::{RichText, Ui};
use gameforge_core::lessons::{Course, Lesson, LessonError, Stage};
use serde::{Deserialize, Serialize};

use super::puzzle_bar::{PuzzleAction, puzzle_bar, stepped};
use crate::stats::Outcome;

/// What happened to the last move tried, for the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feedback {
    /// The move was allowed but did not do what the lesson asks.
    Missed,
    /// The rules forbid the move.
    Refused,
}

/// A course in progress: the current lesson and whether its hint is showing.
#[derive(Debug, Serialize, Deserialize)]
pub struct Tutor<C: Course> {
    lesson: Lesson<C>,
    /// Whether the hint is on view. Not saved.
    #[serde(skip)]
    hinting: bool,
    #[serde(skip)]
    feedback: Option<Feedback>,
}

impl<C: Course> Default for Tutor<C> {
    /// The first lesson of the course.
    fn default() -> Self {
        Self::numbered(1)
    }
}

impl<C: Course> Tutor<C> {
    /// Open lesson `number`, or the first one if there is no such lesson.
    #[must_use]
    pub fn numbered(number: usize) -> Self {
        let lesson = Lesson::new(number)
            .or_else(|_| Lesson::new(1))
            .expect("every course has a first lesson");
        Self {
            lesson,
            hinting: false,
            feedback: None,
        }
    }

    /// The lesson being played.
    #[must_use]
    pub const fn lesson(&self) -> &Lesson<C> {
        &self.lesson
    }

    /// Try `mv` and remember how it went for the status bar.
    pub fn try_move(&mut self, mv: C::Move) {
        self.hinting = false;
        self.feedback = match self.lesson.try_move(mv) {
            Ok(true) | Err(LessonError::Over | LessonError::NoSuchStep(_)) => None,
            Ok(false) => Some(Feedback::Missed),
            Err(LessonError::Illegal) => Some(Feedback::Refused),
        };
    }

    /// The move the hint frames, while the hint is on view.
    #[must_use]
    pub fn hint(&self) -> Option<C::Move> {
        self.hinting.then(|| self.lesson.solution_move()).flatten()
    }

    /// Show the lesson bar and the explanation.
    ///
    /// # Returns
    ///
    /// Whether the board changed under the player (another lesson, or the solution shown),
    /// so a half-made move should be dropped.
    pub fn controls(&mut self, ui: &mut Ui) -> bool {
        let numbers = (self.lesson.number(), Lesson::<C>::count());
        let open = !self.lesson.is_over();
        let changed = match puzzle_bar(ui, "Lesson", numbers, open, !self.hinting) {
            Some(PuzzleAction::Step(step)) => {
                *self = Self::numbered(stepped(numbers.0, numbers.1, step));
                true
            }
            Some(PuzzleAction::Hint) => {
                self.hinting = true;
                false
            }
            Some(PuzzleAction::Reveal) => {
                self.lesson.reveal();
                self.hinting = false;
                self.feedback = None;
                true
            }
            None => false,
        };
        let step = self.lesson.step();
        ui.label(RichText::new(step.title).heading());
        ui.label(step.text);
        ui.separator();
        changed
    }

    /// The status line: the task, why a move was refused, or why the right one works.
    #[must_use]
    pub fn status(&self) -> String {
        let step = self.lesson.step();
        let next = if self.lesson.is_last() {
            "You have finished every lesson"
        } else {
            "Press Next to go on"
        };
        match (self.lesson.stage(), self.feedback) {
            (Stage::Done | Stage::Shown, _) => format!("{} {next}", step.done),
            (Stage::Trying, Some(Feedback::Missed)) => format!("Not that move. {}", step.task),
            (Stage::Trying, Some(Feedback::Refused)) => {
                format!("The rules do not allow that move. {}", step.task)
            }
            (Stage::Trying, None) => step.task.to_owned(),
        }
    }

    /// A win once the last lesson is over; lessons cannot be lost.
    #[must_use]
    pub const fn outcome(&self) -> Option<Outcome> {
        if self.lesson.is_last() && self.lesson.is_over() {
            Some(Outcome::Won)
        } else {
            None
        }
    }
}
