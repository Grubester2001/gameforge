//! The 15 Puzzle and its 3x3 and 5x5 variants: numbered tiles sliding into one gap.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};

/// A direction a tile can slide, as seen on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Toward the top.
    Up,
    /// Toward the bottom.
    Down,
    /// Toward the left.
    Left,
    /// Toward the right.
    Right,
}

/// A sliding-tile puzzle. Tile 0 is the gap.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlidingPuzzle {
    size: usize,
    tiles: Vec<u8>,
    gap: usize,
    moves: u32,
    /// Tile positions the gap came from, for undo.
    history: Vec<usize>,
}

impl SlidingPuzzle {
    /// Smallest supported side length.
    pub const MIN_SIZE: usize = 3;
    /// Largest supported side length.
    pub const MAX_SIZE: usize = 5;

    /// Shuffle a `size` x `size` puzzle by sliding tiles at random from the solved position,
    /// so every shuffle can be solved.
    ///
    /// # Arguments
    ///
    /// * `size` - Side length, clamped to 3 to 5.
    /// * `seed` - Selects the shuffle.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        let mut puzzle = Self::solved(size.clamp(Self::MIN_SIZE, Self::MAX_SIZE));
        let mut rng = StdRng::seed_from_u64(seed);
        let shuffle_moves = puzzle.tiles.len() * 40;
        while puzzle.is_solved() {
            let mut previous_gap = usize::MAX;
            for _ in 0..shuffle_moves {
                // Never slide straight back, so the shuffle keeps moving away from solved.
                let options: Vec<usize> = puzzle
                    .gap_neighbors()
                    .filter(|&position| position != previous_gap)
                    .collect();
                let Some(&position) = options.choose(&mut rng) else {
                    break;
                };
                previous_gap = puzzle.gap;
                puzzle.swap_with_gap(position);
            }
        }
        puzzle
    }

    /// The solved puzzle: tiles 1 to n*n-1 in order with the gap last.
    fn solved(size: usize) -> Self {
        let cells = size * size;
        // At most 25 tiles, so each number fits in a u8.
        let tiles = (1..cells)
            .map(|n| u8::try_from(n).unwrap_or(u8::MAX))
            .chain([0])
            .collect();
        Self {
            size,
            tiles,
            gap: cells - 1,
            moves: 0,
            history: Vec::new(),
        }
    }

    /// Side length.
    #[must_use]
    pub const fn size(&self) -> usize {
        self.size
    }

    /// Tile numbers row by row; 0 is the gap.
    #[must_use]
    pub fn tiles(&self) -> &[u8] {
        &self.tiles
    }

    /// Moves made so far.
    #[must_use]
    pub const fn moves(&self) -> u32 {
        self.moves
    }

    /// Whether the tiles are in order.
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.tiles[..self.tiles.len() - 1]
            .iter()
            .enumerate()
            .all(|(index, &tile)| usize::from(tile) == index + 1)
    }

    /// Slide the tile at `position` into the gap, if it is next to the gap.
    ///
    /// # Returns
    ///
    /// `true` if the tile moved.
    pub fn slide(&mut self, position: usize) -> bool {
        if self.is_solved() || !self.gap_neighbors().any(|neighbor| neighbor == position) {
            return false;
        }
        self.history.push(self.gap);
        self.swap_with_gap(position);
        self.moves += 1;
        true
    }

    /// Slide the tile that can move in `direction` (for arrow keys).
    ///
    /// # Returns
    ///
    /// `true` if a tile moved.
    pub fn slide_direction(&mut self, direction: Direction) -> bool {
        let (column, row) = (self.gap % self.size, self.gap / self.size);
        // The tile that moves up into the gap is the one below it, and so on.
        let source = match direction {
            Direction::Up => (row + 1 < self.size).then(|| self.gap + self.size),
            Direction::Down => row.checked_sub(1).map(|_| self.gap - self.size),
            Direction::Left => (column + 1 < self.size).then(|| self.gap + 1),
            Direction::Right => column.checked_sub(1).map(|_| self.gap - 1),
        };
        source.is_some_and(|position| self.slide(position))
    }

    /// Take back the last slide.
    ///
    /// # Returns
    ///
    /// `false` if there was nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(previous_gap) = self.history.pop() else {
            return false;
        };
        self.swap_with_gap(previous_gap);
        self.moves -= 1;
        true
    }

    /// Whether a slide can be undone.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    fn swap_with_gap(&mut self, position: usize) {
        self.tiles.swap(position, self.gap);
        self.gap = position;
    }

    /// Positions orthogonally next to the gap.
    fn gap_neighbors(&self) -> impl Iterator<Item = usize> + use<> {
        let (size, gap) = (self.size, self.gap);
        let (column, row) = (gap % size, gap / size);
        [
            (row > 0).then(|| gap - size),
            (row + 1 < size).then(|| gap + size),
            (column > 0).then(|| gap - 1),
            (column + 1 < size).then(|| gap + 1),
        ]
        .into_iter()
        .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standard solvability test: for odd widths the inversion count must be even; for even
    /// widths, inversions plus the gap's row counted from the bottom (1-based) must be odd.
    fn is_solvable(puzzle: &SlidingPuzzle) -> bool {
        let numbers: Vec<u8> = puzzle.tiles.iter().copied().filter(|&t| t != 0).collect();
        let inversions = (0..numbers.len())
            .flat_map(|i| (i + 1..numbers.len()).map(move |j| (i, j)))
            .filter(|&(i, j)| numbers[i] > numbers[j])
            .count();
        if puzzle.size % 2 == 1 {
            inversions % 2 == 0
        } else {
            let gap_row_from_bottom = puzzle.size - puzzle.gap / puzzle.size;
            (inversions + gap_row_from_bottom) % 2 == 1
        }
    }

    #[test]
    fn shuffles_are_unsolved_solvable_and_keep_every_tile() {
        for size in 3..=5 {
            for seed in 0..10 {
                let puzzle = SlidingPuzzle::new(size, seed);
                let mut sorted = puzzle.tiles().to_vec();
                sorted.sort_unstable();

                assert!(!puzzle.is_solved());
                assert!(is_solvable(&puzzle), "size {size} seed {seed}");
                assert!(sorted.iter().enumerate().all(|(i, &t)| usize::from(t) == i));
            }
        }
    }

    #[test]
    fn only_tiles_beside_the_gap_slide_and_undo_reverses() {
        let mut puzzle = SlidingPuzzle::solved(3);
        puzzle.tiles.swap(7, 8);
        puzzle.gap = 7;
        let before = puzzle.tiles.clone();

        assert!(!puzzle.slide(0));
        assert!(puzzle.slide(8));
        assert!(puzzle.is_solved());
        assert!(puzzle.undo());

        assert_eq!(puzzle.tiles, before);
        assert_eq!(puzzle.moves(), 0);
    }

    #[test]
    fn arrow_directions_move_the_tile_into_the_gap() {
        // Gap in the bottom-right corner of a solved 3x3 board, with tile 8 swapped in.
        let mut puzzle = SlidingPuzzle::solved(3);
        puzzle.tiles.swap(7, 8);
        puzzle.gap = 7;

        assert!(
            !puzzle.slide_direction(Direction::Up),
            "nothing below the bottom row"
        );
        assert!(puzzle.slide_direction(Direction::Left));

        assert!(puzzle.is_solved());
    }
}
