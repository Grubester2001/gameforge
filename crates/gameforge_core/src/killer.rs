//! Killer Sudoku: a Sudoku split into cages, each showing the sum of its digits, with no
//! digit repeated inside a cage.
//!
//! Generation:
//!
//! 1. Fill a random complete Sudoku grid.
//! 2. Grow random connected cages of 1 to 4 squares that never repeat a digit.
//! 3. Count solutions with a cage-aware backtracking solver. While there are two, give
//!    away a square where they differ and count again; each given rules out a solution,
//!    so this ends with exactly one. A search that runs out of budget gives away a
//!    random square instead.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};

use crate::entry::EntryGrid;
use crate::math_sudoku::random_cages;
use crate::sudoku::{BOX, SIZE, SQUARES, box_of, random_grid};
use crate::sum_groups::{Group, settle};

/// Search nodes one solution count may visit before it gives up.
const SEARCH_BUDGET: u32 = 4_000;

/// A group of squares whose digits add up to `sum`, all different.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillerCage {
    squares: Vec<usize>,
    sum: u32,
}

impl KillerCage {
    /// The squares in the cage, by index (`row * 9 + column`).
    #[must_use]
    pub fn squares(&self) -> &[usize] {
        &self.squares
    }

    /// The sum the digits must reach.
    #[must_use]
    pub const fn sum(&self) -> u32 {
        self.sum
    }
}

/// Every group of a Killer puzzle: the rows, columns and boxes (nine different digits
/// always add up to 45, so they need no sum), then the cages.
fn groups(cages: &[KillerCage]) -> Vec<Group> {
    let lines = (0..SIZE).flat_map(|line| {
        [
            (0..SIZE).map(|offset| line * SIZE + offset).collect(),
            (0..SIZE).map(|offset| offset * SIZE + line).collect(),
            (0..SQUARES)
                .filter(|&index| box_of(index) == line)
                .collect(),
        ]
    });
    lines
        .map(|squares| Group { squares, sum: None })
        .chain(cages.iter().map(|cage| Group {
            squares: cage.squares.clone(),
            sum: Some(cage.sum),
        }))
        .collect()
}

/// Cages, givens and the solution of a new puzzle with exactly one solution.
fn generate(seed: u64) -> (Vec<KillerCage>, Vec<u8>, [u8; SQUARES]) {
    let mut rng = StdRng::seed_from_u64(seed);
    let solution = random_grid(&mut rng);
    let distinct = |cage: &[usize], square: usize| {
        cage.iter()
            .all(|&other| solution[other] != solution[square])
    };
    let cages: Vec<KillerCage> = random_cages(SIZE, &mut rng, distinct)
        .into_iter()
        .map(|squares| {
            let sum = squares
                .iter()
                .map(|&square| u32::from(solution[square]))
                .sum();
            KillerCage { squares, sum }
        })
        .collect();
    let givens = settle(&groups(&cages), &solution, SEARCH_BUDGET, &mut rng);
    (cages, givens, solution)
}

/// For each square, the index of the cage holding it.
fn cage_index(cages: &[KillerCage]) -> Vec<usize> {
    let mut cage_of = vec![0; SQUARES];
    for (index, cage) in cages.iter().enumerate() {
        for &square in &cage.squares {
            cage_of[square] = index;
        }
    }
    cage_of
}

/// A Killer Sudoku game: cages, the player's entries and the solution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillerSudoku {
    cages: Vec<KillerCage>,
    cage_of: Vec<usize>,
    grid: EntryGrid,
}

