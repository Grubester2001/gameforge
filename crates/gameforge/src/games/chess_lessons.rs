//! Chess Lessons: the rules of chess taught one move at a time on a real board.

use std::borrow::Cow;

use eframe::egui::{Sense, Ui};
use gameforge_core::chess::{Chess, Move};
use serde::{Deserialize, Serialize};

use super::chess_board::{BoardView, MovePicker, describe_cell, paint_board, square_at};
use super::tutor::Tutor;
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Largest square, in points.
const MAX_CELL: f32 = 72.0;

/// The Chess Lessons game as hosted by the launcher.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ChessLessonsGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    tutor: Tutor<Chess>,
    picker: MovePicker,
    layout: Option<GridLayout>,
}

impl ChessLessonsGame {
    /// Open lesson `number`, or the first one if there is no such lesson.
    #[cfg(test)]
    fn numbered(number: usize) -> Self {
        Self {
            tutor: Tutor::numbered(number),
            ..Self::default()
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        if self.tutor.controls(ui) {
            self.picker.clear();
        }
        let legal = self.tutor.lesson().legal_moves();
        if let Some(mv) = self.picker.promotion_bar(ui, &legal) {
            self.tutor.try_move(mv);
        }
    }

    /// What the board shows now, with `targets` for the picked-up piece.
    fn view<'a>(&'a self, targets: &'a [Move]) -> BoardView<'a> {
        let chess = self.tutor.lesson().board();
        BoardView {
            position: chess.position(),
            last: chess.moves().last().copied(),
            selected: self.picker.selected(),
            targets,
            hint: self.tutor.hint(),
            flipped: false,
            gliding: None,
        }
    }
}

impl Game for ChessLessonsGame {
    fn outcome(&self) -> Option<Outcome> {
        self.tutor.outcome()
    }

    fn new_game(&mut self) {
        *self = Self::default();
    }

    fn status(&self) -> Cow<'_, str> {
        Cow::Owned(self.tutor.status())
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = GridLayout::fit(area, 8, 8, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some(square) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            .and_then(|(column, row)| square_at(column, row, false))
        {
            let legal = self.tutor.lesson().legal_moves();
            // `Position` is `Copy`, so this copies it and frees `self` for the picker.
            let position = *self.tutor.lesson().board().position();
            if let Some(mv) = self.picker.click(&position, &legal, square) {
                self.tutor.try_move(mv);
            }
        }
        let legal = self.tutor.lesson().legal_moves();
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
    use gameforge_core::chess::square_name;
    use gameforge_core::lessons::{Lesson, Stage};

    use super::*;
    use crate::games::chess_board::cell_of;

    fn harness(game: ChessLessonsGame) -> Harness<'static, ChessLessonsGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 860.0])
            .build_ui_state(|ui, game: &mut ChessLessonsGame| game.ui(ui), game);
        harness.run_steps(2);
        harness
    }

    fn click_square(harness: &mut Harness<'_, ChessLessonsGame>, square: u8) {
        let (column, row) = cell_of(square, false);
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

    fn play(harness: &mut Harness<'_, ChessLessonsGame>, mv: Move) {
        click_square(harness, mv.from);
        click_square(harness, mv.to);
        if mv.promotion.is_some() {
            harness.get_by_label("Queen").click();
            harness.run_steps(2);
        }
    }

    #[test]
    fn the_first_lesson_explains_the_rook_and_accepts_the_right_move() {
        let mut harness = harness(ChessLessonsGame::default());
        harness.get_by_label("The rook");
        assert_eq!(
            harness.state().status(),
            "Slide the rook up to the far corner, a8"
        );

        let mv = harness
            .state()
            .tutor
            .lesson()
            .solution_move()
            .expect("a move");
        play(&mut harness, mv);

        assert_eq!(harness.state().tutor.lesson().stage(), Stage::Done);
        assert!(harness.state().status().ends_with("Press Next to go on"));
        assert_eq!(harness.state().outcome(), None);
    }

    #[test]
    fn a_move_that_misses_the_point_is_taken_back() {
        let game = ChessLessonsGame::numbered(1);
        let king_move = game
            .tutor
            .lesson()
            .legal_moves()
            .into_iter()
            .find(|mv| square_name(mv.from) == "e1")
            .expect("the king can move");
        let mut harness = harness(game);

        play(&mut harness, king_move);

        assert!(harness.state().status().starts_with("Not that move."));
        assert_eq!(harness.state().tutor.lesson().board().moves(), []);
    }

    #[test]
    fn promotion_asks_for_the_piece() {
        let mut harness = harness(ChessLessonsGame::numbered(8));

        let mv = harness
            .state()
            .tutor
            .lesson()
            .solution_move()
            .expect("a move");
        play(&mut harness, mv);

        assert_eq!(harness.state().tutor.lesson().stage(), Stage::Done);
    }

    #[test]
    fn showing_the_last_lesson_finishes_the_course() {
        let mut harness = harness(ChessLessonsGame::numbered(Lesson::<Chess>::count()));

        harness.get_by_label("Hint").click();
        harness.run_steps(2);
        assert!(harness.state().view(&[]).hint.is_some());
        harness.get_by_label("Show solution").click();
        harness.run_steps(2);

        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
        assert!(
            harness
                .state()
                .status()
                .ends_with("You have finished every lesson")
        );
    }

    #[test]
    fn next_moves_on_and_new_game_starts_over() {
        let mut harness = harness(ChessLessonsGame::default());

        harness.get_by_label("Next").click();
        harness.run_steps(2);
        assert_eq!(harness.state().tutor.lesson().number(), 2);
        harness.state_mut().new_game();

        assert_eq!(harness.state().tutor.lesson().number(), 1);
    }
}
