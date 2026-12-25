//! Killer Sudoku board: the shared number-entry board with each cage outlined by a dashed
//! line inside its squares and its sum in the top-left corner.

use std::borrow::Cow;

use eframe::egui::{Color32, FontId, Painter, Pos2, Shape, Stroke, Ui, pos2, vec2};
use gameforge_core::killer::KillerSudoku;
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::entry_board::EntryBoard;
use crate::grid::GridLayout;
use crate::stats::Outcome;

/// Squares per side.
const SIZE: usize = 9;
/// Label color for a full cage that repeats a digit or misses its sum.
const MISSED_COLOR: Color32 = Color32::from_rgb(229, 57, 53);

/// The Killer Sudoku game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct KillerGame {
    puzzle: KillerSudoku,
    board: EntryBoard,
}

impl KillerGame {
    /// Start a puzzle chosen by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            puzzle: KillerSudoku::new(seed),
            board: EntryBoard::default(),
        }
    }

    /// Whether square `index` and the square `columns` across and `rows` down from it
    /// are in the same cage; squares off the grid are not.
    fn same_cage(&self, index: usize, columns: isize, rows: isize) -> bool {
        // `checked_add_signed` is `None` below zero; the filters drop squares past the edge.
        let column = (index % SIZE)
            .checked_add_signed(columns)
            .filter(|&c| c < SIZE);
        let row = (index / SIZE)
            .checked_add_signed(rows)
            .filter(|&r| r < SIZE);
        column.zip(row).is_some_and(|(column, row)| {
            self.puzzle.cage_of(row * SIZE + column) == self.puzzle.cage_of(index)
        })
    }

    /// Where a cage edge in square `index`, running toward `along`, ends: inset from the
    /// square's `edge` where the cage stops, at the edge where it carries straight on, and
    /// `inset` past the edge at an inside corner, where the outline turns into the next
    /// square. `inset` is negative for edges running left or up.
    fn side_end(
        &self,
        index: usize,
        along: (isize, isize),
        outward: (isize, isize),
        edge: f32,
        inset: f32,
    ) -> f32 {
        if !self.same_cage(index, along.0, along.1) {
            edge - inset
        } else if self.same_cage(index, along.0 + outward.0, along.1 + outward.1) {
            edge + inset
        } else {
            edge
        }
    }

    /// Outline each cage with a dashed line inset from its squares' edges, and write each
    /// cage's sum in its top-left square.
    fn paint_cages(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let ink = ui.visuals().text_color();
        let cell = layout.cell();
        let inset = cell * 0.08;
        let stroke = Stroke::new(1.2, ink.gamma_multiply(0.8));
        for index in 0..SIZE * SIZE {
            let rect = layout.cell_rect(index % SIZE, index / SIZE);
            let inner = rect.shrink(inset);
            // (outward direction, its dashed line's two ends), one per edge of the cage.
            let horizontal = |outward: isize, y: f32| {
                let from = self.side_end(index, (-1, 0), (0, outward), rect.left(), -inset);
                let to = self.side_end(index, (1, 0), (0, outward), rect.right(), inset);
                ((0, outward), pos2(from, y), pos2(to, y))
            };
            let vertical = |outward: isize, x: f32| {
                let from = self.side_end(index, (0, -1), (outward, 0), rect.top(), -inset);
                let to = self.side_end(index, (0, 1), (outward, 0), rect.bottom(), inset);
                ((outward, 0), pos2(x, from), pos2(x, to))
            };
            let sides = [
                horizontal(-1, inner.top()),
                horizontal(1, inner.bottom()),
                vertical(-1, inner.left()),
                vertical(1, inner.right()),
            ];
            for (_, from, to) in sides
                .into_iter()
                .filter(|&((columns, rows), _, _)| !self.same_cage(index, columns, rows))
            {
                dashed(painter, from, to, stroke, cell);
            }
        }
        for (cage_index, cage) in self.puzzle.cages().iter().enumerate() {
            // Squares are indexed row by row, so the smallest is the top-left one.
            let Some(&first) = cage.squares().iter().min() else {
                continue;
            };
            let rect = layout.cell_rect(first % SIZE, first / SIZE);
            let color = match self.puzzle.cage_status(cage_index) {
                Some(false) => MISSED_COLOR,
                Some(true) | None => ink,
            };
            let corner = rect.left_top() + vec2(inset * 1.4, inset * 1.1);
            let font = FontId::proportional(cell * 0.2);
            let label = painter.layout_no_wrap(cage.sum().to_string(), font, color);
            // A patch of background behind the sum keeps the dashed line from crossing it.
            let patch = eframe::egui::Rect::from_min_size(corner, label.size()).expand(1.0);
            painter.rect_filled(patch, 0.0, ui.visuals().extreme_bg_color);
            painter.galley(corner, label, color);
        }
    }
}

/// A dashed line from `from` to `to`, its dashes scaled to the square size `cell`.
fn dashed(painter: &Painter, from: Pos2, to: Pos2, stroke: Stroke, cell: f32) {
    painter.extend(Shape::dashed_line(
        &[from, to],
        stroke,
        cell * 0.08,
        cell * 0.06,
    ));
}

impl Game for KillerGame {
    fn outcome(&self) -> Option<Outcome> {
        self.puzzle.grid().is_solved().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn can_undo(&self) -> bool {
        self.puzzle.grid().can_undo()
    }

    fn undo(&mut self) {
        self.puzzle.grid_mut().undo();
    }

    fn status(&self) -> Cow<'_, str> {
        Cow::Owned(self.board.status(self.puzzle.grid(), "Killer Sudoku"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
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

    fn harness() -> Harness<'static, KillerGame> {
        let mut harness = Harness::builder()
            .with_size([700.0, 760.0])
            .build_ui_state(|ui, game: &mut KillerGame| game.ui(ui), KillerGame::new(4));
        harness.run();
        harness
    }

    #[test]
    fn typing_fills_the_clicked_square() {
        let mut harness = harness();
        let index = (0..SIZE * SIZE)
            .find(|&index| !harness.state().puzzle.grid().is_given(index))
            .expect("a puzzle has open squares");
        let layout = harness.state().board.layout().expect("laid out");
        let pos = layout.cell_rect(index % SIZE, index / SIZE).center();

        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
        harness.key_press(Key::Num7);
        harness.run();

        assert_eq!(harness.state().puzzle.grid().value(index), Some(7));
    }

    #[test]
    fn neighbors_share_a_cage_only_inside_the_grid() {
        let game = KillerGame::new(4);

        assert!(
            !game.same_cage(0, -1, 0),
            "nothing left of the first column"
        );
        assert!(
            !game.same_cage(SIZE * SIZE - 1, 0, 1),
            "nothing below the last row"
        );
        for index in (0..SIZE * SIZE).filter(|index| index % SIZE + 1 < SIZE) {
            let together = game.puzzle.cage_of(index) == game.puzzle.cage_of(index + 1);
            assert_eq!(game.same_cage(index, 1, 0), together);
            assert_eq!(game.same_cage(index + 1, -1, 0), together);
        }
    }

    #[test]
    fn hints_solve_the_puzzle() {
        let mut harness = harness();

        while !harness.state().puzzle.grid().is_solved() {
            harness.get_by_label("Hint").click();
            harness.run();
        }

        assert!(harness.state().status().contains("solved"));
    }
}