impl KillerSudoku {
    /// Start a new puzzle; the same seed always makes the same one.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::killer::KillerSudoku;
    ///
    /// let puzzle = KillerSudoku::new(7);
    /// let total: u32 = puzzle.cages().iter().map(|cage| cage.sum()).sum();
    /// assert_eq!(total, 405, "nine rows of 1 to 9");
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let (cages, givens, solution) = generate(seed);
        Self {
            cage_of: cage_index(&cages),
            cages,
            grid: EntryGrid::new(SIZE, Some((BOX, BOX)), givens, solution.to_vec()),
        }
    }

    /// Every cage of the puzzle.
    #[must_use]
    pub fn cages(&self) -> &[KillerCage] {
        &self.cages
    }

    /// The index into [`cages`](Self::cages) of the cage holding square `index`.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    #[must_use]
    pub fn cage_of(&self, index: usize) -> usize {
        self.cage_of[index]
    }

    /// `Some(false)` when every square of cage `cage` is filled but the digits repeat or
    /// miss the sum, `Some(true)` when filled and right, and `None` while any is empty.
    ///
    /// # Panics
    ///
    /// Panics if `cage` is not a cage index.
    #[must_use]
    pub fn cage_status(&self, cage: usize) -> Option<bool> {
        let cage = &self.cages[cage];
        let digits: Option<Vec<u8>> = cage
            .squares
            .iter()
            .map(|&square| self.grid.value(square))
            .collect();
        digits.map(|digits| {
            let seen = digits.iter().fold(0u16, |seen, &digit| seen | 1 << digit);
            let sum: u32 = digits.iter().map(|&digit| u32::from(digit)).sum();
            seen.count_ones() as usize == digits.len() && sum == cage.sum
        })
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

    #[test]
    fn cages_cover_the_grid_without_repeating_a_digit() {
        for seed in 0..3 {
            let puzzle = KillerSudoku::new(seed);
            let mut covered = [false; SQUARES];
            for cage in puzzle.cages() {
                let digits: Vec<u8> = cage
                    .squares()
                    .iter()
                    .map(|&square| puzzle.grid().solution(square))
                    .collect();
                let mut unique = digits.clone();
                unique.sort_unstable();
                unique.dedup();
                assert_eq!(unique.len(), digits.len(), "seed {seed}: {cage:?}");
                let sum: u32 = digits.iter().map(|&digit| u32::from(digit)).sum();
                assert_eq!(sum, cage.sum());
                for &square in cage.squares() {
                    assert!(!covered[square]);
                    covered[square] = true;
                }
            }
            assert!(covered.iter().all(|&square| square));
        }
    }

    #[test]
    fn generated_puzzles_have_exactly_one_solution_and_few_givens() {
        for seed in 0..4 {
            let (cages, givens, solution) = generate(seed);

            let found =
                crate::sum_groups::solutions(SQUARES, &groups(&cages), &givens, 2, SEARCH_BUDGET)
                    .expect("settled count");

            assert_eq!(found, [solution.to_vec()], "seed {seed}");
            let given = givens.iter().filter(|&&digit| digit != 0).count();
            assert!(given < 30, "seed {seed} gives {given} squares");
        }
    }

    #[test]
    fn cage_status_reports_repeats_and_missed_sums() {
        let mut puzzle = KillerSudoku::new(3);
        let (index, cage) = puzzle
            .cages()
            .iter()
            .enumerate()
            .find(|(_, cage)| {
                cage.squares().len() >= 2
                    && cage.squares().iter().all(|&s| !puzzle.grid().is_given(s))
            })
            .map(|(index, cage)| (index, cage.clone()))
            .expect("a puzzle has an open multi-square cage");
        for &square in cage.squares() {
            let answer = puzzle.grid().solution(square);
            puzzle.grid_mut().set(square, answer).expect("open");
        }
        assert_eq!(puzzle.cage_status(index), Some(true));

        // The first square copies the second: the sum may even match, but digits repeat.
        let copied = puzzle.grid().solution(cage.squares()[1]);
        puzzle
            .grid_mut()
            .set(cage.squares()[0], copied)
            .expect("open");
        assert_eq!(puzzle.cage_status(index), Some(false));
        puzzle.grid_mut().clear(cage.squares()[0]).expect("open");
        assert_eq!(puzzle.cage_status(index), None);
    }
}
