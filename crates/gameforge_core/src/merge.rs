//! Number Merge: slide every tile on the board at once; two equal tiles that meet join into
//! one worth double, and a new small tile appears after each move. Reach the target tile to
//! win; the game ends when no slide changes the board.
//!
//! Tiles are stored as exponents: 1 is a 2, 2 is a 4, 11 is the 2048 target, and 0 is an
//! empty square. That keeps a tile in one byte and makes "equal tiles join" an increment.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

pub use crate::sliding::Direction;

/// Side lengths the player can pick, smallest first.
pub const SIZES: [usize; 3] = [4, 5, 6];

/// The largest board side, which sizes the fixed cell array.
const MAX_SIZE: usize = 6;

/// Squares in the fixed cell array; boards smaller than the maximum use a prefix of it.
const MAX_CELLS: usize = MAX_SIZE * MAX_SIZE;

/// The exponent of the winning tile: 2 to the 11th is 2048.
pub const TARGET: u8 = 11;

/// Chance that a new tile is a 4 rather than a 2.
const FOUR_CHANCE: f64 = 0.1;

/// Player moves the hint looks ahead, each followed by every possible new 2.
const HINT_DEPTH: u32 = 2;

/// Above this many empty squares, the hint's chance nodes sample only this many of them
/// (spread evenly) so a nearly empty 6x6 board stays as quick as a crowded 4x4 one.
const CHANCE_SAMPLES: usize = 8;

/// All four directions, in the order the hint breaks ties.
const DIRECTIONS: [Direction; 4] = [
    Direction::Left,
    Direction::Up,
    Direction::Right,
    Direction::Down,
];

/// A board: a fixed array of exponents, of which the first `size * size` are in use.
///
/// It is `Copy` (a 37-byte value), so the hint search copies boards freely instead of
/// allocating, the way Python code might copy a small tuple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Grid {
    size: u8,
    // serde only derives arrays of up to 32 items itself; `BigArray` handles longer ones.
    #[serde(with = "BigArray")]
    cells: [u8; MAX_CELLS],
}

impl Grid {
    const fn empty(size: usize) -> Self {
        // Clamped to SIZES, so the cast cannot truncate.
        #[allow(clippy::cast_possible_truncation)]
        let size = size as u8;
        Self {
            size,
            cells: [0; MAX_CELLS],
        }
    }

    const fn side(self) -> usize {
        self.size as usize
    }

    fn cells(&self) -> &[u8] {
        &self.cells[..self.side() * self.side()]
    }

    /// The cell index of square `step` along line `line` when sliding toward `direction`:
    /// step 0 is the square tiles slide toward.
    const fn index(self, direction: Direction, line: usize, step: usize) -> usize {
        let last = self.side() - 1;
        let size = self.side();
        match direction {
            Direction::Left => line * size + step,
            Direction::Right => line * size + last - step,
            Direction::Up => step * size + line,
            Direction::Down => (last - step) * size + line,
        }
    }

    /// Slide every tile toward `direction`, joining equal pairs once each.
    ///
    /// # Returns
    ///
    /// The points scored (the sum of the joined tiles), or `None` when nothing moved.
    fn shift(&mut self, direction: Direction) -> Option<u64> {
        let size = self.side();
        let mut moved = false;
        let mut points = 0;
        for line in 0..size {
            let mut packed = [0u8; MAX_SIZE];
            let mut len = 0;
            // Whether `packed[len - 1]` is already a joined tile, which may not join again.
            let mut last_joined = false;
            for step in 0..size {
                let tile = self.cells[self.index(direction, line, step)];
                if tile == 0 {
                    continue;
                }
                if len > 0 && !last_joined && packed[len - 1] == tile {
                    packed[len - 1] += 1;
                    points += 1u64 << packed[len - 1];
                    last_joined = true;
                } else {
                    packed[len] = tile;
                    len += 1;
                    last_joined = false;
                }
            }
            for (step, &tile) in packed[..size].iter().enumerate() {
                let index = self.index(direction, line, step);
                moved |= self.cells[index] != tile;
                self.cells[index] = tile;
            }
        }
        moved.then_some(points)
    }

