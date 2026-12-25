//! Block Drop: steer falling shapes of four squares into a well, clearing every row they
//! fill, before the stack reaches the top.
//!
//! The engine moves in whole steps: the interface calls [`BlockDrop::fall`] every
//! [`BlockDrop::fall_seconds`], and the moves between falls. Shapes come in shuffled sets
//! of all seven, so no shape is ever long in coming.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

/// Columns of the well.
pub const COLUMNS: usize = 10;
/// Rows of the well.
pub const ROWS: usize = 20;
/// Rows to clear to win.
pub const TARGET_LINES: u32 = 40;

/// Squares in the well.
const CELLS: usize = COLUMNS * ROWS;
/// Rows cleared per level.
const LINES_PER_LEVEL: u32 = 10;
/// Seconds per fall at level 1, and how much quicker each level is.
const FIRST_FALL: f64 = 0.8;
const FALL_SPEEDUP: f64 = 0.8;
/// Points for clearing 0 to 4 rows at once, times the level.
const CLEAR_POINTS: [u32; 5] = [0, 100, 300, 500, 800];
/// Where a rotation that does not fit tries instead: in place, one or two columns to either
/// side, then one row up.
const KICKS: [(i8, i8); 6] = [(0, 0), (-1, 0), (1, 0), (-2, 0), (2, 0), (0, -1)];
/// The column of a new shape's 4 x 4 box.
const SPAWN_COLUMN: i8 = 3;

/// One of the seven shapes of four squares, named after the letter each looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// Four in a row.
    I,
    /// A 2 x 2 square.
    O,
    /// Three in a row with one above the middle.
    T,
    /// Two pairs, offset upward to the right.
    S,
    /// Two pairs, offset upward to the left.
    Z,
    /// Three in a row with one above the left end.
    J,
    /// Three in a row with one above the right end.
    L,
}

impl Shape {
    /// Every shape, in the order of their colors.
    pub const ALL: [Self; 7] = [
        Self::I,
        Self::O,
        Self::T,
        Self::S,
        Self::Z,
        Self::J,
        Self::L,
    ];

    /// The shape's squares as `(column, row)` inside its box, for each of the four
    /// rotations, worked out once at compile time.
    const fn squares(self, rotation: u8) -> [(i8, i8); 4] {
        ROTATIONS[self as usize][(rotation % 4) as usize]
    }
}

/// Every shape's squares in each rotation: `ROTATIONS[shape][rotation]`.
const ROTATIONS: [[[(i8, i8); 4]; 4]; 7] = {
    // Each shape's squares facing up, and the side of the box it turns in.
    let bases: [([(i8, i8); 4], i8); 7] = [
        ([(0, 1), (1, 1), (2, 1), (3, 1)], 4),
        ([(1, 0), (2, 0), (1, 1), (2, 1)], 4),
        ([(1, 0), (0, 1), (1, 1), (2, 1)], 3),
        ([(1, 0), (2, 0), (0, 1), (1, 1)], 3),
        ([(0, 0), (1, 0), (1, 1), (2, 1)], 3),
        ([(0, 0), (0, 1), (1, 1), (2, 1)], 3),
        ([(2, 0), (0, 1), (1, 1), (2, 1)], 3),
    ];
    let mut table = [[[(0, 0); 4]; 4]; 7];
    // `const` blocks allow only `while` loops, not `for`.
    let mut shape = 0;
    while shape < 7 {
        let (base, side) = bases[shape];
        let mut rotation = 0;
        let mut squares = base;
        while rotation < 4 {
            table[shape][rotation] = squares;
            // A quarter turn clockwise inside the box: (x, y) -> (side - 1 - y, x). The
            // square shape stays put.
            if shape != 1 {
                let mut index = 0;
                while index < 4 {
                    let (x, y) = squares[index];
                    squares[index] = (side - 1 - y, x);
                    index += 1;
                }
            }
            rotation += 1;
        }
        shape += 1;
    }
    table
};

