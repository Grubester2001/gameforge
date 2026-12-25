//! Slitherlink: draw one closed loop along the edges of a grid so each numbered cell has
//! that many of its four sides on the loop.
//!
//! A loop splits the cells into inside and outside, and a cell's number counts the
//! neighbors on the other side of the line (cells past the edge of the grid are outside).
//! The boundary is one simple loop exactly when the inside cells are joined, every
//! outside cell reaches the edge of the grid through outside cells, and no 2 x 2 block is
//! a checkerboard (which would make the loop touch itself at a corner). The generator
//! grows such a region at random, writes every cell's count, then removes numbers in
//! random order while the solver still finds only one loop.

use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Search nodes one solution count may visit; a count that runs out keeps its number.
const SEARCH_BUDGET: u32 = 200_000;

/// Share of the cells the generated loop encloses.
const INSIDE_SHARE: f64 = 0.45;

/// What the player has marked on an edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum Mark {
    /// Nothing decided.
    #[default]
    Empty,
    /// Part of the loop.
    Line,
    /// Ruled out of the loop.
    Cross,
}

/// Why an edit was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EdgeError {
    /// The edge index is past the last edge.
    #[error("edge {0} is not on the board")]
    NoSuchEdge(usize),
}

/// The edges of a `size` x `size` grid: the horizontal ones row by row (`size + 1` rows
/// of `size`), then the vertical ones (`size` rows of `size + 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Edges {
    size: usize,
}

impl Edges {
    /// How many edges there are.
    #[must_use]
    pub const fn count(self) -> usize {
        2 * self.size * (self.size + 1)
    }

    /// The horizontal edge above cell row `row` (0 to `size`), column `column`.
    #[must_use]
    pub const fn horizontal(self, row: usize, column: usize) -> usize {
        row * self.size + column
    }

    /// The vertical edge left of cell column `column` (0 to `size`), row `row`.
    #[must_use]
    pub const fn vertical(self, row: usize, column: usize) -> usize {
        self.size * (self.size + 1) + row * (self.size + 1) + column
    }

    /// The two grid points (as (column, row) of the corner lattice) an edge joins.
    #[must_use]
    pub const fn ends(self, edge: usize) -> ((usize, usize), (usize, usize)) {
        let horizontal = self.size * (self.size + 1);
        if edge < horizontal {
            let (row, column) = (edge / self.size, edge % self.size);
            ((column, row), (column + 1, row))
        } else {
            let edge = edge - horizontal;
            let (row, column) = (edge / (self.size + 1), edge % (self.size + 1));
            ((column, row), (column, row + 1))
        }
    }

    /// The four sides of cell `cell`: top, bottom, left, right.
    #[must_use]
    pub const fn sides(self, cell: usize) -> [usize; 4] {
        let (row, column) = (cell / self.size, cell % self.size);
        [
            self.horizontal(row, column),
            self.horizontal(row + 1, column),
            self.vertical(row, column),
            self.vertical(row, column + 1),
        ]
    }
}

/// Whether cell `(row, column)` is inside, counting cells past the edge as outside.
fn inside_at(inside: &[Option<bool>], size: usize, row: isize, column: isize) -> Option<bool> {
    let in_grid =
        (0..size.cast_signed()).contains(&row) && (0..size.cast_signed()).contains(&column);
    if in_grid {
        inside[row.cast_unsigned() * size + column.cast_unsigned()]
    } else {
        Some(false)
    }
}

/// The four neighbors of `cell` as (row, column), possibly past the edge.
fn neighbor_spots(cell: usize, size: usize) -> [(isize, isize); 4] {
    let (row, column) = ((cell / size).cast_signed(), (cell % size).cast_signed());
    [
        (row - 1, column),
        (row + 1, column),
        (row, column - 1),
        (row, column + 1),
    ]
}

/// Whether the number at `cell` can still be met: the neighbors decided to differ from it
/// are not too many, and with the undecided ones could be enough.
fn clue_holds(inside: &[Option<bool>], size: usize, clues: &[Option<u8>], cell: usize) -> bool {
    let (Some(clue), Some(here)) = (clues[cell], inside[cell]) else {
        return true;
    };
    let (mut differ, mut open) = (0u8, 0u8);
    for (row, column) in neighbor_spots(cell, size) {
        match inside_at(inside, size, row, column) {
            Some(there) => differ += u8::from(there != here),
            None => open += 1,
        }
    }
    differ <= clue && clue <= differ + open
}

