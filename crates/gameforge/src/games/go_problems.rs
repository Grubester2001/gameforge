//! Go Problems: life and death. Black plays inside the shaded area to kill a White group
//! or to make a Black group live, and White defends.

use std::borrow::Cow;

use eframe::egui::{Sense, Ui};
use gameforge_core::go::{PASS, POINTS, SIZE, move_name};
use gameforge_core::go_problems::{Attempt, GoProblem, Goal, ProblemError, Stage};
use serde::{Deserialize, Serialize};

use super::go_board::{GoView, MAX_CELL, describe_point, paint_board};
use super::hints_used;
use super::puzzle_bar::{PuzzleAction, puzzle_bar, stepped};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// What happened to the last move tried, for the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Feedback {
    /// The move fails against White's best defense.
    Wrong,
    /// The move was right, and White answered with this point (or [`PASS`]).
    Answered(u8),
    /// The move was refused.
    Refused(ProblemError),
}

/// The Go Problems game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct GoProblemsGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    problem: GoProblem,
    /// Hints used on this problem.
    hints: u32,
    /// Whether the hint is on view. Not saved.
    #[serde(skip)]
    hinting: bool,
    #[serde(skip)]
    feedback: Option<Feedback>,
    layout: Option<GridLayout>,
}

impl GoProblemsGame {
    /// Open the problem chosen by `seed` among all of them.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let count = u64::try_from(GoProblem::count()).unwrap_or(1).max(1);
        Self::numbered(usize::try_from(seed % count).unwrap_or_default() + 1)
    }

    /// Open problem `number`, or the first one if there is no such problem.
    fn numbered(number: usize) -> Self {
        let problem = GoProblem::new(number)
            .or_else(|_| GoProblem::new(1))
            .expect("the built-in problem list has a first problem");
        Self {
            cursor: KeyCursor::default(),
            problem,
            hints: 0,
            hinting: false,
            feedback: None,
            layout: None,
        }
    }

    fn step(&mut self, step: isize) {
        *self = Self::numbered(stepped(self.problem.number(), GoProblem::count(), step));
    }

    fn try_move(&mut self, point: u8) {
        self.hinting = false;
        self.feedback = match self.problem.try_move(point) {
            Ok(Attempt::Wrong) => Some(Feedback::Wrong),
            Ok(Attempt::Answered(reply)) => Some(Feedback::Answered(reply)),
            Ok(Attempt::Solved) => None,
            Err(error) => Some(Feedback::Refused(error)),
        };
    }

    fn controls(&mut self, ui: &mut Ui) {
        let numbers = (self.problem.number(), GoProblem::count());
        match puzzle_bar(
            ui,
            "Problem",
            numbers,
            !self.problem.is_over(),
            !self.hinting,
        ) {
            Some(PuzzleAction::Step(step)) => self.step(step),
            Some(PuzzleAction::Hint) => {
                self.hinting = true;
                self.hints += 1;
            }
            Some(PuzzleAction::Reveal) => {
                self.problem.reveal();
                self.hinting = false;
                self.feedback = None;
            }
            None => {}
        }
        ui.separator();
    }

    /// The last stone played, for the dot on the board.
    fn last_stone(&self) -> Option<u8> {
        self.problem
            .moves()
            .iter()
            .rev()
            .copied()
            .find(|&mv| mv != PASS)
    }

    /// The task, such as "Black to play and kill the White group".
    fn task(&self) -> &'static str {
        match self.problem.goal() {
            Goal::Kill => "Black to play and kill the White group",
            Goal::Live => "Black to play and make the Black group live",
        }
    }
}

impl Game for GoProblemsGame {
    fn outcome(&self) -> Option<Outcome> {
        match self.problem.stage() {
            Stage::Solved => Some(Outcome::Won),
            Stage::Revealed => Some(Outcome::Lost),
            Stage::Playing => None,
        }
    }

    fn new_game(&mut self) {
        self.step(1);
    }

