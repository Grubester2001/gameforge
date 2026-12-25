//! Kakuro: a crossword of digits. Blocked squares carry the sums of the runs of open
//! squares to their right and below; each run holds different digits 1 to 9 that add up
//! to its sum.
//!
//! Generation:
//!
//! 1. Block the top row, the left column and a random, point-symmetric scatter of
//!    squares, then block any square left in a run of one, until every open square sits
//!    in an across and a down run of two or more, all joined together.
//! 2. Fill the open squares with random digits that never repeat in a run; the sums of
//!    the runs are the clues.
//! 3. Give squares away only until one solution remains. A few fillings are tried and the
//!    one needing the fewest givens is kept.

use rand::rngs::StdRng;
use rand::{Rng, RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::entry::EntryGrid;
use crate::sum_groups::{Group, random_fill, settle};

/// Search nodes one solution count or filling may visit.
const SEARCH_BUDGET: u32 = 20_000;

/// Fillings tried for one pattern; the one needing the fewest givens wins.
const FILLINGS: usize = 6;

/// Share of interior squares blocked at random before runs of one are fixed.
const BLOCK_CHANCE: f64 = 0.22;

/// A run of open squares along a row or column, with the sum its digits must make.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    squares: Vec<usize>,
    sum: u32,
    across: bool,
}

impl Run {
    /// The squares of the run, left to right or top to bottom.
    #[must_use]
    pub fn squares(&self) -> &[usize] {
        &self.squares
    }

    /// The sum the digits must make.
    #[must_use]
    pub const fn sum(&self) -> u32 {
        self.sum
    }

    /// Whether the run goes across (along a row) rather than down.
    #[must_use]
    pub const fn is_across(&self) -> bool {
        self.across
    }

    /// The blocked square holding the run's clue: just left of it, or just above it.
    #[must_use]
    pub fn clue_square(&self, size: usize) -> usize {
        self.squares[0] - if self.across { 1 } else { size }
    }
}

/// The runs of open squares in a grid of `size` squares a side, across runs first.
fn find_runs(blocked: &[bool], size: usize) -> Vec<Vec<(usize, bool)>> {
    // Each line is the list of its squares; a run is a stretch of open squares in it.
    let rows = (0..size).map(|row| ((0..size).map(|c| row * size + c).collect::<Vec<_>>(), true));
    let columns = (0..size).map(|column| ((0..size).map(|r| r * size + column).collect(), false));
    let mut runs = Vec::new();
    for (line, across) in rows.chain(columns) {
        for stretch in line.split(|&square| blocked[square]) {
            if !stretch.is_empty() {
                runs.push(stretch.iter().map(|&square| (square, across)).collect());
            }
        }
    }
    runs
}

/// A random pattern of blocked squares where every run has two to nine squares and the
/// open squares are joined together; `None` if this attempt came out too sparse.
fn random_pattern<R: Rng + ?Sized>(size: usize, rng: &mut R) -> Option<Vec<bool>> {
    let mut blocked: Vec<bool> = (0..size * size)
        .map(|index| index < size || index % size == 0)
        .collect();
    // Turning the interior half a turn maps (row, column) to (size - row, size - column).
    let mirror = |index: usize| (size - index / size) * size + (size - index % size);
    // The interior: every square below the top row and right of the left column.
    for index in (size..size * size).filter(|&index| index % size != 0) {
        if index <= mirror(index) && rng.random_bool(BLOCK_CHANCE) {
            blocked[index] = true;
            blocked[mirror(index)] = true;
        }
    }
    // Block squares left alone in a run until none are.
    loop {
        let lonely: Vec<usize> = find_runs(&blocked, size)
            .into_iter()
            .filter(|run| run.len() == 1)
            .map(|run| run[0].0)
            .collect();
        if lonely.is_empty() {
            break;
        }
        for square in lonely {
            blocked[square] = true;
            blocked[mirror(square)] = true;
        }
    }
    let open: Vec<usize> = (0..size * size).filter(|&index| !blocked[index]).collect();
    let interior = (size - 1) * (size - 1);
    (open.len() * 2 >= interior && is_joined(&blocked, &open, size)).then_some(blocked)
}

