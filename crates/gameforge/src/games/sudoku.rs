//! Sudoku board: difficulty picker on top of the shared number-entry board.

use std::borrow::Cow;

use eframe::egui::Ui;
use gameforge_core::ai::Difficulty;
use gameforge_core::random_seed;
use gameforge_core::sudoku::{SQUARES, Sudoku};

use crate::game::Game;
use crate::games::entry_board::EntryBoard;

/// The Sudoku game as hosted by the launcher.
#[derive(Debug)]
pub struct SudokuGame {
    puzzle: Sudoku,
    board: EntryBoard,
}

impl SudokuGame {
    /// Start a puzzle of `difficulty`, chosen by `seed`.
    #[must_use]
    pub fn new(difficulty: Difficulty, seed: u64) -> Self {
        Self {
            puzzle: Sudoku::new(difficulty, seed),
            board: EntryBoard::default(),
        }
    }
}

impl Game for SudokuGame {
    fn new_game(&mut self) {
        *self = Self::new(self.puzzle.difficulty(), random_seed());
    }

    fn can_undo(&self) -> bool {
        self.puzzle.grid().can_undo()
    }

    fn undo(&mut self) {
        self.puzzle.grid_mut().undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let grid = self.puzzle.grid();
        let difficulty = self.puzzle.difficulty().name();
        Cow::Owned(if grid.is_solved() {
            format!("{difficulty} puzzle solved!")
        } else {
            format!(
                "{difficulty}: {} of {SQUARES} squares filled",
                grid.filled()
            )
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for difficulty in Difficulty::ALL {
                let selected = self.puzzle.difficulty() == difficulty;
                if ui.selectable_label(selected, difficulty.name()).clicked() && !selected {
                    *self = Self::new(difficulty, random_seed());
                }
            }
        });
        let solved = self.puzzle.grid().is_solved();
        self.board.show(ui, self.puzzle.grid_mut(), solved);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, Modifiers};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness() -> Harness<'static, SudokuGame> {
        let mut harness = Harness::builder().with_size([700.0, 700.0]).build_ui_state(
            |ui, game: &mut SudokuGame| game.ui(ui),
            SudokuGame::new(Difficulty::Easy, 5),
        );
        harness.run();
        harness
    }

    fn first_empty(game: &SudokuGame) -> usize {
        (0..SQUARES)
            .find(|&index| !game.puzzle.grid().is_given(index))
            .expect("a puzzle has empty squares")
    }

    fn click_square(harness: &mut Harness<'_, SudokuGame>, index: usize) {
        let layout = harness.state().board.layout().expect("laid out");
        let pos = layout.cell_rect(index % 9, index / 9).center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn click_then_type_enters_a_digit_and_undo_removes_it() {
        let mut harness = harness();
        let index = first_empty(harness.state());
        click_square(&mut harness, index);
        assert_eq!(harness.state().board.selected(), Some(index));

        harness.key_press(Key::Num4);
        harness.run();

        assert_eq!(harness.state().puzzle.grid().value(index), Some(4));
        harness.state_mut().undo();
        assert_eq!(harness.state().puzzle.grid().value(index), None);
    }

    #[test]
    fn digit_pad_and_pencil_mode_add_marks() {
        let mut harness = harness();
        let index = first_empty(harness.state());
        click_square(&mut harness, index);

        harness.get_by_label("Pencil marks").click();
        harness.run();
        harness.get_by_label("7").click();
        harness.run();
        harness.key_press_modifiers(Modifiers::SHIFT, Key::Num2);
        harness.run();

        let grid = harness.state().puzzle.grid();
        assert_eq!(grid.marks(index), 1 << 7);
        assert_eq!(grid.value(index), Some(2));
    }

    #[test]
    fn arrow_keys_move_and_erase_clears() {
        let mut harness = harness();
        let index = first_empty(harness.state());
        harness
            .state_mut()
            .puzzle
            .grid_mut()
            .set(index, 1)
            .expect("empty square");
        click_square(&mut harness, (index + 1) % SQUARES);

        harness.key_press(Key::ArrowLeft);
        harness.run();
        harness.key_press(Key::Delete);
        harness.run();

        assert_eq!(harness.state().board.selected(), Some(index));
        assert_eq!(harness.state().puzzle.grid().value(index), None);
    }

    #[test]
    fn givens_ignore_typing() {
        let mut harness = harness();
        let given = (0..SQUARES)
            .find(|&index| harness.state().puzzle.grid().is_given(index))
            .expect("a puzzle has givens");
        let before = harness.state().puzzle.grid().value(given);
        click_square(&mut harness, given);

        harness.key_press(Key::Delete);
        harness.run();

        assert_eq!(harness.state().puzzle.grid().value(given), before);
        assert!(!harness.state().can_undo());
    }
}
