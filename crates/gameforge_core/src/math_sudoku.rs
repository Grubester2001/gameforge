//! Math Sudoku (cage arithmetic): a Latin square split into cages, each labeled with a
//! target and an operator.
//!
//! Generation:
//!
//! 1. Shuffle the rows, columns and digits of a cyclic Latin square.
//! 2. Grow random connected cages of 1 to 4 squares and give each an operator.
//! 3. Count solutions with a cage-aware backtracking solver. While there are two, take a
//!    square where they differ, make it a single-square cage (its digit is shown), and
//!    count again. Each split rules out at least one solution, so this always ends with
//!    exactly one.

use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::entry::EntryGrid;

/// How a cage's digits combine to reach its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Operation {
    /// A single square whose digit is the target.
    Given,
    /// The digits add up to the target.
    Add,
    /// Two squares: the larger digit minus the smaller.
    Subtract,
    /// The digits multiply to the target.
    Multiply,
    /// Two squares: the larger digit divided by the smaller.
    Divide,
}

impl Operation {
    /// The symbol shown after the target: `+`, `-`, `x`, `/`, or nothing for a given.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Given => "",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "x",
            Self::Divide => "/",
        }
    }
}

/// A group of squares whose digits must combine to a target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cage {
    squares: Vec<usize>,
    operation: Operation,
    target: u32,
}

impl Cage {
    /// Make a cage for `squares` from the digits the solution puts there.
    fn from_solution(squares: Vec<usize>, solution: &[u8], rng: &mut StdRng) -> Self {
        let digits: Vec<u32> = squares.iter().map(|&i| u32::from(solution[i])).collect();
        let (operation, target) = match digits[..] {
            [digit] => (Operation::Given, digit),
            [first, second] => {
                let (high, low) = (first.max(second), first.min(second));
                if high % low == 0 && rng.random_bool(0.6) {
                    (Operation::Divide, high / low)
                } else {
                    match rng.random_range(0..4) {
                        0 => (Operation::Add, high + low),
                        1 => (Operation::Multiply, high * low),
                        _ => (Operation::Subtract, high - low),
                    }
                }
            }
            _ if rng.random_bool(0.5) => (Operation::Multiply, digits.iter().product()),
            _ => (Operation::Add, digits.iter().sum()),
        };
        Self {
            squares,
            operation,
            target,
        }
    }

    /// The squares in the cage, by index (`row * size + column`).
    #[must_use]
    pub fn squares(&self) -> &[usize] {
        &self.squares
    }

    /// How the digits combine.
    #[must_use]
    pub fn operation(&self) -> Operation {
        self.operation
    }

    /// The number the digits must reach.
    #[must_use]
    pub fn target(&self) -> u32 {
        self.target
    }

    /// The label drawn in the cage's first square, such as `12+` or `3`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{}{}", self.target, self.operation.symbol())
    }

    /// Whether `digits` (one per square, all filled) reach the target.
    fn is_met_by(&self, digits: impl Iterator<Item = u32>) -> bool {
        let digits: Vec<u32> = digits.collect();
        let (high, low) = (
            digits.iter().copied().max().unwrap_or(0),
            digits.iter().copied().min().unwrap_or(0),
        );
        let result = match self.operation {
            Operation::Given => high,
            Operation::Add => digits.iter().sum(),
            Operation::Multiply => digits.iter().product(),
            Operation::Subtract => high - low,
            Operation::Divide if low != 0 && high % low == 0 => high / low,
            Operation::Divide => 0,
        };
        result == self.target
    }
}

/// Squares in the largest grid.
const MAX_SQUARES: usize = MathSudoku::MAX_SIZE * MathSudoku::MAX_SIZE;

/// Backtracking search over a cage puzzle, tracking used digits per row and column and
/// the running sum, product and empty count of each cage.
struct Solver<'a> {
    size: usize,
    cages: &'a [Cage],
    cage_of: &'a [usize],
    values: Vec<u8>,
    rows: Vec<u16>,
    columns: Vec<u16>,
    sums: Vec<u32>,
    products: Vec<u32>,
    empty: Vec<u32>,
    /// Search nodes left before the search gives up.
    budget: u32,
}