/// A falling shape: which, how turned, and where its box's top-left corner is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    shape: Shape,
    rotation: u8,
    column: i8,
    row: i8,
}

impl Piece {
    /// A new `shape` at the top of the well.
    const fn spawn(shape: Shape) -> Self {
        Self {
            shape,
            rotation: 0,
            column: SPAWN_COLUMN,
            row: 0,
        }
    }

    /// The piece moved by `columns` and `rows`.
    const fn moved(self, columns: i8, rows: i8) -> Self {
        Self {
            column: self.column + columns,
            row: self.row + rows,
            ..self
        }
    }

    /// The shape.
    #[must_use]
    pub const fn shape(self) -> Shape {
        self.shape
    }

    /// The piece's squares in the well as `(column, row)`; rows may be above the top.
    pub fn squares(self) -> impl Iterator<Item = (i8, i8)> {
        self.shape
            .squares(self.rotation)
            .into_iter()
            .map(move |(x, y)| (self.column + x, self.row + y))
    }
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    /// [`TARGET_LINES`] rows were cleared.
    Won,
    /// A new shape had no room at the top.
    ToppedOut,
}

/// A game of Block Drop.
#[derive(Debug, Serialize, Deserialize)]
pub struct BlockDrop {
    /// Each square of the well, row by row from the top: the shape that filled it, or
    /// `None` when empty.
    #[serde(with = "BigArray")]
    well: [Option<Shape>; CELLS],
    piece: Piece,
    next: Shape,
    /// Shapes still to come in the current shuffled set of seven, drawn from the end.
    bag: Vec<Shape>,
    lines: u32,
    score: u32,
    /// The highest score of any game, kept across new games.
    best: u32,
    finish: Option<Finish>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl BlockDrop {
    /// Start a game whose shapes are shuffled by `seed`.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::block_drop::BlockDrop;
    ///
    /// let mut game = BlockDrop::new(4);
    /// let dropped = game.hard_drop();
    /// assert_eq!(dropped, 0, "one shape clears no row");
    /// assert!(game.score() > 0, "a hard drop scores for its distance");
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            well: [None; CELLS],
            piece: Piece::spawn(Shape::I),
            next: Shape::I,
            bag: Vec::with_capacity(Shape::ALL.len()),
            lines: 0,
            score: 0,
            best: 0,
            finish: None,
            rng: StdRng::seed_from_u64(seed),
        };
        game.piece = Piece::spawn(game.draw());
        game.next = game.draw();
        game
    }

    /// Start a new game whose shapes are shuffled by `seed`, keeping the best score.
    pub fn restart(&mut self, seed: u64) {
        let best = self.best;
        *self = Self::new(seed);
        self.best = best;
    }

    /// The next shape from the shuffled set, refilling it when empty.
    fn draw(&mut self) -> Shape {
        if self.bag.is_empty() {
            self.bag.extend(Shape::ALL);
            self.bag.shuffle(&mut self.rng);
        }
        // Just refilled, so never empty here.
        self.bag.pop().unwrap_or(Shape::I)
    }

    /// Whether `piece` lies inside the well without overlapping a filled square. Squares
    /// above the top are allowed, as a shape turning near the top may reach there.
    fn fits(&self, piece: Piece) -> bool {
        piece.squares().all(|(column, row)| {
            let Ok(column) = usize::try_from(column) else {
                return false;
            };
            // A square above the top (a negative row) fits while inside the columns.
            column < COLUMNS
                && usize::try_from(row)
                    .ok()
                    .is_none_or(|row| row < ROWS && self.well[row * COLUMNS + column].is_none())
        })
    }

    /// Move the falling shape to `piece` if it fits there.
    fn try_place(&mut self, piece: Piece) -> bool {
        let fits = self.finish.is_none() && self.fits(piece);
        if fits {
            self.piece = piece;
        }
        fits
    }

    /// Slide the falling shape one column left (`-1`) or right (`1`).
    ///
    /// # Returns
    ///
    /// Whether it moved; `false` against a wall or another shape.
    pub fn shift(&mut self, columns: i8) -> bool {
        self.try_place(self.piece.moved(columns, 0))
    }

    /// Turn the falling shape a quarter turn, clockwise or not. Against a wall or another
    /// shape it tries a column or two to the side, or one row up, before giving up.
    ///
    /// # Returns
    ///
    /// Whether it turned.
    pub fn rotate(&mut self, clockwise: bool) -> bool {
        let turn = if clockwise { 1 } else { 3 };
        let turned = Piece {
            rotation: (self.piece.rotation + turn) % 4,
            ..self.piece
        };
        KICKS
            .into_iter()
            .any(|(columns, rows)| self.try_place(turned.moved(columns, rows)))
    }

    /// Move the falling shape down a row, or set it in place when it rests on something.
    ///
    /// # Returns
    ///
    /// The rows cleared when the shape was set in place, or `None` when it fell (or the
    /// game is over).
    pub fn fall(&mut self) -> Option<u32> {
        if self.finish.is_some() {
            return None;
        }
        if self.try_place(self.piece.moved(0, 1)) {
            return None;
        }
        Some(self.lock())
    }

    /// Move the falling shape down a row at once, for a point, or set it in place when it
    /// rests on something.
    ///
    /// # Returns
    ///
    /// The rows cleared when the shape was set in place, otherwise `None`.
    pub fn soft_drop(&mut self) -> Option<u32> {
        let landed = self.fall();
        if landed.is_none() && self.finish.is_none() {
            self.score += 1;
        }
        landed
    }

    /// Drop the falling shape straight to the bottom and set it in place, for two points
    /// per row.
    ///
    /// # Returns
    ///
    /// The rows cleared, or 0 once the game is over.
    pub fn hard_drop(&mut self) -> u32 {
        if self.finish.is_some() {
            return 0;
        }
        let landing = self.ghost();
        self.score += 2 * u32::try_from(landing.row - self.piece.row).unwrap_or_default();
        self.piece = landing;
        self.lock()
    }

    /// Where the falling shape would land dropped straight down.
    #[must_use]
    pub fn ghost(&self) -> Piece {
        let mut landing = self.piece;
        while self.fits(landing.moved(0, 1)) {
            landing = landing.moved(0, 1);
        }
        landing
    }

    /// Set the falling shape into the well, clear full rows, and bring on the next shape.
    fn lock(&mut self) -> u32 {
        let mut above_top = false;
        for (column, row) in self.piece.squares() {
            match (usize::try_from(column), usize::try_from(row)) {
                (Ok(column), Ok(row)) => self.well[row * COLUMNS + column] = Some(self.piece.shape),
                _ => above_top = true,
            }
        }
        let cleared = self.clear_rows();
        self.score += CLEAR_POINTS[cleared as usize] * self.level();
        self.lines += cleared;
        self.best = self.best.max(self.score);
        if self.lines >= TARGET_LINES {
            self.finish = Some(Finish::Won);
            return cleared;
        }
        self.piece = Piece::spawn(self.next);
        self.next = self.draw();
        if above_top || !self.fits(self.piece) {
            self.finish = Some(Finish::ToppedOut);
        }
        cleared
    }

    /// Remove every full row, letting the rows above fall into its place.
    ///
    /// # Returns
    ///
    /// How many rows were removed (at most four).
    fn clear_rows(&mut self) -> u32 {
        // One pass from the bottom: each kept row is copied down to the next free row.
        let mut write = ROWS;
        for read in (0..ROWS).rev() {
            let start = read * COLUMNS;
            if self.well[start..start + COLUMNS]
                .iter()
                .all(Option::is_some)
            {
                continue;
            }
            write -= 1;
            if write != read {
                self.well
                    .copy_within(start..start + COLUMNS, write * COLUMNS);
            }
        }
        self.well[..write * COLUMNS].fill(None);
        // At most four rows, the height of the tallest shape.
        u32::try_from(write).unwrap_or_default()
    }

    /// The well's squares, row by row from the top: the shape that filled each, or `None`.
    #[must_use]
    pub const fn well(&self) -> &[Option<Shape>; CELLS] {
        &self.well
    }

    /// The falling shape.
    #[must_use]
    pub const fn piece(&self) -> Piece {
        self.piece
    }

    /// The shape that comes after the falling one.
    #[must_use]
    pub const fn next(&self) -> Shape {
        self.next
    }

    /// Rows cleared this game.
    #[must_use]
    pub const fn lines(&self) -> u32 {
        self.lines
    }

    /// The level: 1, rising every ten rows cleared.
    #[must_use]
    pub const fn level(&self) -> u32 {
        self.lines / LINES_PER_LEVEL + 1
    }

    /// Points this game.
    #[must_use]
    pub const fn score(&self) -> u32 {
        self.score
    }

    /// The highest score of any game.
    #[must_use]
    pub const fn best(&self) -> u32 {
        self.best
    }

    /// How the game ended, or `None` while it goes on.
    #[must_use]
    pub const fn finish(&self) -> Option<Finish> {
        self.finish
    }

    /// Seconds between falls: each level is quicker.
    #[must_use]
    pub fn fall_seconds(&self) -> f64 {
        let level = i32::try_from(self.level()).unwrap_or(i32::MAX);
        FIRST_FALL * FALL_SPEEDUP.powi(level - 1)
    }
}