/// Whether the `open` squares form one group through shared edges.
fn is_joined(blocked: &[bool], open: &[usize], size: usize) -> bool {
    let Some(&start) = open.first() else {
        return false;
    };
    let mut seen = vec![false; blocked.len()];
    let mut stack = vec![start];
    seen[start] = true;
    let mut reached = 1;
    while let Some(square) = stack.pop() {
        let (row, column) = (square / size, square % size);
        let neighbors = [
            (row > 0).then(|| square - size),
            (row + 1 < size).then(|| square + size),
            (column > 0).then(|| square - 1),
            (column + 1 < size).then(|| square + 1),
        ];
        for next in neighbors.into_iter().flatten() {
            if !blocked[next] && !seen[next] {
                seen[next] = true;
                reached += 1;
                stack.push(next);
            }
        }
    }
    reached == open.len()
}

/// Runs, givens and solution of a new puzzle with exactly one solution.
fn generate(size: usize, seed: u64) -> (Vec<Run>, Vec<u8>, Vec<u8>) {
    let mut rng = StdRng::seed_from_u64(seed);
    loop {
        let Some(blocked) = random_pattern(size, &mut rng) else {
            continue;
        };
        let shapes: Vec<Group> = find_runs(&blocked, size)
            .into_iter()
            .map(|run| Group {
                squares: run.into_iter().map(|(square, _)| square).collect(),
                sum: None,
            })
            .collect();
        let best = (0..FILLINGS)
            .filter_map(|_| {
                let solution = random_fill(size * size, &shapes, SEARCH_BUDGET, &mut rng)?;
                let groups: Vec<Group> = shapes
                    .iter()
                    .map(|shape| Group {
                        squares: shape.squares.clone(),
                        sum: Some(shape.squares.iter().map(|&s| u32::from(solution[s])).sum()),
                    })
                    .collect();
                let givens = settle(&groups, &solution, SEARCH_BUDGET, &mut rng);
                Some((groups, givens, solution))
            })
            .min_by_key(|(_, givens, _)| givens.iter().filter(|&&digit| digit != 0).count());
        if let Some((groups, givens, solution)) = best {
            let runs = groups
                .into_iter()
                .map(|group| Run {
                    // Across runs step by one square; down runs by a row.
                    across: group
                        .squares
                        .get(1)
                        .is_some_and(|&s| s == group.squares[0] + 1),
                    squares: group.squares,
                    sum: group.sum.unwrap_or_default(),
                })
                .collect();
            return (runs, givens, solution);
        }
    }
}

/// A Kakuro game: runs, the player's entries and the solution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kakuro {
    runs: Vec<Run>,
    grid: EntryGrid,
}

impl Kakuro {
    /// The grid sizes offered, clue row and column included. Larger grids have long runs
    /// whose sums can be made in many ways, and need many squares given away.
    pub const SIZES: [usize; 3] = [6, 8, 9];