    /// The number of empty squares. At most 36 bytes, so a plain count beats pulling in a
    /// SIMD byte-counting crate.
    #[allow(clippy::naive_bytecount)]
    fn empty_count(&self) -> usize {
        self.cells().iter().filter(|&&tile| tile == 0).count()
    }

    fn can_move(self) -> bool {
        let size = self.side();
        let cells = self.cells();
        cells.contains(&0)
            || (0..cells.len()).any(|index| {
                let tile = cells[index];
                (index % size + 1 < size && cells[index + 1] == tile)
                    || (index + size < cells.len() && cells[index + size] == tile)
            })
    }

    /// How promising the board looks for the hint: empty squares, rows and columns that
    /// rise steadily toward one end, and neighbors close in value all score well.
    fn evaluate(self) -> f32 {
        const EMPTY_WEIGHT: f32 = 2.7;
        const SMOOTH_WEIGHT: f32 = 0.1;
        let size = self.side();
        let cells = self.cells();
        // Exact: at most 36 empty squares.
        #[allow(clippy::cast_precision_loss)]
        let empty = self.empty_count() as f32;
        let mut monotony = 0.0;
        let mut roughness = 0.0;
        for direction in [Direction::Left, Direction::Up] {
            for line in 0..size {
                let (mut rising, mut falling) = (0.0, 0.0);
                for step in 1..size {
                    let before = f32::from(cells[self.index(direction, line, step - 1)]);
                    let after = f32::from(cells[self.index(direction, line, step)]);
                    if after > before {
                        rising += after - before;
                    } else {
                        falling += before - after;
                    }
                    if before > 0.0 && after > 0.0 {
                        roughness += (after - before).abs();
                    }
                }
                monotony += f32::min(rising, falling);
            }
        }
        EMPTY_WEIGHT * empty - monotony - SMOOTH_WEIGHT * roughness
    }

    /// The value of the best move from here looking `depth` moves ahead, or `None` when no
    /// move is possible.
    fn best_move(self, depth: u32) -> Option<(Direction, f32)> {
        DIRECTIONS
            .into_iter()
            .filter_map(|direction| {
                let mut next = self;
                next.shift(direction)?;
                Some((direction, next.chance_value(depth)))
            })
            // `max_by` keeps the last of equals; reversing keeps the first in DIRECTIONS.
            .rev()
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The average value over the squares a new 2 could appear in.
    fn chance_value(self, depth: u32) -> f32 {
        let empties: Vec<usize> = (0..self.cells().len())
            .filter(|&index| self.cells[index] == 0)
            .collect();
        if depth <= 1 || empties.is_empty() {
            return self.evaluate();
        }
        let stride = empties.len().div_ceil(CHANCE_SAMPLES);
        let sampled = empties.iter().step_by(stride);
        let count = sampled.len();
        let total: f32 = sampled
            .map(|&index| {
                let mut next = self;
                next.cells[index] = 1;
                // A dead end is worth far less than any live board.
                next.best_move(depth - 1).map_or(-1e6, |(_, value)| value)
            })
            .sum();
        // Exact: at most 8 samples.
        #[allow(clippy::cast_precision_loss)]
        let count = count as f32;
        total / count
    }
}

/// One game of Number Merge.
#[derive(Debug, Serialize, Deserialize)]
pub struct NumberMerge {
    grid: Grid,
    score: u64,
    /// The highest score of any game on this save, carried across new games.
    best: u64,
    moves: u32,
    /// The square of the newest tile, for the board to highlight.
    spawned: Option<usize>,
    /// Boards and scores before each move, for undo.
    history: Vec<(Grid, u64)>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl NumberMerge {
    /// Start a `size` x `size` game with two tiles placed by `seed`.
    ///
    /// # Arguments
    ///
    /// * `size` - Side length, clamped to the range of [`SIZES`].
    /// * `seed` - Selects where new tiles appear and their values.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::merge::NumberMerge;
    ///
    /// let game = NumberMerge::new(4, 1);
    /// assert_eq!(game.tiles().iter().filter(|&&tile| tile > 0).count(), 2);
    /// ```
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        let mut game = Self {
            grid: Grid::empty(size.clamp(SIZES[0], MAX_SIZE)),
            score: 0,
            best: 0,
            moves: 0,
            spawned: None,
            history: Vec::new(),
            rng: StdRng::seed_from_u64(seed),
        };
        game.spawn();
        game.spawn();
        game
    }