/// The squares of `shape` facing up, as `(column, row)` in its box, for previews.
#[must_use]
pub const fn preview(shape: Shape) -> [(i8, i8); 4] {
    shape.squares(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game whose falling shape is `shape`.
    fn with_piece(shape: Shape) -> BlockDrop {
        let mut game = BlockDrop::new(1);
        game.piece = Piece::spawn(shape);
        game
    }

    /// Fill the bottom `rows` rows except column `gap`.
    fn fill_bottom(game: &mut BlockDrop, rows: usize, gap: usize) {
        for row in ROWS - rows..ROWS {
            for column in (0..COLUMNS).filter(|&column| column != gap) {
                game.well[row * COLUMNS + column] = Some(Shape::O);
            }
        }
    }

    #[test]
    fn every_rotation_has_four_distinct_squares_inside_its_box() {
        for shape in Shape::ALL {
            for rotation in 0..4 {
                let mut squares = shape.squares(rotation).to_vec();
                assert!(
                    squares
                        .iter()
                        .all(|&(x, y)| (0..4).contains(&x) && (0..4).contains(&y))
                );
                squares.sort_unstable();
                squares.dedup();
                assert_eq!(squares.len(), 4, "{shape:?} turned {rotation}");
            }
            assert_eq!(
                shape.squares(0),
                shape.squares(4),
                "four turns come back around"
            );
        }
        assert_ne!(Shape::T.squares(0), Shape::T.squares(1));
    }

    #[test]
    fn every_set_of_seven_holds_each_shape_once() {
        let mut game = BlockDrop::new(11);
        // A new game has already drawn two shapes of its first set.
        game.bag.clear();
        let mut shapes: Vec<Shape> = (0..7).map(|_| game.draw()).collect();
        shapes.sort_unstable_by_key(|&shape| shape as u8);

        assert_eq!(shapes, Shape::ALL);
    }

    #[test]
    fn shapes_stop_at_the_walls() {
        let mut game = with_piece(Shape::O);

        let lefts = std::iter::from_fn(|| game.shift(-1).then_some(())).count();
        assert_eq!(
            lefts, 4,
            "the square starts four columns from the left wall"
        );
        let rights = std::iter::from_fn(|| game.shift(1).then_some(())).count();
        assert_eq!(rights, COLUMNS - 2);
    }

    #[test]
    fn a_turn_against_a_wall_kicks_away_from_it() {
        let mut game = with_piece(Shape::I);
        assert!(game.rotate(true));
        while game.shift(-1) {}

        assert!(
            game.rotate(true),
            "the flat bar kicks right instead of failing"
        );
        assert!(game.piece.squares().all(|(column, _)| column >= 0));
    }

    #[test]
    fn falling_then_landing_sets_the_shape_and_brings_the_next() {
        let mut game = with_piece(Shape::O);
        let next = game.next();

        let falls = std::iter::from_fn(|| game.fall().is_none().then_some(())).count();

        assert_eq!(falls, ROWS - 2);
        assert_eq!(game.piece.shape(), next);
        assert_eq!(game.well.iter().flatten().count(), 4);
    }

    #[test]
    fn a_full_row_clears_and_scores_by_level() {
        let mut game = with_piece(Shape::I);
        fill_bottom(&mut game, 1, 9);
        game.well[(ROWS - 2) * COLUMNS] = Some(Shape::T);
        // Stand the bar on end in the gap at the right.
        assert!(game.rotate(true));
        while game.shift(1) {}

        let cleared = game.hard_drop();

        assert_eq!(cleared, 1);
        assert_eq!(game.lines(), 1);
        assert!(game.score() >= CLEAR_POINTS[1]);
        assert_eq!(
            game.well[(ROWS - 1) * COLUMNS],
            Some(Shape::T),
            "the row above dropped down"
        );
        assert_eq!(game.well.iter().flatten().count(), 1 + 3);
    }

    #[test]
    fn four_rows_at_once_score_the_most() {
        let mut game = with_piece(Shape::I);
        fill_bottom(&mut game, 4, 0);
        assert!(game.rotate(true));
        while game.shift(-1) {}

        assert_eq!(game.hard_drop(), 4);
        assert!(game.score() >= CLEAR_POINTS[4]);
        assert!(game.well.iter().all(Option::is_none));
    }

    #[test]
    fn the_target_wins_and_a_full_well_tops_out() {
        let mut game = with_piece(Shape::I);
        fill_bottom(&mut game, 1, 9);
        game.lines = TARGET_LINES - 1;
        assert!(game.rotate(true));
        while game.shift(1) {}
        game.hard_drop();
        assert_eq!(game.finish(), Some(Finish::Won));
        assert!(!game.shift(-1), "nothing moves once over");

        let mut game = BlockDrop::new(3);
        while game.finish().is_none() {
            game.hard_drop();
        }
        assert_eq!(game.finish(), Some(Finish::ToppedOut));
        let best = game.best();
        game.restart(4);
        assert_eq!((game.score(), game.best(), game.lines()), (0, best, 0));
    }

    #[test]
    fn levels_speed_up_the_fall() {
        let mut game = BlockDrop::new(1);
        let slow = game.fall_seconds();
        game.lines = 2 * LINES_PER_LEVEL;

        assert_eq!(game.level(), 3);
        assert!(game.fall_seconds() < slow);
    }

    #[test]
    fn the_ghost_shows_where_a_hard_drop_lands() {
        let mut game = with_piece(Shape::T);
        let ghost = game.ghost();

        game.hard_drop();

        let filled: Vec<(i8, i8)> = (0..CELLS)
            .filter(|&index| game.well[index].is_some())
            .map(|index| {
                let as_i8 = |value: usize| i8::try_from(value).unwrap_or_default();
                (as_i8(index % COLUMNS), as_i8(index / COLUMNS))
            })
            .collect();
        let mut expected: Vec<(i8, i8)> = ghost.squares().collect();
        expected.sort_unstable_by_key(|&(column, row)| (row, column));
        assert_eq!(filled, expected);
    }
}
