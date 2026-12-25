//! Nonograms: fill squares to match row and column clues.
//!
//! Every puzzle offered, built-in or random, is solvable by line logic alone: the solver
//! below settles it one row or column at a time, without guessing. That also proves the
//! solution is unique.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

/// A built-in puzzle: a named picture drawn with `#` (filled) and `.` (empty).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    /// Display name.
    pub name: &'static str,
    /// Rows of the picture, top first; all the same length.
    pub rows: &'static [&'static str],
}

/// The built-in pictures, smallest first.
pub const PICTURES: [Picture; 8] = [
    Picture {
        name: "Heart",
        rows: &[".#.#.", "#####", "#####", ".###.", "..#.."],
    },
    Picture {
        name: "House",
        rows: &["..#..", ".###.", "#####", ".#.#.", ".###."],
    },
    Picture {
        name: "Cup",
        rows: &[
            ".#..#..#..",
            ".#..#..#..",
            "..........",
            "########..",
            "#######.##",
            "#######..#",
            "#######.##",
            ".#####.##.",
            "..###.....",
            "##########",
        ],
    },
    Picture {
        name: "Fish",
        rows: &[
            "..........",
            "....###...",
            "..######.#",
            ".#########",
            "###.######",
            "##########",
            ".#########",
            "..######.#",
            "....###...",
            "..........",
        ],
    },
    Picture {
        name: "Tree",
        rows: &[
            "....##....",
            "...####...",
            "..######..",
            "...####...",
            "..######..",
            ".########.",
            "##########",
            "....##....",
            "....##....",
            "...####...",
        ],
    },
    Picture {
        name: "Boat",
        rows: &[
            ".......#.......",
            ".......##......",
            ".......###.....",
            ".......####....",
            ".......#####...",
            ".......######..",
            ".......#######.",
            ".......#.......",
            ".......#.......",
            "###############",
            ".#############.",
            "..###########..",
            "...#########...",
            "...............",
            "#.#.#.#.#.#.#.#",
        ],
    },
    Picture {
        name: "Mushroom",
        rows: &[
            ".....#####.....",
            "...#########...",
            "..###..####.##.",
            ".####..####..##",
            "###############",
            "###############",
            ".#############.",
            "....#######....",
            "....##.#.##....",
            "....#######....",
            "....#######....",
            "....#######....",
            ".....#####.....",
            "...............",
            "###############",
        ],
    },
    Picture {
        name: "Rocket",
        rows: &[
            ".........##.........",
            "........####........",
            ".......######.......",
            ".......######.......",
            ".......##..##.......",
            ".......##..##.......",
            ".......######.......",
            ".......######.......",
            ".......######.......",
            ".......######.......",
            "......########......",
            ".....##########.....",
            "....###.####.###....",
            "...###..####..###...",
            "...##...####...##...",
            "........#..#........",
            "........####........",
            ".........##.........",
            ".........##.........",
            "....................",
        ],
    },
];

/// Side lengths offered for random puzzles.
pub const RANDOM_SIDES: [usize; 4] = [5, 10, 15, 20];

/// What the player has put in a square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum Mark {
    /// Nothing yet.
    #[default]
    Blank,
    /// Filled in, part of a run.
    Filled,
    /// Marked as known empty.
    Crossed,
}

/// What line logic knows about a square while solving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Known {
    Unknown,
    Filled,
    Empty,
}

/// The run lengths of a line of filled (`true`) and empty squares.
///
/// # Examples
///
/// ```
/// use gameforge_core::nonogram::clue_of;
///
/// assert_eq!(clue_of([true, true, false, true].into_iter()), [2, 1]);
/// assert_eq!(clue_of([false, false].into_iter()), Vec::<usize>::new());
/// ```
pub fn clue_of(line: impl Iterator<Item = bool>) -> Vec<usize> {
    let mut runs = Vec::new();
    let mut current = 0;
    for filled in line {
        if filled {
            current += 1;
        } else if current > 0 {
            runs.push(current);
            current = 0;
        }
    }
    if current > 0 {
        runs.push(current);
    }
    runs
}

