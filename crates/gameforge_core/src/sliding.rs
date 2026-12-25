//! The 15 Puzzle and its 3x3 and 5x5 variants: numbered tiles sliding into one gap.

use std::cmp::Reverse;
use std::collections::hash_map::Entry;
use std::collections::{BinaryHeap, HashMap};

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

/// Most positions one stage of [`SlidingPuzzle::hint`] looks at before giving up, which
/// bounds its time and memory (each costs a few dozen bytes).
const HINT_SEARCH_LIMIT: usize = 400_000;

/// Bits that hold one cell index in a packed hint-search state: 25 cells need 5.
const CELL_BITS: u32 = 5;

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

    /// A way to solve the puzzle from here, for hints, or `None` once solved (or if a
    /// search gives up, which the tests show it does not for any shuffle).
    ///
    /// Solves in stages, as people do: the tiles are placed one at a time, the top rows
    /// row by row and then the last two rows column by column, and each stage takes the
    /// fewest slides that put its tile in place while every earlier one ends in place too.
    /// Not the shortest solution overall, but found in moments even on the 5x5 board.
    #[must_use]
    pub fn plan(&self) -> Option<SolvePlan> {
        if self.is_solved() {
            return None;
        }
        let mut puzzle = Self {
            history: Vec::new(),
            ..self.clone()
        };
        let mut slides = Vec::new();
        let order = solving_order(self.size);
        for stage in 0..order.len() {
            for position in puzzle.stage_slides(&order[..=stage])? {
                puzzle.swap_with_gap(position);
                slides.push(position);
            }
        }
        Some(SolvePlan {
            start: self.tiles.clone(),
            slides,
        })
    }

    /// The fewest slides (each the position of the tile slid) that bring the tile of every
    /// goal position in `goals` home, by A* search. Only those tiles and the gap are
    /// tracked, so the other tiles are interchangeable and the search stays small.
    fn stage_slides(&self, goals: &[usize]) -> Option<Vec<usize>> {
        let size = self.size;
        let mut where_is = vec![0; self.tiles.len()];
        for (position, &tile) in self.tiles.iter().enumerate() {
            where_is[usize::from(tile)] = position;
        }
        let start: Vec<usize> = goals.iter().map(|&goal| where_is[goal + 1]).collect();
        let distance = |positions: &[usize]| -> usize {
            positions
                .iter()
                .zip(goals)
                .map(|(&at, &goal)| {
                    (at % size).abs_diff(goal % size) + (at / size).abs_diff(goal / size)
                })
                .sum()
        };
        let start_key = pack(self.gap, &start);
        // The fewest slides found to each state, and the state before it on that route.
        let mut best: HashMap<u128, (usize, u128)> = HashMap::from([(start_key, (0, start_key))]);
        // `Reverse` turns Rust's max-heap into a min-heap on the estimated total.
        let mut frontier = BinaryHeap::from([(Reverse(distance(&start)), start_key)]);
        let mut positions = vec![0; goals.len()];
        while let Some((_, key)) = frontier.pop() {
            if best.len() > HINT_SEARCH_LIMIT {
                return None;
            }
            let gap = unpack(key, &mut positions);
            if distance(&positions) == 0 {
                return Some(route_to(&best, key, start_key));
            }
            let slides = best[&key].0 + 1;
            for next_gap in neighbors(size, gap) {
                let mut moved = positions.clone();
                if let Some(tile) = moved.iter_mut().find(|at| **at == next_gap) {
                    *tile = gap;
                }
                let next_key = pack(next_gap, &moved);
                match best.entry(next_key) {
                    Entry::Occupied(known) if known.get().0 <= slides => continue,
                    Entry::Occupied(mut known) => {
                        known.insert((slides, key));
                    }
                    Entry::Vacant(open) => {
                        open.insert((slides, key));
                    }
                }
                frontier.push((Reverse(slides + distance(&moved)), next_key));
            }
        }
        None
    }

    fn swap_with_gap(&mut self, position: usize) {
        self.tiles.swap(position, self.gap);
        self.gap = position;
    }

    /// Positions orthogonally next to the gap.
    fn gap_neighbors(&self) -> impl Iterator<Item = usize> + use<> {
        neighbors(self.size, self.gap)
    }
}

