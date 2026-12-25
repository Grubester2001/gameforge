//! Chess Puzzles: mate in two. Find the first move, see the computer's defense, then mate.

use std::borrow::Cow;

use eframe::egui::{Button, Sense, Ui};
use gameforge_core::chess::{BLACK, Move};
use gameforge_core::chess_puzzles::{Attempt, MatePuzzle, Stage};
use serde::{Deserialize, Serialize};

use super::chess_board::{BoardView, MovePicker, describe_cell, paint_board, square_at};
use super::{hint_button, hints_used};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Largest square, in points.
const MAX_CELL: f32 = 80.0;
/// Names of the sides, White first.
const SIDE_NAMES: [&str; 2] = ["White", "Black"];

/// What happened to the last move tried, for the status bar.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Feedback {
    /// The move does not force mate.
    Wrong,
    /// The key move was right, and the computer answered with this move (in notation).
    Defended(String),
}

/// The Chess Puzzles game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct ChessPuzzlesGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    puzzle: MatePuzzle,
    picker: MovePicker,
    /// Hints used on this puzzle.
    hints: u32,
    /// Whether the hint is on view. Not saved.
    #[serde(skip)]
    hinting: bool,
    #[serde(skip)]
    feedback: Option<Feedback>,
    layout: Option<GridLayout>,
}

impl ChessPuzzlesGame {
    /// Open the puzzle chosen by `seed` among all of them.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let count = u64::try_from(MatePuzzle::count()).unwrap_or(1).max(1);
        Self::numbered(usize::try_from(seed % count).unwrap_or_default() + 1)
    }

    /// Open puzzle `number`, or the first one if there is no such puzzle.
    fn numbered(number: usize) -> Self {
        let puzzle = MatePuzzle::new(number)
            .or_else(|_| MatePuzzle::new(1))
            .expect("the built-in puzzle list has a valid first puzzle");
        Self {
            cursor: KeyCursor::default(),
            puzzle,
            picker: MovePicker::default(),
            hints: 0,
            hinting: false,
            feedback: None,
            layout: None,
        }
    }

    /// Open the puzzle `step` places along, wrapping around the list.
    fn step(&mut self, step: isize) {
        let count = MatePuzzle::count();
        let index = (self.puzzle.number() - 1).cast_signed() + step;
        *self = Self::numbered(index.rem_euclid(count.cast_signed()).cast_unsigned() + 1);
    }

    /// The moves the solver may try now: none once the puzzle is over.
    fn legal(&self) -> Vec<Move> {
        if self.puzzle.is_over() {
            Vec::new()
        } else {
            self.puzzle.chess().position().legal_moves()
        }
    }

    /// Whether Black is at the bottom: when Black mates.
    fn flipped(&self) -> bool {
        self.puzzle.attacker() == BLACK
    }

    fn try_move(&mut self, mv: Move) {
        let san = |puzzle: &MatePuzzle| puzzle.chess().san_moves().last().cloned();
        self.hinting = false;
        self.feedback = match self.puzzle.try_move(mv) {
            Ok(Attempt::Wrong) => Some(Feedback::Wrong),
            Ok(Attempt::Defended(_)) => san(&self.puzzle).map(Feedback::Defended),
            Ok(Attempt::Mate) | Err(_) => None,
        };
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Previous").clicked() {
                self.step(-1);
            }
            ui.label(format!(
                "Puzzle {} of {}",
                self.puzzle.number(),
                MatePuzzle::count()
            ));
            if ui.button("Next").clicked() {
                self.step(1);
            }
            ui.separator();
            let open = !self.puzzle.is_over();
            if hint_button(
                ui,
                open && !self.hinting,
                "Frame the next move of the solution",
            ) {
                self.hinting = true;
                self.hints += 1;
            }
            if ui
                .add_enabled(open, Button::new("Show solution"))
                .on_hover_text("Play out the solution and give up this puzzle")
                .clicked()
            {
                self.puzzle.reveal();
                self.picker.clear();
                self.hinting = false;
                self.feedback = None;
            }
        });
        let legal = self.legal();
        if let Some(mv) = self.picker.promotion_bar(ui, &legal) {
            self.try_move(mv);
        }
        ui.separator();
    }

    /// What the board shows now, with `targets` for the picked-up piece.
    fn view<'a>(&'a self, targets: &'a [Move]) -> BoardView<'a> {
        let chess = self.puzzle.chess();
        BoardView {
            position: chess.position(),
            last: chess.moves().last().copied(),
            selected: self.picker.selected(),
            targets,
            hint: self.hinting.then(|| self.puzzle.solution_move()).flatten(),
            flipped: self.flipped(),
            gliding: None,
        }
    }
}