/// Settle what can be known about one line from its clue and what is already known.
///
/// Returns `None` if no arrangement of the runs fits the line.
///
/// Dynamic programming: `ahead[i][j]` is whether squares `0..i` can hold exactly the first
/// `j` runs, ending on an empty square or at the start; `behind[i][j]` is whether squares
/// `i..` can hold runs `j..`. A square may be empty if some split of the runs leaves it
/// empty, and filled if some run placement covers it. Both checks take O(length x runs).
fn solve_line(clue: &[usize], line: &[Known]) -> Option<Vec<Known>> {
    let (length, runs) = (line.len(), clue.len());
    // `empties_before[i]` counts squares known empty in `0..i`, so a run can be checked
    // for known-empty squares in O(1).
    let mut empties_before = vec![0; length + 1];
    for (index, known) in line.iter().enumerate() {
        empties_before[index + 1] = empties_before[index] + usize::from(*known == Known::Empty);
    }
    let run_fits = |start: usize, run: usize| {
        let end = start + run;
        end <= length
            && empties_before[end] == empties_before[start]
            && (end == length || line[end] != Known::Filled)
    };
    // Where the next run may start after a run placed at `start`.
    let after = |start: usize, run: usize| (start + run + 1).min(length);

    let mut ahead = vec![vec![false; runs + 1]; length + 1];
    ahead[0][0] = true;
    for index in 0..length {
        for placed in 0..=runs {
            if !ahead[index][placed] {
                continue;
            }
            if line[index] != Known::Filled {
                ahead[index + 1][placed] = true;
            }
            if placed < runs && run_fits(index, clue[placed]) {
                ahead[after(index, clue[placed])][placed + 1] = true;
            }
        }
    }
    let mut behind = vec![vec![false; runs + 1]; length + 1];
    behind[length][runs] = true;
    for index in (0..length).rev() {
        for next in 0..=runs {
            let skip = line[index] != Known::Filled && behind[index + 1][next];
            let place = next < runs
                && run_fits(index, clue[next])
                && behind[after(index, clue[next])][next + 1];
            behind[index][next] = skip || place;
        }
    }
    if !behind[0][0] {
        return None;
    }

    let mut can_be_empty = vec![false; length];
    // Difference array: +1 where a possible run starts covering, -1 where it stops.
    let mut cover = vec![0i32; length + 1];
    for index in 0..length {
        for placed in 0..=runs {
            if !ahead[index][placed] {
                continue;
            }
            if line[index] != Known::Filled && behind[index + 1][placed] {
                can_be_empty[index] = true;
            }
            if placed < runs
                && run_fits(index, clue[placed])
                && behind[after(index, clue[placed])][placed + 1]
            {
                cover[index] += 1;
                cover[index + clue[placed]] -= 1;
                // The separating square after the run is empty in this arrangement.
                if index + clue[placed] < length {
                    can_be_empty[index + clue[placed]] = true;
                }
            }
        }
    }
    let mut covered = 0;
    let settled = (0..length)
        .map(|index| {
            covered += cover[index];
            match (covered > 0, can_be_empty[index]) {
                (true, false) => Known::Filled,
                (false, true) => Known::Empty,
                _ => line[index],
            }
        })
        .collect();
    Some(settled)
}

/// Whether line logic alone settles every square of the puzzle with these clues.
fn line_solvable(row_clues: &[Vec<usize>], column_clues: &[Vec<usize>]) -> bool {
    let (width, height) = (column_clues.len(), row_clues.len());
    let mut grid = vec![Known::Unknown; width * height];
    let mut changed = true;
    while changed {
        changed = false;
        for (row, clue) in row_clues.iter().enumerate() {
            let line = &grid[row * width..(row + 1) * width];
            let Some(settled) = solve_line(clue, line) else {
                return false;
            };
            if settled != line {
                grid[row * width..(row + 1) * width].copy_from_slice(&settled);
                changed = true;
            }
        }
        for (column, clue) in column_clues.iter().enumerate() {
            let line: Vec<Known> = (0..height).map(|row| grid[row * width + column]).collect();
            let Some(settled) = solve_line(clue, &line) else {
                return false;
            };
            if settled != line {
                for (row, known) in settled.into_iter().enumerate() {
                    grid[row * width + column] = known;
                }
                changed = true;
            }
        }
    }
    grid.iter().all(|&known| known != Known::Unknown)
}

/// Row and column clues of a solution grid.
fn clues(solution: &[bool], width: usize) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let height = solution.len() / width;
    let rows = solution
        .chunks(width)
        .map(|row| clue_of(row.iter().copied()))
        .collect();
    let columns = (0..width)
        .map(|column| clue_of((0..height).map(|row| solution[row * width + column])))
        .collect();
    (rows, columns)
}

/// One square's change, kept for undo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Change {
    index: usize,
    before: Mark,
}

/// A Nonogram being played.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nonogram {
    name: String,
    width: usize,
    solution: Vec<bool>,
    row_clues: Vec<Vec<usize>>,
    column_clues: Vec<Vec<usize>>,
    marks: Vec<Mark>,
    /// Undo steps; each is one stroke, which may change many squares.
    history: Vec<Vec<Change>>,
}

