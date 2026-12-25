//! Sudoku: a bitmask backtracking solver and a generator of puzzles with exactly one
//! solution.
//!
//! The generator fills a random complete grid, then empties squares in symmetric pairs,
//! keeping a removal only while the puzzle still has a single solution.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

use crate::entry::EntryGrid;

/// Squares per side.
pub const SIZE: usize = 9;
/// Squares in the grid.
pub const SQUARES: usize = SIZE * SIZE;
/// Box side.
pub(crate) const BOX: usize = 3;
/// Bits 1 to 9 set: every digit possible.
const ALL_DIGITS: u16 = 0b11_1111_1110;

/// How hard a puzzle is, set by how many digits are given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum Level {
    /// About 40 givens.
    #[default]
    Easy,
    /// About 32 givens.
    Medium,
    /// About 27 givens.
    Hard,
    /// As few givens as the generator can reach, usually 22 to 26.
    Expert,
}

impl Level {
    /// All levels, easiest first.
    pub const ALL: [Self; 4] = [Self::Easy, Self::Medium, Self::Hard, Self::Expert];

    /// Display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Easy => "Easy",
            Self::Medium => "Medium",
            Self::Hard => "Hard",
            Self::Expert => "Expert",
        }
    }
}

/// The box (0 to 8, row by row) holding square `index`.
pub(crate) const fn box_of(index: usize) -> usize {
    (index / SIZE / BOX) * BOX + (index % SIZE) / BOX
}

/// Backtracking search state: one bitmask of used digits per row, column and box.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Solver {
    #[serde(with = "BigArray")]
    squares: [u8; SQUARES],
    rows: [u16; SIZE],
    columns: [u16; SIZE],
    boxes: [u16; SIZE],
}

impl Solver {
    /// A solver for an empty grid.
    const fn empty() -> Self {
        Self {
            squares: [0; SQUARES],
            rows: [0; SIZE],
            columns: [0; SIZE],
            boxes: [0; SIZE],
        }
    }

    /// Load a grid (0 = empty). Returns `None` if a given digit repeats.
    fn new(squares: &[u8; SQUARES]) -> Option<Self> {
        let mut solver = Self::empty();
        for (index, &digit) in squares.iter().enumerate() {
            if digit != 0 {
                if solver.candidates(index) & (1 << digit) == 0 {
                    return None;
                }
                solver.place(index, digit);
            }
        }
        Some(solver)
    }

    fn candidates(&self, index: usize) -> u16 {
        let used = self.rows[index / SIZE] | self.columns[index % SIZE] | self.boxes[box_of(index)];
        !used & ALL_DIGITS
    }

    fn place(&mut self, index: usize, digit: u8) {
        let bit = 1 << digit;
        self.squares[index] = digit;
        self.rows[index / SIZE] |= bit;
        self.columns[index % SIZE] |= bit;
        self.boxes[box_of(index)] |= bit;
    }

    fn remove(&mut self, index: usize, digit: u8) {
        let bit = !(1 << digit);
        self.squares[index] = 0;
        self.rows[index / SIZE] &= bit;
        self.columns[index % SIZE] &= bit;
        self.boxes[box_of(index)] &= bit;
    }

    /// The empty square with the fewest candidates, and its candidates; `None` when full.
    ///
    /// Branching on the most constrained square keeps the search tree tiny.
    fn most_constrained(&self) -> Option<(usize, u16)> {
        let mut best: Option<(usize, u16)> = None;
        for index in (0..SQUARES).filter(|&index| self.squares[index] == 0) {
            let candidates = self.candidates(index);
            if best.is_none_or(|(_, fewest)| candidates.count_ones() < fewest.count_ones()) {
                best = Some((index, candidates));
                if candidates.count_ones() <= 1 {
                    break;
                }
            }
        }
        best
    }

    /// Count solutions, stopping once `limit` are found.
    fn count_solutions(&mut self, limit: usize) -> usize {
        let Some((index, candidates)) = self.most_constrained() else {
            return 1;
        };
        let mut found = 0;
        for digit in 1..=9u8 {
            if candidates & (1 << digit) != 0 {
                self.place(index, digit);
                found += self.count_solutions(limit - found);
                self.remove(index, digit);
                if found >= limit {
                    break;
                }
            }
        }
        found
    }

    /// Fill every empty square, trying digits in random order. Returns whether it worked.
    fn fill_random(&mut self, rng: &mut StdRng) -> bool {
        let Some((index, candidates)) = self.most_constrained() else {
            return true;
        };
        let mut digits: Vec<u8> = (1..=9u8)
            .filter(|&digit| candidates & (1 << digit) != 0)
            .collect();
        digits.shuffle(rng);
        for digit in digits {
            self.place(index, digit);
            if self.fill_random(rng) {
                return true;
            }
            self.remove(index, digit);
        }
        false
    }
}

/// Number of solutions of `grid` (0 = empty square), counting at most `limit`.
///
/// # Examples
///
/// ```
/// use gameforge_core::sudoku::{count_solutions, SQUARES};
///
/// // An empty grid has far more than two solutions.
/// assert_eq!(count_solutions(&[0; SQUARES], 2), 2);
/// ```
#[must_use]
pub fn count_solutions(grid: &[u8; SQUARES], limit: usize) -> usize {
    Solver::new(grid).map_or(0, |mut solver| solver.count_solutions(limit))
}

/// How many givens a puzzle at `level` aims for. Fewer givens make it harder;
/// generation stops early if no more squares can be emptied.
const fn target_givens(level: Level) -> usize {
    match level {
        Level::Easy => 40,
        Level::Medium => 32,
        Level::Hard => 27,
        Level::Expert => 22,
    }
}

