//! Kakuro board: size picker, the shared number-entry board, and the blocked squares
//! drawn dark with their across and down sums either side of a diagonal.

use std::borrow::Cow;

use eframe::egui::{Align2, Color32, FontId, Stroke, Ui, vec2};
use gameforge_core::kakuro::Kakuro;
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::entry_board::EntryBoard;
use crate::grid::GridLayout;
use crate::stats::Outcome;

const BLOCK_COLOR: Color32 = Color32::from_rgb(55, 58, 66);
const CLUE_COLOR: Color32 = Color32::from_rgb(235, 235, 240);
/// Clue color for a full run that repeats a digit or misses its sum.
const MISSED_COLOR: Color32 = Color32::from_rgb(255, 110, 100);

/// The Kakuro game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct KakuroGame {
    puzzle: Kakuro,
    board: EntryBoard,
}

impl KakuroGame {
    /// Start a `size` x `size` puzzle (clue row and column included) chosen by `seed`.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        Self {
            puzzle: Kakuro::new(size, seed),
            board: EntryBoard::default(),
        }
    }

    /// Fill the blocked squares, and write each run's sum in its clue square: across sums
    /// above the diagonal on the right, down sums below it on the left.
    fn paint_clues(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let grid = self.puzzle.grid();
        let size = grid.size();
        for index in (0..size * size).filter(|&index| grid.is_blocked(index)) {
            painter.rect_filled(
                layout.cell_rect(index % size, index / size),
                0.0,
                BLOCK_COLOR,
            );
        }
        let cell = layout.cell();
        let font = FontId::proportional(cell * 0.27);
        let diagonal = Stroke::new(1.0, CLUE_COLOR.gamma_multiply(0.5));
        for (index, run) in self.puzzle.runs().iter().enumerate() {
            let clue = run.clue_square(size);
            let rect = layout.cell_rect(clue % size, clue / size);
            painter.line_segment([rect.left_top(), rect.right_bottom()], diagonal);
            let color = match self.puzzle.run_status(index) {
                Some(false) => MISSED_COLOR,
                Some(true) | None => CLUE_COLOR,
            };
            let (spot, align) = if run.is_across() {
                (
                    rect.right_top() + vec2(-cell * 0.08, cell * 0.06),
                    Align2::RIGHT_TOP,
                )
            } else {
                (
                    rect.left_bottom() + vec2(cell * 0.08, -cell * 0.04),
                    Align2::LEFT_BOTTOM,
                )
            };
            painter.text(spot, align, run.sum().to_string(), font.clone(), color);
        }
    }
}

impl Game for KakuroGame {
    fn outcome(&self) -> Option<Outcome> {
        self.puzzle.grid().is_solved().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(self.puzzle.grid().size(), random_seed());
    }

    fn can_undo(&self) -> bool {
        self.puzzle.grid().can_undo()
    }

    fn undo(&mut self) {
        self.puzzle.grid_mut().undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let size = self.puzzle.grid().size() - 1;
        let name = format!("{size}x{size} Kakuro");
        Cow::Owned(self.board.status(self.puzzle.grid(), &name))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for size in Kakuro::SIZES {
                let selected = self.puzzle.grid().size() == size;
                // The clue row and column are not counted in the name.
                let label = format!("{0}x{0}", size - 1);
                if ui.selectable_label(selected, label).clicked() && !selected {
                    *self = Self::new(size, random_seed());
                }
            }
            ui.separator();
            self.board.hint_button(ui, self.puzzle.grid_mut());
        });
        let solved = self.puzzle.grid().is_solved();
        let layout = self.board.show(ui, self.puzzle.grid_mut(), solved);
        self.paint_clues(ui, &layout);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Key;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(size: usize) -> Harness<'static, KakuroGame> {
        let mut harness = Harness::builder().with_size([700.0, 760.0]).build_ui_state(
            |ui, game: &mut KakuroGame| game.ui(ui),
            KakuroGame::new(size, 4),
        );
        harness.run();
        harness
    }

    fn click_square(harness: &mut Harness<'_, KakuroGame>, index: usize) {
        let size = harness.state().puzzle.grid().size();
        let layout = harness.state().board.layout().expect("laid out");
        let pos = layout.cell_rect(index % size, index / size).center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn typing_fills_an_open_square_and_blocked_squares_refuse_digits() {
        let mut harness = harness(6);
        let open = (0..36)
            .find(|&index| {
                let grid = harness.state().puzzle.grid();
                !grid.is_blocked(index) && !grid.is_given(index)
            })
            .expect("open squares");

        click_square(&mut harness, open);
        harness.key_press(Key::Num9);
        harness.run();
        click_square(&mut harness, 0);
        harness.key_press(Key::Num9);
        harness.run();

        let grid = harness.state().puzzle.grid();
        assert_eq!(grid.value(open), Some(9), "digits go to 9 on any size");
        assert_eq!(grid.value(0), None);
    }

    #[test]
    fn size_picker_starts_a_new_puzzle_and_hints_solve_it() {
        let mut harness = harness(8);

        harness.get_by_label("5x5").click();
        harness.run();
        assert_eq!(harness.state().puzzle.grid().size(), 6);
        while !harness.state().puzzle.grid().is_solved() {
            harness.get_by_label("Hint").click();
            harness.run();
        }

        assert!(harness.state().status().contains("solved"));
    }
}