impl Nonogram {
    fn from_solution(name: String, width: usize, solution: Vec<bool>) -> Self {
        let (row_clues, column_clues) = clues(&solution, width);
        Self {
            name,
            width,
            marks: vec![Mark::Blank; solution.len()],
            solution,
            row_clues,
            column_clues,
            history: Vec::new(),
        }
    }

    /// Start a built-in picture puzzle.
    #[must_use]
    pub fn from_picture(picture: &Picture) -> Self {
        let width = picture.rows.first().map_or(0, |row| row.len());
        let solution = picture
            .rows
            .iter()
            .flat_map(|row| row.bytes().map(|byte| byte == b'#'))
            .collect();
        Self::from_solution(picture.name.to_owned(), width, solution)
    }

    /// Generate a random `side` x `side` puzzle that line logic can solve.
    ///
    /// # Arguments
    ///
    /// * `side` - Squares per side, clamped to 5 to 20.
    /// * `seed` - The same seed and side always give the same puzzle.
    #[must_use]
    pub fn random(side: usize, seed: u64) -> Self {
        let side = side.clamp(5, 20);
        let mut rng = StdRng::seed_from_u64(seed);
        loop {
            // Dense grids give long runs, which line logic settles quickly.
            let solution: Vec<bool> = (0..side * side).map(|_| rng.random_bool(0.6)).collect();
            let (rows, columns) = clues(&solution, side);
            if line_solvable(&rows, &columns) {
                let name = format!("Random {side}x{side}");
                return Self::from_solution(name, side, solution);
            }
        }
    }

    /// The puzzle's name, such as `Heart` or `Random 10x10`.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Squares across.
    #[must_use]
    pub fn width(&self) -> usize {
        self.width
    }

    /// Squares down.
    #[must_use]
    pub fn height(&self) -> usize {
        self.solution.len() / self.width.max(1)
    }

    /// Run lengths of each row, top first.
    #[must_use]
    pub fn row_clues(&self) -> &[Vec<usize>] {
        &self.row_clues
    }

    /// Run lengths of each column, left first.
    #[must_use]
    pub fn column_clues(&self) -> &[Vec<usize>] {
        &self.column_clues
    }

    /// The player's mark at square `index` (`row * width + column`).
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    #[must_use]
    pub fn mark(&self, index: usize) -> Mark {
        self.marks[index]
    }

    /// Set square `index` to `mark`.
    ///
    /// # Arguments
    ///
    /// * `index` - The square, `row * width + column`.
    /// * `mark` - What to put there.
    /// * `same_stroke` - Join the previous undo step, so a whole drag undoes at once.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the grid.
    pub fn set(&mut self, index: usize, mark: Mark, same_stroke: bool) {
        let before = self.marks[index];
        if before == mark {
            return;
        }
        self.marks[index] = mark;
        let change = Change { index, before };
        match self.history.last_mut() {
            Some(stroke) if same_stroke => stroke.push(change),
            _ => self.history.push(vec![change]),
        }
    }

    /// Whether row `row`'s filled squares match its clue.
    ///
    /// # Panics
    ///
    /// Panics if `row` is outside the grid.
    #[must_use]
    pub fn row_done(&self, row: usize) -> bool {
        let line = self.marks[row * self.width..(row + 1) * self.width].iter();
        clue_of(line.map(|&mark| mark == Mark::Filled)) == self.row_clues[row]
    }

    /// Whether column `column`'s filled squares match its clue.
    ///
    /// # Panics
    ///
    /// Panics if `column` is outside the grid.
    #[must_use]
    pub fn column_done(&self, column: usize) -> bool {
        let line = (0..self.height()).map(|row| self.marks[row * self.width + column]);
        clue_of(line.map(|mark| mark == Mark::Filled)) == self.column_clues[column]
    }

