//! Go Lessons: the rules of Go taught one stone at a time on a real board.

use std::borrow::Cow;

use eframe::egui::{Sense, Ui};
use gameforge_core::go::{Go, SIZE};
use serde::{Deserialize, Serialize};

use super::go_board::{GoView, MAX_CELL, describe_point, paint_board};
use super::tutor::Tutor;
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// The Go Lessons game as hosted by the launcher.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct GoLessonsGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    tutor: Tutor<Go>,
    layout: Option<GridLayout>,
}

impl GoLessonsGame {
    /// Open lesson `number`, or the first one if there is no such lesson.
    #[cfg(test)]
    fn numbered(number: usize) -> Self {
        Self {
            tutor: Tutor::numbered(number),
            ..Self::default()
        }
    }

    /// What the board shows now.
    fn view(&self) -> GoView<'_> {
        let lesson = self.tutor.lesson();
        GoView {
            board: lesson.board(),
            last: lesson.played(),
            hint: self.tutor.hint(),
            fading: (&[], None),
            area: None,
        }
    }
}

impl Game for GoLessonsGame {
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
        self.tutor.controls(ui);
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
            self.tutor.try_move(point);
        }
        let view = self.view();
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
    use gameforge_core::lessons::{Lesson, Stage};

    use super::*;

    fn harness(game: GoLessonsGame) -> Harness<'static, GoLessonsGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 860.0])
            .build_ui_state(|ui, game: &mut GoLessonsGame| game.ui(ui), game);
        harness.run_steps(2);
        harness
    }

    fn click_point(harness: &mut Harness<'_, GoLessonsGame>, point: u8) {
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
    fn capturing_the_stone_finishes_the_liberties_lesson() {
        let mut harness = harness(GoLessonsGame::numbered(2));
        harness.get_by_label("Liberties");

        let point = harness
            .state()
            .tutor
            .lesson()
            .solution_move()
            .expect("a move");
        click_point(&mut harness, point);

        assert_eq!(harness.state().tutor.lesson().stage(), Stage::Done);
        assert_eq!(harness.state().view().last, Some(point));
        assert!(harness.state().status().ends_with("Press Next to go on"));
    }

    #[test]
    fn a_stone_that_misses_is_taken_back() {
        let mut harness = harness(GoLessonsGame::numbered(2));

        click_point(&mut harness, 0);

        assert!(harness.state().status().starts_with("Not that move."));
        assert_eq!(harness.state().tutor.lesson().board().stone(0), None);
    }

    #[test]
    fn an_occupied_point_is_refused() {
        let mut harness = harness(GoLessonsGame::numbered(2));

        // The white stone of the liberties lesson, on the fifth row and column.
        click_point(&mut harness, 40);

        assert!(
            harness
                .state()
                .status()
                .starts_with("The rules do not allow")
        );
    }

    #[test]
    fn showing_the_last_lesson_finishes_the_course() {
        let mut harness = harness(GoLessonsGame::numbered(Lesson::<Go>::count()));

        harness.get_by_label("Show solution").click();
        harness.run_steps(2);

        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
        assert!(harness.state().view().last.is_some());
    }
}