impl<'a> Solver<'a> {
    fn new(size: usize, cages: &'a [Cage], cage_of: &'a [usize]) -> Self {
        Self {
            size,
            cages,
            cage_of,
            values: vec![0; size * size],
            rows: vec![0; size],
            columns: vec![0; size],
            sums: vec![0; cages.len()],
            products: vec![1; cages.len()],
            empty: cages
                .iter()
                .map(|cage| u32::try_from(cage.squares.len()).expect("cages hold 1 to 4 squares"))
                .collect(),
            budget: SEARCH_BUDGET,
        }
    }

    /// Bitmask of digits (bit `d` for digit `d`) that square `index` may take now.
    fn candidates(&self, index: usize) -> u16 {
        let size = u32::try_from(self.size).expect("size is at most 9");
        let all = ((1u16 << (self.size + 1)) - 1) & !1;
        let free = all & !(self.rows[index / self.size] | self.columns[index % self.size]);
        let cage_index = self.cage_of[index];
        let cage = &self.cages[cage_index];
        let (target, sum, product) = (
            cage.target,
            self.sums[cage_index],
            self.products[cage_index],
        );
        // Squares of this cage still empty after this one.
        let others = self.empty[cage_index] - 1;
        let fits = |digit: u32| match cage.operation {
            Operation::Given => digit == target,
            Operation::Add => {
                let total = sum + digit;
                total + others <= target && total + others * size >= target
            }
            Operation::Multiply => {
                let total = product * digit;
                target % total == 0
                    && (others > 0 || total == target)
                    && target / total <= size.pow(others)
            }
            // `sum` is the partner's digit once it is placed.
            Operation::Subtract if others == 0 => sum.abs_diff(digit) == target,
            Operation::Subtract => digit + target <= size || digit > target,
            Operation::Divide if others == 0 => sum * target == digit || digit * target == sum,
            Operation::Divide => digit * target <= size || digit.is_multiple_of(target),
        };
        (1..=self.size)
            .filter(|&digit| free & (1 << digit) != 0)
            .filter(|&digit| fits(u32::try_from(digit).expect("digit is at most 9")))
            .fold(0, |mask, digit| mask | (1 << digit))
    }

    fn place(&mut self, index: usize, digit: u8) {
        let cage = self.cage_of[index];
        self.values[index] = digit;
        self.rows[index / self.size] |= 1 << digit;
        self.columns[index % self.size] |= 1 << digit;
        self.sums[cage] += u32::from(digit);
        self.products[cage] *= u32::from(digit);
        self.empty[cage] -= 1;
    }

    fn remove(&mut self, index: usize, digit: u8) {
        let cage = self.cage_of[index];
        self.values[index] = 0;
        self.rows[index / self.size] &= !(1 << digit);
        self.columns[index % self.size] &= !(1 << digit);
        self.sums[cage] -= u32::from(digit);
        self.products[cage] /= u32::from(digit);
        self.empty[cage] += 1;
    }