    /// Whether the filled squares are exactly the picture.
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.marks
            .iter()
            .zip(&self.solution)
            .all(|(&mark, &filled)| (mark == Mark::Filled) == filled)
    }

    /// A square to change, with the mark it should have, or `None` once solved: a wrong
    /// mark to put right first (a filled square the picture leaves empty, or a cross on
    /// one it fills), otherwise the first square still to fill.
    #[must_use]
    pub fn hint(&self) -> Option<(usize, Mark)> {
        let mut squares = self.marks.iter().zip(&self.solution).enumerate();
        let wrong = squares
            .clone()
            .find_map(|(index, (&mark, &filled))| match (mark, filled) {
                (Mark::Filled, false) => Some((index, Mark::Crossed)),
                (Mark::Crossed, true) => Some((index, Mark::Filled)),
                _ => None,
            });
        wrong.or_else(|| {
            squares.find_map(|(index, (&mark, &filled))| {
                (filled && mark == Mark::Blank).then_some((index, Mark::Filled))
            })
        })
    }

    /// Whether there is a stroke to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the last stroke.
    pub fn undo(&mut self) {
        for change in self.history.pop().into_iter().flatten().rev() {
            self.marks[change.index] = change.before;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_puts_wrong_marks_right_before_filling_and_following_it_solves() {
        let mut puzzle = Nonogram::random(5, 3);
        let empty = puzzle
            .solution
            .iter()
            .position(|&filled| !filled)
            .expect("a random picture has an empty square");
        puzzle.set(empty, Mark::Filled, false);

        assert_eq!(puzzle.hint(), Some((empty, Mark::Crossed)));
        while let Some((index, mark)) = puzzle.hint() {
            puzzle.set(index, mark, false);
        }
        assert!(puzzle.is_solved());
    }

    fn knowns(text: &str) -> Vec<Known> {
        text.bytes()
            .map(|byte| match byte {
                b'#' => Known::Filled,
                b'x' => Known::Empty,
                _ => Known::Unknown,
            })
            .collect()
    }

    #[test]
    fn line_solver_finds_overlaps() {
        // A run of 4 in 6 squares always covers the middle two.
        assert_eq!(solve_line(&[4], &knowns("......")), Some(knowns("..##..")));
        // Runs that exactly fill the line settle everything.
        assert_eq!(
            solve_line(&[2, 3], &knowns("......")),
            Some(knowns("##x###"))
        );
        // An empty clue empties the line.
        assert_eq!(solve_line(&[], &knowns("...")), Some(knowns("xxx")));
    }

    #[test]
    fn line_solver_uses_known_squares() {
        assert_eq!(solve_line(&[1], &knowns("#....")), Some(knowns("#xxxx")));
        assert_eq!(solve_line(&[2], &knowns("..x..")), Some(knowns("..x..")));
        assert_eq!(solve_line(&[3], &knowns("x.#..")), Some(knowns("x.##.")));
    }

    #[test]
    fn line_solver_rejects_impossible_lines() {
        assert_eq!(solve_line(&[3], &knowns("..x..")), None);
        assert_eq!(solve_line(&[1, 1], &knowns("##...")), None);
        assert_eq!(solve_line(&[4], &knowns("...")), None);
    }

    #[test]
    fn every_picture_is_rectangular_and_line_solvable() {
        for picture in &PICTURES {
            let width = picture.rows[0].len();
            assert!(
                picture.rows.iter().all(|row| row.len() == width),
                "{}",
                picture.name
            );
            let puzzle = Nonogram::from_picture(picture);

            assert!(
                line_solvable(puzzle.row_clues(), puzzle.column_clues()),
                "{} needs guessing",
                picture.name
            );
        }
    }

    #[test]
    fn random_puzzles_match_their_clues_and_are_reproducible() {
        for side in RANDOM_SIDES {
            let puzzle = Nonogram::random(side, 7);

            assert_eq!((puzzle.width(), puzzle.height()), (side, side));
            assert!(line_solvable(puzzle.row_clues(), puzzle.column_clues()));
            assert_eq!(puzzle, Nonogram::random(side, 7));
        }
    }

    #[test]
    fn filling_the_picture_solves_and_completes_every_line() {
        let mut puzzle = Nonogram::from_picture(&PICTURES[0]);
        let solution = puzzle.solution.clone();

        for (index, filled) in solution.into_iter().enumerate() {
            if filled {
                puzzle.set(index, Mark::Filled, false);
            } else {
                puzzle.set(index, Mark::Crossed, false);
            }
        }

        assert!(puzzle.is_solved());
        assert!((0..5).all(|line| puzzle.row_done(line) && puzzle.column_done(line)));
    }

    #[test]
    fn a_stroke_undoes_at_once() {
        let mut puzzle = Nonogram::from_picture(&PICTURES[1]);
        puzzle.set(0, Mark::Filled, false);
        puzzle.set(1, Mark::Filled, true);
        puzzle.set(2, Mark::Filled, true);
        puzzle.set(3, Mark::Crossed, false);

        puzzle.undo();
        assert_eq!(puzzle.mark(3), Mark::Blank);
        assert_eq!(puzzle.mark(2), Mark::Filled);
        puzzle.undo();

        assert!((0..3).all(|index| puzzle.mark(index) == Mark::Blank));
        assert!(!puzzle.can_undo());
    }

    #[test]
    fn setting_the_same_mark_records_nothing() {
        let mut puzzle = Nonogram::from_picture(&PICTURES[0]);

        puzzle.set(4, Mark::Blank, false);

        assert!(!puzzle.can_undo());
    }
}