/// A random complete grid: every digit once per row, column and box.
pub(crate) fn random_grid(rng: &mut StdRng) -> [u8; SQUARES] {
    let mut solver = Solver::empty();
    let filled = solver.fill_random(rng);
    debug_assert!(filled, "an empty grid always has a solution");
    solver.squares
}

/// Make a puzzle with exactly one solution. Returns `(puzzle, solution)`.
///
/// # Arguments
///
/// * `level` - Sets how many squares are given.
/// * `seed` - The same seed always makes the same puzzle.
#[must_use]
pub fn generate(level: Level, seed: u64) -> ([u8; SQUARES], [u8; SQUARES]) {
    let mut rng = StdRng::seed_from_u64(seed);
    let solution = random_grid(&mut rng);

    let mut puzzle = solution;
    let mut givens = SQUARES;
    // Each square with its mirror through the center; the center pairs with itself.
    let mut pairs: Vec<usize> = (0..=SQUARES / 2).collect();
    pairs.shuffle(&mut rng);
    for index in pairs {
        if givens <= target_givens(level) {
            break;
        }
        let mirror = SQUARES - 1 - index;
        let saved = (puzzle[index], puzzle[mirror]);
        puzzle[index] = 0;
        puzzle[mirror] = 0;
        if count_solutions(&puzzle, 2) == 1 {
            givens -= if index == mirror { 1 } else { 2 };
        } else {
            (puzzle[index], puzzle[mirror]) = saved;
        }
    }
    (puzzle, solution)
}

/// A Sudoku game: a generated puzzle and the player's entries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sudoku {
    level: Level,
    grid: EntryGrid,
}

impl Sudoku {
    /// Start a new puzzle of `level`, chosen by `seed`.
    #[must_use]
    pub fn new(level: Level, seed: u64) -> Self {
        let (puzzle, solution) = generate(level, seed);
        Self {
            level,
            grid: EntryGrid::new(SIZE, Some((BOX, BOX)), puzzle.to_vec(), solution.to_vec()),
        }
    }

    /// The level this puzzle was made at.
    #[must_use]
    pub fn level(&self) -> Level {
        self.level
    }

    /// The squares, givens and pencil marks.
    #[must_use]
    pub fn grid(&self) -> &EntryGrid {
        &self.grid
    }

    /// The squares, for entering digits and marks.
    pub fn grid_mut(&mut self) -> &mut EntryGrid {
        &mut self.grid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Check that `grid` is a complete, valid Sudoku solution.
    fn assert_valid_solution(grid: &[u8; SQUARES]) {
        for unit in 0..SIZE {
            let mut row = 0u16;
            let mut column = 0u16;
            let mut square_box = 0u16;
            for offset in 0..SIZE {
                row |= 1 << grid[unit * SIZE + offset];
                column |= 1 << grid[offset * SIZE + unit];
                let box_row = (unit / BOX) * BOX + offset / BOX;
                let box_column = (unit % BOX) * BOX + offset % BOX;
                square_box |= 1 << grid[box_row * SIZE + box_column];
            }
            assert_eq!([row, column, square_box], [ALL_DIGITS; 3], "unit {unit}");
        }
    }

    #[test]
    fn box_of_maps_squares_to_boxes() {
        assert_eq!(box_of(0), 0);
        assert_eq!(box_of(8), 2);
        assert_eq!(box_of(30), 4);
        assert_eq!(box_of(80), 8);
    }

    #[test]
    fn generated_puzzles_have_one_solution_matching_the_answer() {
        for (seed, level) in (0..6).zip(Level::ALL.into_iter().cycle()) {
            let (puzzle, solution) = generate(level, seed);

            assert_valid_solution(&solution);
            assert_eq!(count_solutions(&puzzle, 2), 1);
            for (given, answer) in puzzle.iter().zip(solution) {
                assert!(*given == 0 || *given == answer);
            }
        }
    }

    #[test]
    fn expert_puzzles_give_fewer_digits_than_easy() {
        let givens = |level| {
            let (puzzle, _) = generate(level, 7);
            puzzle.iter().filter(|&&digit| digit != 0).count()
        };

        let easy = givens(Level::Easy);
        let hard = givens(Level::Expert);

        assert!(easy <= target_givens(Level::Easy) + 1);
        assert!(hard < easy, "hard {hard}, easy {easy}");
    }

    #[test]
    fn puzzles_are_symmetric_and_reproducible() {
        let (puzzle, _) = generate(Level::Medium, 11);

        for index in 0..SQUARES {
            assert_eq!(puzzle[index] == 0, puzzle[SQUARES - 1 - index] == 0);
        }
        assert_eq!(generate(Level::Medium, 11).0, puzzle);
    }

    #[test]
    fn repeated_givens_have_no_solution() {
        let mut grid = [0; SQUARES];
        grid[0] = 5;
        grid[1] = 5;

        assert_eq!(count_solutions(&grid, 2), 0);
    }

    #[test]
    fn solver_counts_a_known_puzzle_once() {
        // A well-known puzzle with a single solution.
        let text =
            "530070000600195000098000060800060003400803001700020006060000280000419005000080079";
        let mut grid = [0; SQUARES];
        for (square, byte) in grid.iter_mut().zip(text.bytes()) {
            *square = byte - b'0';
        }

        assert_eq!(count_solutions(&grid, 2), 1);
    }

    #[test]
    fn new_game_starts_unsolved_with_the_givens() {
        let game = Sudoku::new(Level::Easy, 3);

        assert_eq!(game.level(), Level::Easy);
        assert!(!game.grid().is_solved());
        assert_eq!(
            game.grid().filled(),
            (0..SQUARES).filter(|&i| game.grid().is_given(i)).count()
        );
    }
}
