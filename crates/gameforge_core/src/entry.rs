//! Number-entry grids shared by Sudoku and Math Sudoku: values, givens, pencil marks,
//! conflict checks and undo.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Why an edit was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EntryError {
    /// The square holds a given digit, which never changes.
    #[error("square {0} holds a given digit")]
    GivenSquare(usize),
    /// The digit is not between 1 and the grid size.
    #[error("digit {0} is out of range")]
    DigitOutOfRange(u8),
}

/// The state of one square before an edit, kept for undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Edit {
    index: usize,
    value: u8,
    marks: u16,
}

/// An N x N grid of digits 1 to N, where no digit may repeat in a row or column and,
/// optionally, in a rectangular box.
///
/// Squares are indexed row by row: `index = row * size + column`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryGrid {
    size: usize,
    /// Box width and height, for Sudoku; `None` when only rows and columns matter.
    box_shape: Option<(usize, usize)>,
    solution: Vec<u8>,
    /// 0 for an empty square, otherwise the digit shown.
    values: Vec<u8>,
    given: Vec<bool>,
    /// Pencil marks: bit `d` set means digit `d` is noted.
    marks: Vec<u16>,
    history: Vec<Edit>,
}

impl EntryGrid {
    /// Build a grid from a puzzle (0 = empty) and its solution.
    ///
    /// The caller guarantees both hold `size * size` squares, digits are in `1..=size`
    /// and every given digit matches the solution.
    pub(crate) fn new(
        size: usize,
        box_shape: Option<(usize, usize)>,
        puzzle: Vec<u8>,
        solution: Vec<u8>,
    ) -> Self {
        debug_assert_eq!(puzzle.len(), size * size);
        debug_assert_eq!(solution.len(), size * size);
        let given = puzzle.iter().map(|&digit| digit != 0).collect();
        Self {
            size,
            box_shape,
            solution,
            values: puzzle,
            given,
            marks: vec![0; size * size],
            history: Vec::new(),
        }
    }

    /// Squares per side; digits run from 1 to this.
    #[must_use]
    pub fn size(&self) -> usize {
        self.size
    }

    /// Box width and height, if the grid has boxes.
    #[must_use]
    pub fn box_shape(&self) -> Option<(usize, usize)> {
        self.box_shape
    }

    /// The digit in square `index`, if any.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    #[must_use]
    pub fn value(&self, index: usize) -> Option<u8> {
        Some(self.values[index]).filter(|&digit| digit != 0)
    }

    /// Whether square `index` holds a given digit.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    #[must_use]
    pub fn is_given(&self, index: usize) -> bool {
        self.given[index]
    }

    /// Pencil marks of square `index`: bit `d` set means digit `d` is noted.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    #[must_use]
    pub fn marks(&self, index: usize) -> u16 {
        self.marks[index]
    }

    /// The solution's digit for square `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    #[must_use]
    pub fn solution(&self, index: usize) -> u8 {
        self.solution[index]
    }

    fn check(&self, index: usize, digit: u8) -> Result<(), EntryError> {
        if self.given[index] {
            return Err(EntryError::GivenSquare(index));
        }
        if digit == 0 || usize::from(digit) > self.size {
            return Err(EntryError::DigitOutOfRange(digit));
        }
        Ok(())
    }

    fn record(&mut self, index: usize) {
        self.history.push(Edit {
            index,
            value: self.values[index],
            marks: self.marks[index],
        });
    }