    /// Pick the square to branch on, and the digits to try there.
    ///
    /// Returns `None` at a dead end (a square, row or column with no way to finish) and
    /// `Some((_, 0))` when the grid is full. Otherwise it prefers a digit that fits only
    /// one square of some row or column (a forced move), then the square with the fewest
    /// candidates.
    fn choose_branch(&self) -> Option<(usize, u16)> {
        let size = self.size;
        let mut candidates = [0u16; MAX_SQUARES];
        let mut best: Option<(usize, u16)> = None;
        for index in (0..size * size).filter(|&index| self.values[index] == 0) {
            let options = self.candidates(index);
            if options == 0 {
                return None;
            }
            candidates[index] = options;
            if best.is_none_or(|(_, fewest)| options.count_ones() < fewest.count_ones()) {
                best = Some((index, options));
            }
        }
        let Some(best) = best else {
            return Some((0, 0));
        };
        if best.1.is_power_of_two() {
            return Some(best);
        }
        let all = ((1u16 << (size + 1)) - 1) & !1;
        // Each line as (used digits, its squares); rows first, then columns.
        let lines = (0..size)
            .map(|row| (self.rows[row], row * size, 1))
            .chain((0..size).map(|column| (self.columns[column], column, size)));
        for (used, start, step) in lines {
            let squares = (0..size).map(|offset| start + offset * step);
            // Digits seen in at least one square, and in two or more.
            let (once, twice) = squares.clone().fold((0u16, 0u16), |(once, twice), square| {
                (
                    once | candidates[square],
                    twice | (once & candidates[square]),
                )
            });
            let missing = all & !used;
            if missing & !once != 0 {
                return None;
            }
            let forced = missing & once & !twice;
            if forced != 0 {
                let bit = forced & forced.wrapping_neg(); // lowest set bit
                let square = squares
                    .into_iter()
                    .find(|&square| candidates[square] & bit != 0)
                    .expect("a digit seen once has a square");
                return Some((square, bit));
            }
        }
        Some(best)
    }

    /// Collect solutions into `found` until it holds `limit` or the budget runs out.
    fn search(&mut self, limit: usize, found: &mut Vec<Vec<u8>>) {
        if self.budget == 0 {
            return;
        }
        self.budget -= 1;
        let Some((index, candidates)) = self.choose_branch() else {
            return;
        };
        if candidates == 0 {
            found.push(self.values.clone());
            return;
        }
        for digit in 1..=u8::try_from(self.size).expect("size is at most 9") {
            if candidates & (1 << digit) != 0 {
                self.place(index, digit);
                self.search(limit, found);
                self.remove(index, digit);
                if found.len() >= limit || self.budget == 0 {
                    return;
                }
            }
        }
    }
}

/// Search nodes a solution count may visit. Loose puzzles can need millions; giving up
/// and showing a digit instead keeps 9x9 generation near 10 ms (under 0.1 s at worst).
const SEARCH_BUDGET: u32 = 2_000;

/// Up to `limit` solutions of a cage puzzle, or `None` if the search budget ran out
/// before the count was settled.
fn solutions(size: usize, cages: &[Cage], cage_of: &[usize], limit: usize) -> Option<Vec<Vec<u8>>> {
    let mut found = Vec::with_capacity(limit);
    let mut solver = Solver::new(size, cages, cage_of);
    solver.search(limit, &mut found);
    (found.len() >= limit || solver.budget > 0).then_some(found)
}

/// A random Latin square: every digit 1 to `size` once per row and column.
fn latin_square(size: usize, rng: &mut StdRng) -> Vec<u8> {
    let mut rows: Vec<usize> = (0..size).collect();
    let mut columns: Vec<usize> = (0..size).collect();
    let mut digits: Vec<u8> = (1..=u8::try_from(size).expect("size is at most 9")).collect();
    rows.shuffle(rng);
    columns.shuffle(rng);
    digits.shuffle(rng);
    // Shuffling rows, columns and symbols of the cyclic square keeps it Latin.
    (0..size * size)
        .map(|index| digits[(rows[index / size] + columns[index % size]) % size])
        .collect()
}

/// The squares sharing an edge with `index` in a `size` x `size` grid.
fn neighbors(index: usize, size: usize) -> impl Iterator<Item = usize> {
    let (row, column) = (index / size, index % size);
    [
        (row > 0).then(|| index - size),
        (row + 1 < size).then(|| index + size),
        (column > 0).then(|| index - 1),
        (column + 1 < size).then(|| index + 1),
    ]
    .into_iter()
    .flatten()
}