/// Whether the 2 x 2 block with `cell` at its bottom right is a checkerboard.
fn is_checkerboard(inside: &[Option<bool>], size: usize, cell: usize) -> bool {
    let (row, column) = (cell / size, cell % size);
    if row == 0 || column == 0 {
        return false;
    }
    let at = |r: usize, c: usize| inside[r * size + c];
    match (
        at(row - 1, column - 1),
        at(row - 1, column),
        at(row, column - 1),
        at(row, column),
    ) {
        (Some(a), Some(b), Some(c), Some(d)) => a == d && b == c && a != b,
        _ => false,
    }
}

/// Whether every cell with `want` status is reached from the seeds: for the inside, from
/// any one inside cell; for the outside, from the cells along the edge of the grid.
fn all_reached(inside: &[bool], size: usize, want: bool) -> bool {
    let mut seen = vec![false; inside.len()];
    let mut stack: Vec<usize> = if want {
        inside.iter().position(|&cell| cell).into_iter().collect()
    } else {
        (0..inside.len())
            .filter(|&cell| {
                let (row, column) = (cell / size, cell % size);
                !inside[cell] && (row == 0 || column == 0 || row == size - 1 || column == size - 1)
            })
            .collect()
    };
    for &cell in &stack {
        seen[cell] = true;
    }
    while let Some(cell) = stack.pop() {
        for (row, column) in neighbor_spots(cell, size) {
            let in_grid =
                (0..size.cast_signed()).contains(&row) && (0..size.cast_signed()).contains(&column);
            if !in_grid {
                continue;
            }
            let next = row.cast_unsigned() * size + column.cast_unsigned();
            if inside[next] == want && !seen[next] {
                seen[next] = true;
                stack.push(next);
            }
        }
    }
    (0..inside.len()).all(|cell| inside[cell] != want || seen[cell])
}

/// Whether the inside cells make one simple loop: some inside, all joined, and every
/// outside cell reaching the edge. (Checkerboards are ruled out as cells are set.)
fn is_one_loop(inside: &[bool], size: usize) -> bool {
    inside.contains(&true) && all_reached(inside, size, true) && all_reached(inside, size, false)
}

/// Count loops matching `clues`, up to `limit`, cell by cell in reading order. `None` if
/// the budget ran out first.
fn count_solutions(clues: &[Option<u8>], size: usize, limit: usize) -> Option<usize> {
    struct Search<'a> {
        clues: &'a [Option<u8>],
        size: usize,
        inside: Vec<Option<bool>>,
        found: usize,
        limit: usize,
        budget: u32,
    }
    impl Search<'_> {
        fn run(&mut self, cell: usize) {
            if self.found >= self.limit || self.budget == 0 {
                return;
            }
            self.budget -= 1;
            if cell == self.inside.len() {
                let full: Vec<bool> = self.inside.iter().map(|&c| c == Some(true)).collect();
                self.found += usize::from(is_one_loop(&full, self.size));
                return;
            }
            for status in [false, true] {
                self.inside[cell] = Some(status);
                let size = self.size;
                // The cell itself, the neighbors it just touched, and the checkerboard
                // ending here must all still be possible.
                let touched = neighbor_spots(cell, size)
                    .into_iter()
                    .filter(|&(row, column)| {
                        (0..size.cast_signed()).contains(&row)
                            && (0..size.cast_signed()).contains(&column)
                    })
                    .map(|(row, column)| row.cast_unsigned() * size + column.cast_unsigned());
                let fine = clue_holds(&self.inside, size, self.clues, cell)
                    && touched
                        .clone()
                        .all(|other| clue_holds(&self.inside, size, self.clues, other))
                    && !is_checkerboard(&self.inside, size, cell);
                if fine {
                    self.run(cell + 1);
                }
            }
            self.inside[cell] = None;
        }
    }
    let mut search = Search {
        clues,
        size,
        inside: vec![None; size * size],
        found: 0,
        limit,
        budget: SEARCH_BUDGET,
    };
    search.run(0);
    (search.found >= limit || search.budget > 0).then_some(search.found)
}

/// Grow a random region whose boundary is one simple loop.
fn random_region(size: usize, rng: &mut StdRng) -> Vec<bool> {
    let cells = size * size;
    let mut inside = vec![false; cells];
    inside[rng.random_range(0..cells)] = true;
    // Precision loss is irrelevant: grids have at most 100 cells.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let target = ((cells as f64) * INSIDE_SHARE) as usize;
    let mut stalled = 0;
    while inside.iter().filter(|&&cell| cell).count() < target && stalled < cells * 4 {
        // A random outside cell beside the region.
        let mut statuses: Vec<Option<bool>> = inside.iter().map(|&cell| Some(cell)).collect();
        let frontier: Vec<usize> = (0..cells)
            .filter(|&cell| {
                !inside[cell]
                    && neighbor_spots(cell, size)
                        .into_iter()
                        .any(|(row, column)| inside_at(&statuses, size, row, column) == Some(true))
            })
            .collect();
        let Some(&cell) = frontier.choose(rng) else {
            break;
        };
        inside[cell] = true;
        statuses[cell] = Some(true);
        let pinches = (0..cells).any(|block| is_checkerboard(&statuses, size, block));
        if pinches || !all_reached(&inside, size, false) {
            inside[cell] = false;
            stalled += 1;
        }
    }
    inside
}