    /// Start over on a `size` x `size` board, keeping the best score.
    pub fn restart(&mut self, size: usize, seed: u64) {
        let best = self.best;
        *self = Self::new(size, seed);
        self.best = best;
    }

    /// Put a 2 (or sometimes a 4) on a random empty square, if there is one.
    fn spawn(&mut self) {
        let empty = self.grid.empty_count();
        if empty == 0 {
            self.spawned = None;
            return;
        }
        let pick = self.rng.random_range(0..empty);
        let index = (0..self.grid.cells().len())
            .filter(|&index| self.grid.cells[index] == 0)
            .nth(pick)
            .expect("pick is below the number of empty squares");
        self.grid.cells[index] = if self.rng.random_bool(FOUR_CHANCE) {
            2
        } else {
            1
        };
        self.spawned = Some(index);
    }

    /// Slide every tile toward `direction`, then add a new tile.
    ///
    /// # Returns
    ///
    /// Whether anything moved. A slide that changes nothing is not a move: no tile appears
    /// and the move count stays the same.
    pub fn slide(&mut self, direction: Direction) -> bool {
        let before = (self.grid, self.score);
        let Some(points) = self.grid.shift(direction) else {
            return false;
        };
        self.history.push(before);
        self.score += points;
        self.best = self.best.max(self.score);
        self.moves += 1;
        self.spawn();
        true
    }

    /// Take back the last slide, including the tile it added.
    pub fn undo(&mut self) {
        if let Some((grid, score)) = self.history.pop() {
            self.grid = grid;
            self.score = score;
            self.moves -= 1;
            self.spawned = None;
        }
    }

    /// Whether there is a slide to take back.
    #[must_use]
    pub const fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// The direction a short look-ahead search rates best, or `None` when the game is over.
    #[must_use]
    pub fn hint(&self) -> Option<Direction> {
        self.grid
            .best_move(HINT_DEPTH)
            .map(|(direction, _)| direction)
    }

    /// Whether some slide would change the board.
    #[must_use]
    pub fn can_move(&self) -> bool {
        self.grid.can_move()
    }

    /// Whether a tile has reached the target.
    #[must_use]
    pub fn is_won(&self) -> bool {
        self.largest() >= TARGET
    }

    /// The exponent of the largest tile.
    #[must_use]
    pub fn largest(&self) -> u8 {
        self.grid.cells().iter().copied().max().unwrap_or(0)
    }

    /// The tiles as exponents, row by row: 0 is empty, `n` is the tile 2 to the `n`.
    #[must_use]
    pub fn tiles(&self) -> &[u8] {
        self.grid.cells()
    }

    /// The board's side length.
    #[must_use]
    pub const fn size(&self) -> usize {
        self.grid.side()
    }

    /// Points scored this game: each join scores the value of the tile it makes.
    #[must_use]
    pub const fn score(&self) -> u64 {
        self.score
    }

    /// The highest score reached on this save.
    #[must_use]
    pub const fn best(&self) -> u64 {
        self.best
    }

    /// Slides made this game.
    #[must_use]
    pub const fn moves(&self) -> u32 {
        self.moves
    }

