//! Math Sudoku board: size picker, the shared number-entry board, and cage outlines with
//! their target labels.

use std::borrow::Cow;

use eframe::egui::{Align2, Color32, FontId, Stroke, Ui, vec2};
use gameforge_core::math_sudoku::MathSudoku;
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::entry_board::EntryBoard;
use crate::grid::GridLayout;
use crate::stats::Outcome;

/// Label color for a full cage that misses its target.
const MISSED_COLOR: Color32 = Color32::from_rgb(229, 57, 53);

/// The Math Sudoku game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct MathSudokuGame {
    puzzle: MathSudoku,
    board: EntryBoard,
}

impl MathSudokuGame {
    /// Start a `size` x `size` puzzle chosen by `seed`.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        Self {
            puzzle: MathSudoku::new(size, seed),
            board: EntryBoard::default(),
        }
    }

    /// Draw heavy lines between squares of different cages, and each cage's label in
    /// its top-left square.
    fn paint_cages(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let ink = ui.visuals().text_color();
        let border = Stroke::new(2.5, ink);
        let size = self.puzzle.grid().size();
        for index in 0..size * size {
            let rect = layout.cell_rect(index % size, index / size);
            let cage = self.puzzle.cage_of(index);
            if index % size + 1 < size && self.puzzle.cage_of(index + 1) != cage {
                painter.line_segment([rect.right_top(), rect.right_bottom()], border);
            }
            if index / size + 1 < size && self.puzzle.cage_of(index + size) != cage {
                painter.line_segment([rect.left_bottom(), rect.right_bottom()], border);
            }
        }
        for (cage_index, cage) in self.puzzle.cages().iter().enumerate() {
            // Squares are indexed row by row, so the smallest is the top-left one.
            let Some(&first) = cage.squares().iter().min() else {
                continue;
            };
            let rect = layout.cell_rect(first % size, first / size);
            let color = match self.puzzle.cage_status(cage_index) {
                Some(false) => MISSED_COLOR,
                Some(true) | None => ink,
            };
            let corner = rect.left_top() + vec2(rect.width() * 0.06, rect.height() * 0.03);
            let font = FontId::proportional(rect.height() * 0.22);
            painter.text(corner, Align2::LEFT_TOP, cage.label(), font, color);
        }
    }
}

impl Game for MathSudokuGame {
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
        let size = self.puzzle.grid().size();
        let name = format!("{size}x{size} puzzle");
        Cow::Owned(self.board.status(self.puzzle.grid(), &name))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for size in MathSudoku::MIN_SIZE..=MathSudoku::MAX_SIZE {
                let selected = self.puzzle.grid().size() == size;
                if ui
                    .selectable_label(selected, format!("{size}x{size}"))
                    .clicked()
                    && !selected
                {
                    *self = Self::new(size, random_seed());
                }
            }
            ui.separator();
            self.board.hint_button(ui, self.puzzle.grid_mut());
        });
        let solved = self.puzzle.grid().is_solved();
        let layout = self.board.show(ui, self.puzzle.grid_mut(), solved);
        self.paint_cages(ui, &layout);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Key;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(size: usize) -> Harness<'static, MathSudokuGame> {
        let mut harness = Harness::builder().with_size([700.0, 700.0]).build_ui_state(
            |ui, game: &mut MathSudokuGame| game.ui(ui),
            MathSudokuGame::new(size, 4),
        );
        harness.run();
        harness
    }

    #[test]
    fn typing_fills_the_clicked_square() {
        let mut harness = harness(6);
        let index = (0..36)
            .find(|&index| !harness.state().puzzle.grid().is_given(index))
            .expect("a puzzle has open squares");
        let layout = harness.state().board.layout().expect("laid out");
        let pos = layout.cell_rect(index % 6, index / 6).center();

        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
        harness.key_press(Key::Num3);
        harness.run();

        assert_eq!(harness.state().puzzle.grid().value(index), Some(3));
    }

    #[test]
    fn digit_pad_matches_the_grid_size() {
        let harness = harness(4);

        assert!(harness.query_by_label("4").is_some());
        assert!(harness.query_by_label("5").is_none());
    }

    #[test]
    fn size_picker_starts_a_new_puzzle() {
        let mut harness = harness(6);

        harness.get_by_label("8x8").click();
        harness.run();

        assert_eq!(harness.state().puzzle.grid().size(), 8);
    }

    #[test]
    fn hints_solve_the_puzzle() {
        let mut harness = harness(4);

        while !harness.state().puzzle.grid().is_solved() {
            harness.get_by_label("Hint").click();
            harness.run();
        }

        assert!(harness.state().status().contains("solved"));
    }
}