/// The numbers for `inside`: how many neighbors of each cell lie across the loop.
fn counts(inside: &[bool], size: usize) -> Vec<Option<u8>> {
    let statuses: Vec<Option<bool>> = inside.iter().map(|&cell| Some(cell)).collect();
    (0..inside.len())
        .map(|cell| {
            let differ = neighbor_spots(cell, size)
                .into_iter()
                .filter(|&(row, column)| inside_at(&statuses, size, row, column) != statuses[cell])
                .count();
            u8::try_from(differ).ok()
        })
        .collect()
}

/// A new puzzle's numbers (`None` where blank) and the loop's edges.
fn generate(size: usize, seed: u64) -> (Vec<Option<u8>>, Vec<bool>) {
    let mut rng = StdRng::seed_from_u64(seed);
    let inside = random_region(size, &mut rng);
    let mut clues = counts(&inside, size);
    let mut order: Vec<usize> = (0..size * size).collect();
    order.shuffle(&mut rng);
    for cell in order {
        let kept = clues[cell].take();
        if count_solutions(&clues, size, 2) != Some(1) {
            clues[cell] = kept;
        }
    }
    let edges = Edges { size };
    let mut loop_edges = vec![false; edges.count()];
    for cell in (0..size * size).filter(|&cell| inside[cell]) {
        // Each side of an inside cell is on the loop unless the cell beyond is inside too;
        // toggling every side of every inside cell leaves exactly those.
        for side in edges.sides(cell) {
            loop_edges[side] ^= true;
        }
    }
    (clues, loop_edges)
}

/// One edit, kept for undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Edit {
    edge: usize,
    before: Mark,
}

/// A Slitherlink game: the numbers, the hidden loop and the player's marks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slitherlink {
    edges: Edges,
    clues: Vec<Option<u8>>,
    solution: Vec<bool>,
    marks: Vec<Mark>,
    history: Vec<Edit>,
}

impl Slitherlink {
    /// The grid sizes offered, in cells per side.
    pub const SIZES: [usize; 3] = [5, 7, 10];