impl Game for ChessPuzzlesGame {
    fn outcome(&self) -> Option<Outcome> {
        match self.puzzle.stage() {
            Stage::Solved => Some(Outcome::Won),
            Stage::Revealed => Some(Outcome::Lost),
            Stage::Key | Stage::Finish => None,
        }
    }

    fn new_game(&mut self) {
        self.step(1);
    }

    fn status(&self) -> Cow<'_, str> {
        let side = SIDE_NAMES[usize::from(self.puzzle.attacker())];
        let hints = hints_used(self.hints);
        Cow::Owned(match (self.puzzle.stage(), &self.feedback) {
            (Stage::Solved, _) => format!("Checkmate! Puzzle solved{hints}"),
            (Stage::Revealed, _) => format!(
                "The solution: {}. Press Next for another puzzle",
                self.puzzle.chess().san_moves().join(" ")
            ),
            (_, Some(Feedback::Wrong)) => {
                "Not the solution: that move does not force mate. Try again".to_owned()
            }
            (Stage::Finish, Some(Feedback::Defended(reply))) => {
                format!("Right! The reply was {reply}. Now mate in one")
            }
            (Stage::Finish, None) => format!("{side} to play and mate in one"),
            (Stage::Key, _) => format!("{side} to play and mate in two"),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = GridLayout::fit(area, 8, 8, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let flipped = self.flipped();
        if let Some(square) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            .and_then(|(column, row)| square_at(column, row, flipped))
        {
            let legal = self.legal();
            // `Position` is `Copy`, so this copies it and frees `self` for the picker.
            let position = *self.puzzle.chess().position();
            if let Some(mv) = self.picker.click(&position, &legal, square) {
                self.try_move(mv);
            }
        }
        let legal = self.legal();
        let targets = self.picker.targets(&legal);
        let view = self.view(&targets);
        paint_board(ui, &layout, &view);
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                describe_cell(&view, index)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::chess::Move;

    use super::*;
    use crate::games::chess_board::cell_of;

    fn harness(game: ChessPuzzlesGame) -> Harness<'static, ChessPuzzlesGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 760.0])
            .build_ui_state(|ui, game: &mut ChessPuzzlesGame| game.ui(ui), game);
        harness.run_steps(2);
        harness
    }

    fn click_square(harness: &mut Harness<'_, ChessPuzzlesGame>, square: u8) {
        let (column, row) = cell_of(square, harness.state().flipped());
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(column, row)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    fn play(harness: &mut Harness<'_, ChessPuzzlesGame>, mv: Move) {
        click_square(harness, mv.from);
        click_square(harness, mv.to);
        if mv.promotion.is_some() {
            harness.get_by_label("Queen").click();
            harness.run_steps(2);
        }
    }

    #[test]
    fn playing_the_key_then_the_mate_solves_the_puzzle() {
        let mut harness = harness(ChessPuzzlesGame::numbered(1));

        let key = harness.state().puzzle.solution_move().expect("a key");
        play(&mut harness, key);
        assert!(harness.state().status().starts_with("Right!"));
        let mate = harness.state().puzzle.solution_move().expect("a mate");
        play(&mut harness, mate);

        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
        assert!(harness.state().status().starts_with("Checkmate!"));
    }

    #[test]
    fn a_wrong_move_is_explained_and_undone() {
        let game = ChessPuzzlesGame::numbered(4);
        let key = game.puzzle.solution_move().expect("a key");
        let wrong = game
            .legal()
            .into_iter()
            .find(|&mv| mv != key && mv.promotion.is_none())
            .expect("another move");
        let mut harness = harness(game);

        play(&mut harness, wrong);

        assert!(harness.state().status().starts_with("Not the solution"));
        assert_eq!(harness.state().puzzle.chess().moves(), []);
    }

    #[test]
    fn hint_frames_the_key_and_show_solution_gives_up() {
        let mut harness = harness(ChessPuzzlesGame::numbered(5));

        harness.get_by_label("Hint").click();
        harness.run_steps(2);
        let key = harness.state().puzzle.solution_move();
        assert_eq!(harness.state().view(&[]).hint, key);
        harness.get_by_label("Show solution").click();
        harness.run_steps(2);

        assert_eq!(harness.state().outcome(), Some(Outcome::Lost));
        assert!(harness.state().status().starts_with("The solution"));
    }

    #[test]
    fn next_and_previous_wrap_around_the_list() {
        let mut harness = harness(ChessPuzzlesGame::numbered(1));

        harness.get_by_label("Previous").click();
        harness.run_steps(2);
        assert_eq!(harness.state().puzzle.number(), MatePuzzle::count());
        harness.get_by_label("Next").click();
        harness.run_steps(2);

        assert_eq!(harness.state().puzzle.number(), 1);
    }
}