    /// Put `digit` in square `index`. Entering the digit already there does nothing.
    ///
    /// # Errors
    ///
    /// [`EntryError::GivenSquare`] for a given square and [`EntryError::DigitOutOfRange`]
    /// for a digit outside `1..=size`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    pub fn set(&mut self, index: usize, digit: u8) -> Result<(), EntryError> {
        self.check(index, digit)?;
        if self.values[index] != digit {
            self.record(index);
            self.values[index] = digit;
        }
        Ok(())
    }

    /// Empty square `index`: its digit and its pencil marks.
    ///
    /// # Errors
    ///
    /// [`EntryError::GivenSquare`] for a given square.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    pub fn clear(&mut self, index: usize) -> Result<(), EntryError> {
        if self.given[index] {
            return Err(EntryError::GivenSquare(index));
        }
        if self.values[index] != 0 || self.marks[index] != 0 {
            self.record(index);
            self.values[index] = 0;
            self.marks[index] = 0;
        }
        Ok(())
    }

    /// Add or remove the pencil mark for `digit` in square `index`.
    ///
    /// # Errors
    ///
    /// Same as [`set`](Self::set).
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    pub fn toggle_mark(&mut self, index: usize, digit: u8) -> Result<(), EntryError> {
        self.check(index, digit)?;
        self.record(index);
        self.marks[index] ^= 1 << digit;
        Ok(())
    }

    /// Fill one square with its solution digit, as a hint. Undo takes it back.
    ///
    /// # Arguments
    ///
    /// * `preferred` - The square to fill if it is empty or wrong (usually the selection);
    ///   otherwise the first such square is filled.
    ///
    /// # Returns
    ///
    /// The square filled, or `None` when the grid is already solved.
    pub fn hint(&mut self, preferred: Option<usize>) -> Option<usize> {
        let needs_hint = |index: usize| self.values[index] != self.solution[index];
        let index = preferred
            .filter(|&index| index < self.values.len() && needs_hint(index))
            .or_else(|| (0..self.values.len()).find(|&index| needs_hint(index)))?;
        self.record(index);
        self.values[index] = self.solution[index];
        Some(index)
    }

    /// Whether square `index` and the square at `other` share a row, column or box.
    #[must_use]
    pub fn are_peers(&self, index: usize, other: usize) -> bool {
        let (row, column) = (index / self.size, index % self.size);
        let (other_row, other_column) = (other / self.size, other % self.size);
        index != other
            && (row == other_row
                || column == other_column
                || self.box_shape.is_some_and(|(width, height)| {
                    row / height == other_row / height && column / width == other_column / width
                }))
    }

    /// Whether the digit in square `index` repeats in its row, column or box.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    #[must_use]
    pub fn has_conflict(&self, index: usize) -> bool {
        let digit = self.values[index];
        digit != 0
            && (0..self.values.len())
                .any(|other| self.values[other] == digit && self.are_peers(index, other))
    }

    /// Whether every square holds the solution's digit.
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.values == self.solution
    }

    /// Number of squares holding a digit.
    #[must_use]
    pub fn filled(&self) -> usize {
        self.values.iter().filter(|&&digit| digit != 0).count()
    }

    /// Whether there is an edit to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the last edit, if any.
    pub fn undo(&mut self) {
        if let Some(edit) = self.history.pop() {
            self.values[edit.index] = edit.value;
            self.marks[edit.index] = edit.marks;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4x4 grid with 2x2 boxes and two givens.
    fn small_grid() -> EntryGrid {
        let solution = vec![1, 2, 3, 4, 3, 4, 1, 2, 2, 1, 4, 3, 4, 3, 2, 1];
        let mut puzzle = vec![0; 16];
        puzzle[0] = 1;
        puzzle[5] = 4;
        EntryGrid::new(4, Some((2, 2)), puzzle, solution)
    }

    #[test]
    fn givens_cannot_change() {
        let mut grid = small_grid();

        assert_eq!(grid.set(0, 2), Err(EntryError::GivenSquare(0)));
        assert_eq!(grid.clear(5), Err(EntryError::GivenSquare(5)));
        assert_eq!(grid.toggle_mark(0, 3), Err(EntryError::GivenSquare(0)));
        assert_eq!(grid.value(0), Some(1));
    }

    #[test]
    fn digits_outside_the_grid_size_are_refused() {
        let mut grid = small_grid();

        assert_eq!(grid.set(1, 5), Err(EntryError::DigitOutOfRange(5)));
        assert_eq!(grid.set(1, 0), Err(EntryError::DigitOutOfRange(0)));
    }

    #[test]
    fn conflicts_cover_rows_columns_and_boxes() {
        let mut grid = small_grid();

        grid.set(3, 1).expect("legal edit"); // same row as the given 1
        assert!(grid.has_conflict(3));
        assert!(grid.has_conflict(0));
        grid.set(3, 4).expect("legal edit");
        assert!(!grid.has_conflict(3));
        grid.set(4, 1).expect("legal edit"); // same box and column as square 0
        assert!(grid.has_conflict(4));
    }

    #[test]
    fn boxless_grids_only_check_rows_and_columns() {
        let grid = EntryGrid::new(4, None, vec![0; 16], vec![1; 16]);

        assert!(!grid.are_peers(0, 5));
        assert!(grid.are_peers(0, 3));
        assert!(grid.are_peers(0, 12));
        assert!(!grid.are_peers(0, 0));
    }

    #[test]
    fn undo_restores_values_and_marks() {
        let mut grid = small_grid();
        grid.toggle_mark(1, 2).expect("legal edit");
        grid.toggle_mark(1, 3).expect("legal edit");
        grid.set(1, 2).expect("legal edit");
        grid.clear(1).expect("legal edit");

        assert_eq!((grid.value(1), grid.marks(1)), (None, 0));
        grid.undo();
        assert_eq!((grid.value(1), grid.marks(1)), (Some(2), 0b1100));
        grid.undo();
        grid.undo();
        assert_eq!(grid.marks(1), 0b0100);
        grid.undo();
        assert!(!grid.can_undo());
        assert_eq!(grid.marks(1), 0);
    }

    #[test]
    fn hint_fills_the_preferred_square_or_the_first_unsolved_one() {
        let mut grid = small_grid();
        grid.set(1, 3).expect("legal edit"); // wrong: the solution is 2

        assert_eq!(grid.hint(Some(1)), Some(1));
        assert_eq!(grid.value(1), Some(2));
        // Square 0 is given and correct, so the first unsolved square is used.
        assert_eq!(grid.hint(Some(0)), Some(2));
        assert_eq!(grid.value(2), Some(3));
        grid.undo();
        assert_eq!(grid.value(2), None);
    }

    #[test]
    fn hint_on_a_solved_grid_does_nothing() {
        let mut grid = EntryGrid::new(1, None, vec![1], vec![1]);

        assert_eq!(grid.hint(None), None);
        assert!(!grid.can_undo());
    }

    #[test]
    fn solved_when_every_square_matches() {
        let mut grid = small_grid();
        for index in 0..16 {
            if !grid.is_given(index) {
                grid.set(index, grid.solution(index)).expect("legal edit");
            }
        }

        assert!(grid.is_solved());
        assert_eq!(grid.filled(), 16);
    }
}