/// Split the grid into random connected cages of up to 4 squares, mostly 2 or 3.
///
/// A cage grows only onto squares that `fits` allows given the cage so far, such as
/// squares whose digit is not in it yet. Single squares appear only where a cage cannot
/// grow; generation adds more as needed.
pub(crate) fn random_cages(
    size: usize,
    rng: &mut StdRng,
    fits: impl Fn(&[usize], usize) -> bool,
) -> Vec<Vec<usize>> {
    const LENGTHS: [usize; 9] = [2, 2, 2, 2, 3, 3, 3, 4, 4];
    let mut assigned = vec![false; size * size];
    let mut order: Vec<usize> = (0..size * size).collect();
    order.shuffle(rng);
    let mut cages = Vec::new();
    for start in order {
        if assigned[start] {
            continue;
        }
        let length = *LENGTHS.choose(rng).expect("LENGTHS is not empty");
        let mut cage = vec![start];
        assigned[start] = true;
        while cage.len() < length {
            let open: Vec<usize> = cage
                .iter()
                .flat_map(|&square| neighbors(square, size))
                .filter(|&square| !assigned[square] && fits(&cage, square))
                .collect();
            let Some(&next) = open.choose(rng) else {
                break;
            };
            assigned[next] = true;
            cage.push(next);
        }
        cages.push(cage);
    }
    cages
}

/// Split `squares` into groups that are connected through shared edges.
fn connected_groups(squares: &[usize], size: usize) -> Vec<Vec<usize>> {
    let mut left: Vec<usize> = squares.to_vec();
    let mut groups = Vec::new();
    while let Some(start) = left.pop() {
        let mut group = vec![start];
        let mut cursor = 0;
        while cursor < group.len() {
            let square = group[cursor];
            for neighbor in neighbors(square, size) {
                if let Some(position) = left.iter().position(|&other| other == neighbor) {
                    group.push(left.swap_remove(position));
                }
            }
            cursor += 1;
        }
        groups.push(group);
    }
    groups
}

/// For each square, the index of the cage holding it.
fn cage_index(cages: &[Cage], squares: usize) -> Vec<usize> {
    let mut cage_of = vec![0; squares];
    for (index, cage) in cages.iter().enumerate() {
        for &square in &cage.squares {
            cage_of[square] = index;
        }
    }
    cage_of
}

/// Operator re-rolls tried on an ambiguous cage before one of its squares is shown.
const MAX_REROLLS: u8 = 2;

/// Cages and the solution of a new puzzle with exactly one solution.
fn generate(size: usize, seed: u64) -> (Vec<Cage>, Vec<u8>) {
    let mut rng = StdRng::seed_from_u64(seed);
    let solution = latin_square(size, &mut rng);
    let mut cages: Vec<Cage> = random_cages(size, &mut rng, |_, _| true)
        .into_iter()
        .map(|squares| Cage::from_solution(squares, &solution, &mut rng))
        .collect();
    // Operator re-rolls tried on each cage, kept parallel to `cages`.
    let mut rerolls = vec![0u8; cages.len()];
    loop {
        let cage_of = cage_index(&cages, size * size);
        let square = match solutions(size, &cages, &cage_of, 2).as_deref() {
            Some([first, second]) => (0..size * size)
                .find(|&index| first[index] != second[index])
                .expect("two different solutions differ somewhere"),
            Some(_) => return (cages, solution),
            // Too loose to settle: show a square of the largest cage.
            None => {
                let largest = cages
                    .iter()
                    .map(|cage| cage.squares.len())
                    .max()
                    .expect("a grid has cages");
                let candidates: Vec<usize> = (0..size * size)
                    .filter(|&index| cages[cage_of[index]].squares.len() == largest)
                    .collect();
                *candidates
                    .choose(&mut rng)
                    .expect("the largest cage has squares")
            }
        };
        let cage = cage_of[square];
        // A different operator on the ambiguous cage often settles it; try that twice
        // before giving the square away. The limit guarantees the loop ends.
        if rerolls[cage] < MAX_REROLLS && cages[cage].squares.len() > 1 {
            rerolls[cage] += 1;
            let squares = std::mem::take(&mut cages[cage].squares);
            cages[cage] = Cage::from_solution(squares, &solution, &mut rng);
            continue;
        }
        // Show that square's digit, and re-label what is left of its cage.
        let old = cages.swap_remove(cage);
        rerolls.swap_remove(cage);
        let rest: Vec<usize> = old.squares.into_iter().filter(|&s| s != square).collect();
        cages.push(Cage::from_solution(vec![square], &solution, &mut rng));
        for group in connected_groups(&rest, size) {
            cages.push(Cage::from_solution(group, &solution, &mut rng));
        }
        rerolls.resize(cages.len(), MAX_REROLLS);
    }
}