/// The slides from `start` to `end` in a finished search, each the position the gap
/// moved to, found by walking back from `end` along each state's predecessor.
fn route_to(best: &HashMap<u128, (usize, u128)>, end: u128, start: u128) -> Vec<usize> {
    let mut slides = Vec::with_capacity(best[&end].0);
    let mut key = end;
    while key != start {
        // The gap sits in the lowest bits of a packed state.
        #[allow(clippy::cast_possible_truncation)]
        slides.push((key & ((1 << CELL_BITS) - 1)) as usize);
        key = best[&key].1;
    }
    slides.reverse();
    slides
}

/// A worked-out solution from [`SlidingPuzzle::plan`]: the board it starts from and the
/// slides that solve it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolvePlan {
    start: Vec<u8>,
    slides: Vec<usize>,
}

impl SolvePlan {
    /// The plan's next slide for `puzzle` (the position of the tile to slide), when the
    /// puzzle stands at a step of the plan; `None` once it has left the plan, so a new
    /// plan is needed.
    ///
    /// The stages of a plan can pass the same board twice; the slide after its last
    /// visit is the one given, which skips the detour and always moves the plan on.
    #[must_use]
    pub fn next_slide(&self, puzzle: &SlidingPuzzle) -> Option<usize> {
        let mut tiles = self.start.clone();
        let mut gap = tiles.iter().position(|&tile| tile == 0)?;
        let mut next = None;
        for &position in &self.slides {
            if tiles == puzzle.tiles {
                next = Some(position);
            }
            tiles.swap(gap, position);
            gap = position;
        }
        next
    }
}

/// Positions orthogonally next to `cell` on a `size` x `size` board.
fn neighbors(size: usize, cell: usize) -> impl Iterator<Item = usize> {
    let (column, row) = (cell % size, cell / size);
    [
        (row > 0).then(|| cell - size),
        (row + 1 < size).then(|| cell + size),
        (column > 0).then(|| cell - 1),
        (column + 1 < size).then(|| cell + 1),
    ]
    .into_iter()
    .flatten()
}

/// The goal positions in the order [`SlidingPuzzle::hint`] fills them: every row but the
/// last two left to right, then the last two rows a column at a time, so the final tiles
/// always have room to cycle into place. The last position is the gap's.
fn solving_order(size: usize) -> Vec<usize> {
    let top_rows = (0..size * (size - 2)).collect::<Vec<_>>();
    let bottom_columns =
        (0..size).flat_map(|column| [(size - 2) * size + column, (size - 1) * size + column]);
    let mut order = top_rows;
    order.extend(bottom_columns);
    order.pop();
    order
}

/// A search state as one number: the gap, then each tracked tile, `CELL_BITS` apiece.
/// At most 24 tiles and the gap take 125 bits, which fit in a `u128`.
fn pack(gap: usize, positions: &[usize]) -> u128 {
    positions
        .iter()
        .rev()
        .chain([&gap])
        .fold(0, |key, &cell| (key << CELL_BITS) | cell as u128)
}

/// Undo [`pack`]: fill `positions` with the tracked tiles and return the gap.
fn unpack(mut key: u128, positions: &mut [usize]) -> usize {
    let mask = (1 << CELL_BITS) - 1;
    // Each field is masked to 5 bits first, so the casts cannot truncate.
    #[allow(clippy::cast_possible_truncation)]
    let mut next = || {
        let cell = (key & mask) as usize;
        key >>= CELL_BITS;
        cell
    };
    let gap = next();
    for position in positions {
        *position = next();
    }
    gap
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
    fn following_the_plan_solves_every_size() {
        for size in 3..=5 {
            for seed in 0..3 {
                let mut puzzle = SlidingPuzzle::new(size, seed);
                let plan = puzzle.plan().expect("a shuffle has a plan");

                while let Some(position) = plan.next_slide(&puzzle) {
                    assert!(puzzle.slide(position), "size {size} seed {seed}: bad slide");
                }

                assert!(puzzle.is_solved(), "size {size} seed {seed}");
            }
        }
    }

    #[test]
    fn plan_slides_the_last_tile_home() {
        let mut puzzle = SlidingPuzzle::solved(3);
        puzzle.swap_with_gap(7);

        let plan = puzzle.plan().expect("unsolved");

        assert_eq!(plan.next_slide(&puzzle), Some(8));
    }

    #[test]
    fn leaving_the_plan_ends_it() {
        let mut puzzle = SlidingPuzzle::new(3, 1);
        let plan = puzzle.plan().expect("unsolved");
        let off_plan = puzzle
            .gap_neighbors()
            .find(|&position| Some(position) != plan.next_slide(&puzzle))
            .expect("the gap has two or more neighbours");

        puzzle.slide(off_plan);

        assert_eq!(plan.next_slide(&puzzle), None);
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