    /// Start a new puzzle.
    ///
    /// # Arguments
    ///
    /// * `size` - Cells per side, clamped to 5 to 10.
    /// * `seed` - The same seed and size always make the same puzzle.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::slitherlink::Slitherlink;
    ///
    /// let puzzle = Slitherlink::new(5, 1);
    /// assert_eq!(puzzle.size(), 5);
    /// assert!(!puzzle.is_solved());
    /// ```
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        let size = size.clamp(Self::SIZES[0], Self::SIZES[2]);
        let (clues, solution) = generate(size, seed);
        let edges = Edges { size };
        Self {
            edges,
            clues,
            marks: vec![Mark::Empty; edges.count()],
            solution,
            history: Vec::new(),
        }
    }

    /// Cells per side.
    #[must_use]
    pub const fn size(&self) -> usize {
        self.edges.size
    }

    /// How the edges are numbered.
    #[must_use]
    pub const fn edges(&self) -> Edges {
        self.edges
    }

    /// The number in `cell`, if it shows one.
    ///
    /// # Panics
    ///
    /// Panics if `cell` is outside the grid.
    #[must_use]
    pub fn clue(&self, cell: usize) -> Option<u8> {
        self.clues[cell]
    }

    /// The player's mark on `edge`.
    ///
    /// # Panics
    ///
    /// Panics if `edge` is not on the board.
    #[must_use]
    pub fn mark(&self, edge: usize) -> Mark {
        self.marks[edge]
    }

    /// Lines drawn around `cell`.
    #[must_use]
    pub fn lines_around(&self, cell: usize) -> u8 {
        let lines = self
            .edges
            .sides(cell)
            .iter()
            .filter(|&&side| self.marks[side] == Mark::Line)
            .count();
        u8::try_from(lines).unwrap_or(4)
    }

    /// Whether `cell`'s number is broken: more lines than it allows, or all four sides
    /// decided and the lines short of it.
    #[must_use]
    pub fn clue_broken(&self, cell: usize) -> bool {
        let Some(clue) = self.clues[cell] else {
            return false;
        };
        let sides = self.edges.sides(cell);
        let lines = self.lines_around(cell);
        let decided = sides.iter().all(|&side| self.marks[side] != Mark::Empty);
        lines > clue || (decided && lines < clue)
    }

    /// Set `edge` to `mark`.
    ///
    /// # Errors
    ///
    /// Returns [`EdgeError::NoSuchEdge`] for an edge past the last.
    pub fn set(&mut self, edge: usize, mark: Mark) -> Result<(), EdgeError> {
        let before = *self.marks.get(edge).ok_or(EdgeError::NoSuchEdge(edge))?;
        if before != mark {
            self.history.push(Edit { edge, before });
            self.marks[edge] = mark;
        }
        Ok(())
    }

    /// Fix one edge that differs from the loop: draw a missing line, or cross out a wrong
    /// one. Returns the edge, or `None` once every line is right.
    pub fn hint(&mut self) -> Option<usize> {
        let missing = (0..self.marks.len())
            .find(|&edge| self.solution[edge] && self.marks[edge] != Mark::Line);
        let wrong = || {
            (0..self.marks.len())
                .find(|&edge| !self.solution[edge] && self.marks[edge] == Mark::Line)
        };
        let edge = missing.or_else(wrong)?;
        let mark = if self.solution[edge] {
            Mark::Line
        } else {
            Mark::Cross
        };
        self.set(edge, mark).ok()?;
        Some(edge)
    }

    /// Whether the lines drawn are exactly the loop.
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.marks
            .iter()
            .zip(&self.solution)
            .all(|(&mark, &on_loop)| (mark == Mark::Line) == on_loop)
    }

    /// Whether there is an edit to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the last edit, if any.
    pub fn undo(&mut self) {
        if let Some(edit) = self.history.pop() {
            self.marks[edit.edge] = edit.before;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edges_are_numbered_without_overlap() {
        let edges = Edges { size: 3 };
        assert_eq!(edges.count(), 24);
        assert_eq!(edges.sides(4), [4, 7, 17, 18]);
        assert_eq!(edges.ends(edges.horizontal(1, 2)), ((2, 1), (3, 1)));
        assert_eq!(edges.ends(edges.vertical(2, 3)), ((3, 2), (3, 3)));
        let mut all: Vec<usize> = (0..9).flat_map(|cell| edges.sides(cell)).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 24);
    }

    #[test]
    fn regions_bound_one_loop() {
        let mut rng = StdRng::seed_from_u64(3);
        for size in Slitherlink::SIZES {
            let inside = random_region(size, &mut rng);
            assert!(is_one_loop(&inside, size));
            let statuses: Vec<Option<bool>> = inside.iter().map(|&c| Some(c)).collect();
            assert!((0..size * size).all(|cell| !is_checkerboard(&statuses, size, cell)));
        }
    }

    #[test]
    fn a_ring_is_not_one_loop() {
        // A 3x3 ring of inside cells around an outside hole draws two loops.
        let mut inside = vec![false; 25];
        for cell in [6, 7, 8, 11, 13, 16, 17, 18] {
            inside[cell] = true;
        }
        assert!(!is_one_loop(&inside, 5));
        inside[12] = true;
        assert!(is_one_loop(&inside, 5));
    }

    #[test]
    fn puzzles_have_one_loop_matching_their_numbers() {
        for (size, seed) in [(5, 1), (7, 2)] {
            let (clues, solution) = generate(size, seed);
            assert_eq!(count_solutions(&clues, size, 2), Some(1));
            let edges = Edges { size };
            for (cell, clue) in clues.iter().enumerate() {
                if let Some(clue) = *clue {
                    let lines = edges
                        .sides(cell)
                        .iter()
                        .filter(|&&side| solution[side])
                        .count();
                    assert_eq!(usize::from(clue), lines);
                }
            }
            assert!(
                clues.iter().any(Option::is_none),
                "some numbers were removed"
            );
        }
    }

    #[test]
    fn hints_and_undo_reach_and_leave_the_solution() {
        let mut puzzle = Slitherlink::new(5, 4);
        let first_line = (0..puzzle.edges().count())
            .find(|&edge| !puzzle.solution[edge])
            .expect("not every edge is on the loop");
        puzzle.set(first_line, Mark::Line).expect("on the board");

        while puzzle.hint().is_some() {}

        assert!(puzzle.is_solved());
        assert_eq!(
            puzzle.mark(first_line),
            Mark::Cross,
            "the wrong line was crossed out"
        );
        assert!((0..25).all(|cell| !puzzle.clue_broken(cell)));
        puzzle.undo();
        assert!(!puzzle.is_solved());
        assert_eq!(
            puzzle.set(10_000, Mark::Line),
            Err(EdgeError::NoSuchEdge(10_000))
        );
    }
}