/// A Math Sudoku game: cages, the player's entries and the solution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MathSudoku {
    cages: Vec<Cage>,
    cage_of: Vec<usize>,
    grid: EntryGrid,
}

impl MathSudoku {
    /// Smallest grid side.
    pub const MIN_SIZE: usize = 4;
    /// Largest grid side.
    pub const MAX_SIZE: usize = 9;

    /// Start a new puzzle.
    ///
    /// # Arguments
    ///
    /// * `size` - Squares per side, clamped to 4 to 9.
    /// * `seed` - The same seed and size always make the same puzzle.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::math_sudoku::MathSudoku;
    ///
    /// let puzzle = MathSudoku::new(6, 42);
    /// assert_eq!(puzzle.grid().size(), 6);
    /// assert!(!puzzle.cages().is_empty());
    /// ```
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        let size = size.clamp(Self::MIN_SIZE, Self::MAX_SIZE);
        let (cages, solution) = generate(size, seed);
        let cage_of = cage_index(&cages, size * size);
        // Single-square cages start filled in.
        let puzzle = (0..size * size)
            .map(|index| match cages[cage_of[index]].operation {
                Operation::Given => solution[index],
                Operation::Add | Operation::Subtract | Operation::Multiply | Operation::Divide => 0,
            })
            .collect();
        Self {
            cages,
            cage_of,
            grid: EntryGrid::new(size, None, puzzle, solution),
        }
    }

    /// Every cage of the puzzle.
    #[must_use]
    pub fn cages(&self) -> &[Cage] {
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

    /// `Some(false)` when every square of cage `cage` is filled but misses its target,
    /// `Some(true)` when filled and met, and `None` while any square is empty.
    ///
    /// # Panics
    ///
    /// Panics if `cage` is not a cage index.
    #[must_use]
    pub fn cage_status(&self, cage: usize) -> Option<bool> {
        let cage = &self.cages[cage];
        let digits: Option<Vec<u32>> = cage
            .squares
            .iter()
            .map(|&square| self.grid.value(square).map(u32::from))
            .collect();
        digits.map(|digits| cage.is_met_by(digits.into_iter()))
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

    fn is_latin(grid: &[u8], size: usize) -> bool {
        let full = ((1u16 << (size + 1)) - 1) & !1;
        (0..size).all(|line| {
            let row = (0..size).fold(0u16, |mask, c| mask | 1 << grid[line * size + c]);
            let column = (0..size).fold(0u16, |mask, r| mask | 1 << grid[r * size + line]);
            row == full && column == full
        })
    }

    #[test]
    fn latin_squares_are_latin_and_reproducible() {
        for size in MathSudoku::MIN_SIZE..=MathSudoku::MAX_SIZE {
            let square = latin_square(size, &mut StdRng::seed_from_u64(1));

            assert!(is_latin(&square, size), "size {size}");
            assert_eq!(square, latin_square(size, &mut StdRng::seed_from_u64(1)));
        }
    }

    #[test]
    fn cages_partition_the_grid_into_connected_groups() {
        let mut rng = StdRng::seed_from_u64(9);
        let size = 7;

        let cages = random_cages(size, &mut rng, |_, _| true);

        let mut seen: Vec<usize> = cages.iter().flatten().copied().collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..size * size).collect::<Vec<_>>());
        for cage in &cages {
            assert!((1..=4).contains(&cage.len()));
            assert_eq!(connected_groups(cage, size).len(), 1, "{cage:?}");
        }
    }

    #[test]
    fn connected_groups_splits_separated_squares() {
        // In a 4x4 grid, squares 0 and 1 touch; square 3 is apart.
        let mut groups = connected_groups(&[0, 1, 3], 4);
        for group in &mut groups {
            group.sort_unstable();
        }
        groups.sort();

        assert_eq!(groups, [vec![0, 1], vec![3]]);
    }

    #[test]
    fn every_cage_matches_the_solution() {
        for (size, seed) in [(4, 1), (6, 2), (9, 3)] {
            let puzzle = MathSudoku::new(size, seed);
            let grid = puzzle.grid();

            for cage in puzzle.cages() {
                let digits = cage.squares().iter().map(|&s| u32::from(grid.solution(s)));
                assert!(cage.is_met_by(digits), "{cage:?}");
                if matches!(cage.operation(), Operation::Subtract | Operation::Divide) {
                    assert_eq!(cage.squares().len(), 2);
                }
            }
        }
    }

    #[test]
    fn generated_puzzles_have_exactly_one_solution() {
        for size in MathSudoku::MIN_SIZE..=MathSudoku::MAX_SIZE {
            for seed in 0..3 {
                let (cages, solution) = generate(size, seed);
                let cage_of = cage_index(&cages, size * size);

                let found = solutions(size, &cages, &cage_of, 2).expect("settled count");

                assert_eq!(
                    found,
                    std::slice::from_ref(&solution),
                    "size {size}, seed {seed}"
                );
                assert!(is_latin(&solution, size));
            }
        }
    }

    #[test]
    fn given_cages_start_filled() {
        let puzzle = MathSudoku::new(5, 8);

        for (index, cage) in puzzle.cages().iter().enumerate() {
            let given = cage.operation() == Operation::Given;
            assert_eq!(puzzle.grid().is_given(cage.squares()[0]), given);
            assert_eq!(puzzle.cage_status(index).is_some(), given);
        }
    }

    #[test]
    fn cage_status_reports_missed_targets() {
        let mut puzzle = MathSudoku::new(4, 5);
        let (index, cage) = puzzle
            .cages()
            .iter()
            .enumerate()
            .find(|(_, cage)| cage.squares().len() >= 2)
            .map(|(index, cage)| (index, cage.clone()))
            .expect("a 4x4 puzzle has a multi-square cage");
        let size = puzzle.grid().size();

        for &square in cage.squares() {
            let answer = puzzle.grid().solution(square);
            puzzle.grid_mut().set(square, answer).expect("not given");
        }
        assert_eq!(puzzle.cage_status(index), Some(true));
        let square = cage.squares()[0];
        let answer = puzzle.grid().solution(square);
        // Some wrong digit misses the target (for 4/2, the digit 1 would still give 2/1).
        let missed = (1..=u8::try_from(size).expect("small"))
            .filter(|&digit| digit != answer)
            .any(|digit| {
                puzzle.grid_mut().set(square, digit).expect("not given");
                puzzle.cage_status(index) == Some(false)
            });
        assert!(missed);
    }

    #[test]
    fn labels_show_target_and_symbol() {
        let cage = Cage {
            squares: vec![0, 1],
            operation: Operation::Divide,
            target: 3,
        };

        assert_eq!(cage.label(), "3/");
        assert!(cage.is_met_by([6, 2].into_iter()));
        assert!(!cage.is_met_by([5, 2].into_iter()));
    }

    #[test]
    fn sizes_are_clamped() {
        assert_eq!(MathSudoku::new(2, 1).grid().size(), MathSudoku::MIN_SIZE);
        assert_eq!(MathSudoku::new(12, 1).grid().size(), MathSudoku::MAX_SIZE);
    }
}