    /// Start a new puzzle.
    ///
    /// # Arguments
    ///
    /// * `size` - Squares per side, including the top row and left column of clues;
    ///   clamped to 6 to 9.
    /// * `seed` - The same seed and size always make the same puzzle.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::kakuro::Kakuro;
    ///
    /// let puzzle = Kakuro::new(8, 3);
    /// assert_eq!(puzzle.grid().size(), 8);
    /// assert!(puzzle.grid().is_blocked(0), "the corner holds no clue and no digit");
    /// ```
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        let size = size.clamp(Self::SIZES[0], Self::SIZES[2]);
        let (runs, givens, solution) = generate(size, seed);
        Self {
            runs,
            grid: EntryGrid::with_runs(size, givens, solution),
        }
    }

    /// Every run of the puzzle.
    #[must_use]
    pub fn runs(&self) -> &[Run] {
        &self.runs
    }

    /// `Some(false)` when every square of run `run` is filled but the digits repeat or
    /// miss its sum, `Some(true)` when filled and right, and `None` while any is empty.
    ///
    /// # Panics
    ///
    /// Panics if `run` is not a run index.
    #[must_use]
    pub fn run_status(&self, run: usize) -> Option<bool> {
        let run = &self.runs[run];
        let digits: Option<Vec<u8>> = run
            .squares
            .iter()
            .map(|&square| self.grid.value(square))
            .collect();
        digits.map(|digits| {
            let seen = digits.iter().fold(0u16, |seen, &digit| seen | 1 << digit);
            let sum: u32 = digits.iter().map(|&digit| u32::from(digit)).sum();
            seen.count_ones() as usize == digits.len() && sum == run.sum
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
    fn patterns_have_runs_of_two_or_more_all_joined() {
        let mut rng = StdRng::seed_from_u64(5);
        let mut made = 0;
        while made < 10 {
            let Some(blocked) = random_pattern(10, &mut rng) else {
                continue;
            };
            made += 1;
            assert!(
                (0..10).all(|i| blocked[i] && blocked[i * 10]),
                "clue row and column"
            );
            let runs = find_runs(&blocked, 10);
            assert!(runs.iter().all(|run| (2..=9).contains(&run.len())));
            // Every open square is in exactly one across and one down run.
            for square in (0..100).filter(|&square| !blocked[square]) {
                let count = runs
                    .iter()
                    .filter(|run| run.iter().any(|&(s, _)| s == square));
                assert_eq!(count.count(), 2);
            }
        }
    }

    #[test]
    fn generated_puzzles_have_exactly_one_solution() {
        for (size, seed) in [(6, 1), (8, 2), (9, 3)] {
            let puzzle = Kakuro::new(size, seed);
            let groups: Vec<Group> = puzzle
                .runs()
                .iter()
                .map(|run| Group {
                    squares: run.squares().to_vec(),
                    sum: Some(run.sum()),
                })
                .collect();
            let grid = puzzle.grid();
            let givens: Vec<u8> = (0..size * size)
                .map(|index| {
                    if grid.is_given(index) {
                        grid.solution(index)
                    } else {
                        0
                    }
                })
                .collect();
            let solution: Vec<u8> = (0..size * size).map(|index| grid.solution(index)).collect();

            let found = crate::sum_groups::solutions(size * size, &groups, &givens, 2, 100_000)
                .expect("settled");

            assert_eq!(found, [solution], "size {size}");
        }
    }

    #[test]
    fn clues_sit_left_of_across_runs_and_above_down_runs() {
        let puzzle = Kakuro::new(8, 4);
        let grid = puzzle.grid();
        for run in puzzle.runs() {
            assert!(grid.is_blocked(run.clue_square(8)));
            let total: u32 = run
                .squares()
                .iter()
                .map(|&s| u32::from(grid.solution(s)))
                .sum();
            assert_eq!(total, run.sum());
            let step = if run.is_across() { 1 } else { 8 };
            assert!(
                run.squares()
                    .windows(2)
                    .all(|pair| pair[1] == pair[0] + step)
            );
        }
    }

    #[test]
    fn run_status_reports_full_runs() {
        let mut puzzle = Kakuro::new(6, 7);
        let (index, run) = puzzle
            .runs()
            .iter()
            .enumerate()
            .find(|(_, run)| run.squares().iter().all(|&s| !puzzle.grid().is_given(s)))
            .map(|(index, run)| (index, run.clone()))
            .expect("an open run");
        assert_eq!(puzzle.run_status(index), None);
        for &square in run.squares() {
            let answer = puzzle.grid().solution(square);
            puzzle.grid_mut().set(square, answer).expect("open");
        }
        assert_eq!(puzzle.run_status(index), Some(true));
        let first = run.squares()[0];
        let wrong = puzzle.grid().solution(first) % 9 + 1;
        puzzle.grid_mut().set(first, wrong).expect("open");
        assert_eq!(puzzle.run_status(index), Some(false));
    }
}