    /// The square where the latest tile appeared, until the next undo.
    #[must_use]
    pub const fn spawned(&self) -> Option<usize> {
        self.spawned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game whose board is `rows`, with no history.
    fn game_with(rows: &[&[u8]]) -> NumberMerge {
        let mut game = NumberMerge::new(rows.len(), 0);
        game.grid.cells = [0; MAX_CELLS];
        for (index, &tile) in rows.iter().flat_map(|row| row.iter()).enumerate() {
            game.grid.cells[index] = tile;
        }
        game
    }

    #[test]
    fn a_new_game_has_two_small_tiles() {
        for size in SIZES {
            let game = NumberMerge::new(size, 7);
            let tiles: Vec<u8> = game.tiles().iter().copied().filter(|&t| t > 0).collect();
            assert_eq!(game.tiles().len(), size * size);
            assert_eq!(tiles.len(), 2);
            assert!(tiles.iter().all(|&t| t == 1 || t == 2));
        }
    }

    #[test]
    fn equal_tiles_join_once_each_and_score() {
        let mut grid =
            game_with(&[&[1, 1, 1, 1], &[2, 2, 2, 0], &[1, 0, 0, 1], &[3, 1, 1, 0]]).grid;

        let points = grid.shift(Direction::Left);

        assert_eq!(
            &grid.cells()[..16],
            &[2, 2, 0, 0, 3, 2, 0, 0, 2, 0, 0, 0, 3, 2, 0, 0]
        );
        // 4 + 4, then 8, then 4, then 4.
        assert_eq!(points, Some(24));
    }

    #[test]
    fn every_direction_packs_toward_its_side() {
        let start = game_with(&[&[1, 0, 0, 0], &[0, 0, 0, 0], &[0, 0, 0, 0], &[0, 0, 0, 1]]).grid;
        let cases = [
            (Direction::Right, [3, 15]),
            (Direction::Down, [12, 15]),
            (Direction::Up, [0, 3]),
            (Direction::Left, [0, 12]),
        ];

        for (direction, filled) in cases {
            let mut grid = start;
            assert_eq!(grid.shift(direction), Some(0), "{direction:?}");
            let tiles: Vec<usize> = (0..16).filter(|&i| grid.cells[i] > 0).collect();
            assert_eq!(tiles, filled, "{direction:?}");
        }
    }

    #[test]
    fn a_slide_that_changes_nothing_is_not_a_move() {
        let mut game = game_with(&[&[1, 2, 0, 0], &[0; 4], &[0; 4], &[0; 4]]);

        assert!(!game.slide(Direction::Left));
        assert!(!game.slide(Direction::Up));

        assert_eq!(game.moves(), 0);
        assert!(!game.can_undo());
    }

    #[test]
    fn a_slide_adds_a_tile_and_undo_takes_both_back() {
        let mut game = game_with(&[&[1, 1, 0, 0], &[0; 4], &[0; 4], &[0; 4]]);
        let before = game.tiles().to_vec();

        assert!(game.slide(Direction::Right));
        assert_eq!(game.score(), 4);
        assert_eq!(game.tiles().iter().filter(|&&t| t > 0).count(), 2);
        assert!(game.spawned().is_some());

        game.undo();
        assert_eq!(game.tiles(), before);
        assert_eq!((game.score(), game.moves(), game.best()), (0, 0, 4));
    }

    #[test]
    fn a_full_board_without_pairs_is_over() {
        let stuck = game_with(&[&[1, 2, 1, 2], &[2, 1, 2, 1], &[1, 2, 1, 2], &[2, 1, 2, 1]]);
        let pair = game_with(&[&[1, 2, 1, 2], &[2, 1, 2, 1], &[1, 2, 1, 2], &[2, 1, 2, 2]]);

        assert!(!stuck.can_move());
        assert_eq!(stuck.hint(), None);
        assert!(pair.can_move());
        assert!(pair.hint().is_some());
    }

    #[test]
    fn reaching_the_target_wins() {
        let mut game = game_with(&[&[10, 10, 0, 0], &[0; 4], &[0; 4], &[0; 4]]);

        assert!(!game.is_won());
        game.slide(Direction::Left);

        assert!(game.is_won());
        assert_eq!(game.largest(), TARGET);
    }

    #[test]
    fn restart_keeps_the_best_score() {
        let mut game = game_with(&[&[3, 3, 0, 0], &[0; 4], &[0; 4], &[0; 4]]);
        game.slide(Direction::Left);

        game.restart(5, 2);

        assert_eq!((game.size(), game.score(), game.best()), (5, 0, 16));
    }

    #[test]
    fn following_hints_beats_sliding_at_random() {
        fn play(seed: u64, hinted: bool) -> u64 {
            let mut game = NumberMerge::new(4, seed);
            let mut rng = StdRng::seed_from_u64(seed);
            while game.can_move() && game.moves() < 400 {
                let direction = if hinted {
                    game.hint().expect("a move exists")
                } else {
                    DIRECTIONS[rng.random_range(0..4)]
                };
                game.slide(direction);
            }
            game.score()
        }

        let hinted: u64 = (0..3).map(|seed| play(seed, true)).sum();
        let random: u64 = (0..3).map(|seed| play(seed, false)).sum();

        assert!(hinted > random * 2, "hinted {hinted}, random {random}");
    }
}