    fn status(&self) -> Cow<'_, str> {
        let moves = || {
            let names: Vec<String> = self
                .problem
                .moves()
                .iter()
                .map(|&mv| move_name(mv))
                .collect();
            names.join(" ")
        };
        let done = match self.problem.goal() {
            Goal::Kill => "the White group is captured",
            Goal::Live => "the Black group has two eyes and lives",
        };
        Cow::Owned(match (self.problem.stage(), self.feedback) {
            (Stage::Solved, _) => format!("Solved: {done}{}", hints_used(self.hints)),
            (Stage::Revealed, _) => {
                format!("The solution: {}. Press Next for another problem", moves())
            }
            (Stage::Playing, Some(Feedback::Wrong)) => {
                "Not correct: White defends against that. Try again".to_owned()
            }
            (Stage::Playing, Some(Feedback::Answered(PASS))) => {
                "Right! White passed. Keep going".to_owned()
            }
            (Stage::Playing, Some(Feedback::Answered(reply))) => {
                format!("Right! White answered at {}. Keep going", move_name(reply))
            }
            (Stage::Playing, Some(Feedback::Refused(error))) => format!("Not allowed: {error}"),
            (Stage::Playing, None) => format!("{}, playing inside the shaded area", self.task()),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = GridLayout::fit(area, SIZE, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            && let Ok(point) = u8::try_from(y * SIZE + x)
        {
            self.try_move(point);
        }
        let marked: [bool; POINTS] = std::array::from_fn(|point| self.problem.in_area(point));
        let view = GoView {
            board: self.problem.go(),
            last: self.last_stone(),
            hint: self.hinting.then(|| self.problem.solution_move()).flatten(),
            fading: (&[], None),
            area: Some(&marked),
        };
        paint_board(ui, &layout, &view);
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |point| {
                describe_point(&view, point)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(game: GoProblemsGame) -> Harness<'static, GoProblemsGame> {
        let mut harness = Harness::builder()
            .with_size([700.0, 700.0])
            .build_ui_state(|ui, game: &mut GoProblemsGame| game.ui(ui), game);
        harness.run_steps(2);
        harness
    }

    fn click_point(harness: &mut Harness<'_, GoProblemsGame>, point: u8) {
        let point = usize::from(point);
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(point % SIZE, point / SIZE)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn playing_the_vital_point_makes_the_group_live() {
        let mut harness = harness(GoProblemsGame::numbered(2));

        let vital = harness.state().problem.solution_move().expect("a solution");
        click_point(&mut harness, vital);

        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
        assert!(harness.state().status().starts_with("Solved"));
    }

    #[test]
    fn a_kill_is_answered_by_white_until_the_capture() {
        let mut harness = harness(GoProblemsGame::numbered(1));

        for _ in 0..POINTS {
            let Some(point) = harness.state().problem.solution_move() else {
                break;
            };
            click_point(&mut harness, point);
            if harness.state().outcome().is_none() {
                assert!(harness.state().status().starts_with("Right!"));
            }
        }

        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
    }

    #[test]
    fn wrong_and_outside_moves_are_explained() {
        let game = GoProblemsGame::numbered(3);
        let correct = game.problem.solution_move().expect("a solution");
        let wrong = (0..POINTS)
            .filter(|&point| game.problem.in_area(point))
            .filter_map(|point| u8::try_from(point).ok())
            .find(|&point| point != correct)
            .expect("another point");
        let mut harness = harness(game);

        click_point(&mut harness, wrong);
        assert!(harness.state().status().starts_with("Not correct"));
        click_point(&mut harness, 40);

        assert!(harness.state().status().starts_with("Not allowed"));
    }

    #[test]
    fn show_solution_gives_up_and_next_opens_another() {
        let mut harness = harness(GoProblemsGame::numbered(5));

        harness.get_by_label("Show solution").click();
        harness.run_steps(2);
        assert_eq!(harness.state().outcome(), Some(Outcome::Lost));
        harness.get_by_label("Next").click();
        harness.run_steps(2);

        assert_eq!(harness.state().problem.number(), 6);
        assert_eq!(harness.state().outcome(), None);
    }
}
