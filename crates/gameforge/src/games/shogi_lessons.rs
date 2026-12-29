//! Shogi Lessons: the rules of shogi taught one move at a time on a real board.

use std::borrow::Cow;

use eframe::egui::{Sense, Ui};
use gameforge_core::shogi::{Move, SIZE, Shogi};
use serde::{Deserialize, Serialize};

use super::shogi_board::{
    COLUMNS, MAX_CELL, MovePicker, ShogiView, clicked, describe_cell, paint_board,
};
use super::tutor::Tutor;
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// The Shogi Lessons game as hosted by the launcher. The learner is Sente, at the bottom.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ShogiLessonsGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    tutor: Tutor<Shogi>,
    picker: MovePicker,
    layout: Option<GridLayout>,
}

impl ShogiLessonsGame {
    /// Open lesson `number`, or the first one if there is no such lesson.
    #[cfg(test)]
    fn numbered(number: usize) -> Self {
        Self {
            tutor: Tutor::numbered(number),
            ..Self::default()
        }
    }

    /// The lesson bar, the explanation and, while a move waits for it, the promotion
    /// choice.
    fn controls(&mut self, ui: &mut Ui) {
        if self.tutor.controls(ui) {
            self.picker.clear();
        }
        if let Some(mv) = self.picker.promotion_bar(ui) {
            self.tutor.try_move(mv);
        }
    }

    /// What the board shows now, with `targets` for the picked-up piece.
    fn view<'a>(&'a self, targets: &'a [Move]) -> ShogiView<'a> {
        let shogi = self.tutor.lesson().board();
        ShogiView {
            position: shogi.position(),
            last: shogi.moves().last().copied(),
            selected: self.picker.selected(),
            targets,
            hint: self.tutor.hint(),
            flipped: false,
            gliding: None,
        }
    }
}

impl Game for ShogiLessonsGame {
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
        let layout = GridLayout::fit(area, COLUMNS, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let mover = self.tutor.lesson().board().position().side_to_move();
        if let Some(target) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            .and_then(|cell| clicked(cell, false, mover))
        {
            let legal = self.tutor.lesson().legal_moves();
            // `Position` is `Copy`, so this copies it and frees `self` for the picker.
            let position = *self.tutor.lesson().board().position();
            if let Some(mv) = self.picker.click(&position, &legal, target) {
                self.tutor.try_move(mv);
            }
        }
        let targets = self.picker.targets(&self.tutor.lesson().legal_moves());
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
    use gameforge_core::lessons::{Lesson, Stage};
    use gameforge_core::shogi::{Kind, SENTE};

    use super::*;
    use crate::games::shogi_board::{hand_cell, square_cell};

    fn harness(game: ShogiLessonsGame) -> Harness<'static, ShogiLessonsGame> {
        // The builder draws a first frame before the kanji font can be installed (the
        // launcher installs it at startup), so it starts on the first lesson, whose text
        // has no kanji, and switches to `game` once the font is in.
        let mut harness = Harness::builder().with_size([900.0, 860.0]).build_ui_state(
            |ui, game: &mut ShogiLessonsGame| game.ui(ui),
            ShogiLessonsGame::default(),
        );
        crate::fonts::install(&harness.ctx);
        harness.run_steps(2);
        *harness.state_mut() = game;
        harness.run_steps(2);
        harness
    }

    fn click_cell(harness: &mut Harness<'_, ShogiLessonsGame>, (column, row): (usize, usize)) {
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

    /// Click the cells that play `mv`, choosing to promote when asked.
    fn play(harness: &mut Harness<'_, ShogiLessonsGame>, mv: Move) {
        match mv {
            Move::Step { from, to, promote } => {
                click_cell(harness, square_cell(from));
                click_cell(harness, square_cell(to));
                if harness.state().picker.promotion().is_some() {
                    let choice = if promote { "Promote" } else { "Don't promote" };
                    harness.get_by_label(choice).click();
                    harness.run_steps(2);
                }
            }
            Move::Drop { kind, to } => {
                click_cell(harness, hand_cell(SENTE, kind));
                click_cell(harness, square_cell(to));
            }
        }
    }

    #[test]
    fn the_first_lesson_explains_the_pawn_and_accepts_the_capture() {
        let mut harness = harness(ShogiLessonsGame::default());
        harness.get_by_label("The pawn");
        assert_eq!(
            harness.state().status(),
            "Capture the enemy pawn with your pawn"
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
    fn declining_the_promotion_is_taken_back() {
        let mut harness = harness(ShogiLessonsGame::numbered(8));

        play(
            &mut harness,
            Move::Step {
                from: 31,
                to: 22,
                promote: false,
            },
        );
        assert!(harness.state().status().starts_with("Not that move."));
        play(
            &mut harness,
            Move::Step {
                from: 31,
                to: 22,
                promote: true,
            },
        );

        assert_eq!(harness.state().tutor.lesson().stage(), Stage::Done);
    }

    #[test]
    fn a_piece_is_dropped_from_the_hand() {
        let mut harness = harness(ShogiLessonsGame::numbered(10));

        play(
            &mut harness,
            Move::Drop {
                kind: Kind::Gold,
                to: 40,
            },
        );

        let lesson = harness.state().tutor.lesson();
        assert_eq!(lesson.stage(), Stage::Done);
        assert_eq!(lesson.board().position().in_hand(SENTE, Kind::Gold), 0);
    }

    #[test]
    fn a_doubled_pawn_drop_is_refused() {
        let mut harness = harness(ShogiLessonsGame::numbered(11));

        // File 5 already has Sente's pawn, so the pawn cannot be dropped on 5e.
        click_cell(&mut harness, hand_cell(SENTE, Kind::Pawn));
        click_cell(&mut harness, square_cell(40));

        assert_eq!(harness.state().tutor.lesson().stage(), Stage::Trying);
        assert_eq!(harness.state().tutor.lesson().board().moves(), []);
    }

    #[test]
    fn showing_the_last_lesson_finishes_the_course() {
        let mut harness = harness(ShogiLessonsGame::numbered(Lesson::<Shogi>::count()));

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
    fn every_lesson_can_be_played_with_clicks() {
        for number in 1..=Lesson::<Shogi>::count() {
            let mut harness = harness(ShogiLessonsGame::numbered(number));
            let mv = harness
                .state()
                .tutor
                .lesson()
                .solution_move()
                .expect("a move");

            play(&mut harness, mv);

            assert_eq!(
                harness.state().tutor.lesson().stage(),
                Stage::Done,
                "lesson {number}"
            );
        }
    }
}
