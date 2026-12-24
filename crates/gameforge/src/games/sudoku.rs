//! Sudoku board: level picker on top of the shared number-entry board.

use std::borrow::Cow;

use eframe::egui::{self, Ui};
use gameforge_core::random_seed;
use gameforge_core::sudoku::{Level, SQUARES, Sudoku};

use crate::game::Game;
use crate::games::entry_board::EntryBoard;

/// The Sudoku game as hosted by the launcher.
#[derive(Debug)]
pub struct SudokuGame {
    puzzle: Sudoku,
    board: EntryBoard,
    /// Hints used on this puzzle.
    hints: u32,
}

impl SudokuGame {
    /// Start a puzzle of `level`, chosen by `seed`.
    #[must_use]
    pub fn new(level: Level, seed: u64) -> Self {
        Self {
            puzzle: Sudoku::new(level, seed),
            board: EntryBoard::default(),
            hints: 0,
        }
    }
}

impl Game for SudokuGame {
    fn new_game(&mut self) {
        *self = Self::new(self.puzzle.level(), random_seed());
    }

    fn can_undo(&self) -> bool {
        self.puzzle.grid().can_undo()
    }

    fn undo(&mut self) {
        self.puzzle.grid_mut().undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let grid = self.puzzle.grid();
        let level = self.puzzle.level().name();
        let hints = match self.hints {
            0 => String::new(),
            1 => ", 1 hint".to_owned(),
            count => format!(", {count} hints"),
        };
        Cow::Owned(if grid.is_solved() {
            format!("{level} puzzle solved{hints}!")
        } else {
            format!(
                "{level}: {} of {SQUARES} squares filled{hints}",
                grid.filled()
            )
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for level in Level::ALL {
                let selected = self.puzzle.level() == level;
                if ui.selectable_label(selected, level.name()).clicked() && !selected {
                    *self = Self::new(level, random_seed());
                }
            }
            ui.separator();
            let solved = self.puzzle.grid().is_solved();
            let hint = ui.add_enabled(!solved, egui::Button::new("Hint"));
            if hint
                .on_hover_text("Fill the selected square, or the next one, with its answer")
                .clicked()
            {
                let selected = self.board.selected();
                if self.puzzle.grid_mut().hint(selected).is_some() {
                    self.hints += 1;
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
            SudokuGame::new(Level::Easy, 5),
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
    fn hint_fills_the_selected_square_and_counts() {
        let mut harness = harness();
        let index = first_empty(harness.state());
        click_square(&mut harness, index);

        harness.get_by_label("Hint").click();
        harness.run();

        let state = harness.state();
        let grid = state.puzzle.grid();
        assert_eq!(grid.value(index), Some(grid.solution(index)));
        assert_eq!(state.hints, 1);
        assert!(state.status().ends_with("1 hint"));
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
