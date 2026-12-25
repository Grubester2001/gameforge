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
use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};

use crate::entry::EntryGrid;
use crate::math_sudoku::random_cages;
use crate::sudoku::{BOX, SIZE, SQUARES, box_of, random_grid};

/// Bits 1 to 9 set: every digit possible.
const ALL_DIGITS: u16 = 0b11_1111_1110;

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

/// The smallest and largest sums of `count` different digits chosen from `free` (one bit
/// per digit).
fn sum_range(free: u16, count: u32) -> (u32, u32) {
    let digits = (1..=9u32).filter(|&digit| free & (1 << digit) != 0);
    // `take` stops after `count`; the digits come out smallest first.
    let low = digits.clone().take(count as usize).sum();
    let high = digits.rev().take(count as usize).sum();
    (low, high)
}

/// Backtracking search over a Killer puzzle: used digits per row, column, box and cage,
/// and each cage's running sum and empty squares.
struct Solver<'a> {
    cages: &'a [KillerCage],
    cage_of: &'a [usize],
    values: [u8; SQUARES],
    rows: [u16; SIZE],
    columns: [u16; SIZE],
    boxes: [u16; SIZE],
    cage_digits: Vec<u16>,
    cage_sums: Vec<u32>,
    cage_empty: Vec<u32>,
    budget: u32,
}

impl<'a> Solver<'a> {
    fn new(cages: &'a [KillerCage], cage_of: &'a [usize], givens: &[u8]) -> Self {
        let mut solver = Self {
            cages,
            cage_of,
            values: [0; SQUARES],
            rows: [0; SIZE],
            columns: [0; SIZE],
            boxes: [0; SIZE],
            cage_digits: vec![0; cages.len()],
            cage_sums: vec![0; cages.len()],
            cage_empty: cages
                .iter()
                .map(|cage| u32::try_from(cage.squares.len()).unwrap_or(u32::MAX))
                .collect(),
            budget: SEARCH_BUDGET,
        };
        for (index, &digit) in givens.iter().enumerate().filter(|&(_, &digit)| digit != 0) {
            solver.place(index, digit);
        }
        solver
    }

    /// Digits square `index` may take now (bit `d` for digit `d`).
    fn candidates(&self, index: usize) -> u16 {
        let cage = self.cage_of[index];
        let used = self.rows[index / SIZE]
            | self.columns[index % SIZE]
            | self.boxes[box_of(index)]
            | self.cage_digits[cage];
        let free = ALL_DIGITS & !used;
        let left = self.cages[cage].sum - self.cage_sums[cage];
        let others = self.cage_empty[cage] - 1;
        (1..=9u8)
            .filter(|&digit| free & (1 << digit) != 0)
            .filter(|&digit| {
                let digit_value = u32::from(digit);
                if digit_value > left {
                    return false;
                }
                // The other empty squares must be able to make up the rest.
                let free_for_others = ALL_DIGITS & !(self.cage_digits[cage] | 1 << digit);
                let (low, high) = sum_range(free_for_others, others);
                (low..=high).contains(&(left - digit_value))
            })
            .fold(0, |mask, digit| mask | 1 << digit)
    }

    fn place(&mut self, index: usize, digit: u8) {
        let (bit, cage) = (1 << digit, self.cage_of[index]);
        self.values[index] = digit;
        self.rows[index / SIZE] |= bit;
        self.columns[index % SIZE] |= bit;
        self.boxes[box_of(index)] |= bit;
        self.cage_digits[cage] |= bit;
        self.cage_sums[cage] += u32::from(digit);
        self.cage_empty[cage] -= 1;
    }

    fn remove(&mut self, index: usize, digit: u8) {
        let (bit, cage) = (!(1u16 << digit), self.cage_of[index]);
        self.values[index] = 0;
        self.rows[index / SIZE] &= bit;
        self.columns[index % SIZE] &= bit;
        self.boxes[box_of(index)] &= bit;
        self.cage_digits[cage] &= bit;
        self.cage_sums[cage] -= u32::from(digit);
        self.cage_empty[cage] += 1;
    }

    /// The empty square with the fewest candidates; `None` when the grid is full.
    fn most_constrained(&self) -> Option<(usize, u16)> {
        let mut best: Option<(usize, u16)> = None;
        for index in (0..SQUARES).filter(|&index| self.values[index] == 0) {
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

    /// Collect solutions into `found` until it holds `limit` or the budget runs out.
    fn search(&mut self, limit: usize, found: &mut Vec<[u8; SQUARES]>) {
        if self.budget == 0 {
            return;
        }
        self.budget -= 1;
        let Some((index, candidates)) = self.most_constrained() else {
            found.push(self.values);
            return;
        };
        for digit in (1..=9u8).filter(|&digit| candidates & (1 << digit) != 0) {
            self.place(index, digit);
            self.search(limit, found);
            self.remove(index, digit);
            if found.len() >= limit || self.budget == 0 {
                return;
            }
        }
    }
}

/// Up to `limit` solutions, or `None` if the budget ran out before the count settled.
fn solutions(
    cages: &[KillerCage],
    cage_of: &[usize],
    givens: &[u8],
    limit: usize,
) -> Option<Vec<[u8; SQUARES]>> {
    let mut found = Vec::with_capacity(limit);
    let mut solver = Solver::new(cages, cage_of, givens);
    solver.search(limit, &mut found);
    (found.len() >= limit || solver.budget > 0).then_some(found)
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
    let cage_of = cage_index(&cages);
    let mut givens = vec![0; SQUARES];
    loop {
        let square = match solutions(&cages, &cage_of, &givens, 2).as_deref() {
            Some([first, second]) => (0..SQUARES)
                .find(|&index| first[index] != second[index])
                .expect("two different solutions differ somewhere"),
            Some(_) => return (cages, givens, solution),
            None => {
                let open: Vec<usize> = (0..SQUARES).filter(|&index| givens[index] == 0).collect();
                *open
                    .choose(&mut rng)
                    .expect("an unsettled puzzle has open squares")
            }
        };
        givens[square] = solution[square];
    }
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
    fn sum_ranges_use_the_smallest_and_largest_free_digits() {
        assert_eq!(sum_range(ALL_DIGITS, 2), (3, 17));
        assert_eq!(sum_range(ALL_DIGITS & !(1 << 1), 1), (2, 9));
        assert_eq!(sum_range(ALL_DIGITS, 0), (0, 0));
    }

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
            let cage_of = cage_index(&cages);

            let found = solutions(&cages, &cage_of, &givens, 2).expect("settled count");

            assert_eq!(found, [solution], "seed {seed}");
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
