//! Hex on an 11 x 11 rhombus, with a Monte Carlo computer player.
//!
//! Red (player 0) joins the top and bottom edges, Blue (player 1) the left and right. Cell
//! `row * SIZE + column` touches six others: left and right, the two above at its column and
//! the next, and the two below at its column and the one before. A full board always has
//! exactly one winner, so a random game played to the end is a cheap, honest sample, and the
//! computer plays the empty cell that most often belongs to the winner of such games.

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, RngExt, SeedableRng};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Cells along each edge.
pub const SIZE: usize = 11;

/// Cells on the board.
pub const CELLS: usize = SIZE * SIZE;

/// Random games each parallel task plays, so tasks are big enough to share out.
const PLAYOUTS_PER_TASK: u32 = 250;

/// The neighbors of each cell; `None` past the edge. Built at compile time, where `as`
/// casts are exact: coordinates are checked to be on the board, and cells number below
/// 121, so they fit in a `u8`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
const NEIGHBORS: [[Option<u8>; 6]; CELLS] = {
    let mut table = [[None; 6]; CELLS];
    // (column step, row step) to each of the six neighbors.
    let steps: [(isize, isize); 6] = [(-1, 0), (1, 0), (0, -1), (1, -1), (0, 1), (-1, 1)];
    let mut cell = 0;
    while cell < CELLS {
        let (x, y) = ((cell % SIZE) as isize, (cell / SIZE) as isize);
        let mut index = 0;
        while index < 6 {
            let (nx, ny) = (x + steps[index].0, y + steps[index].1);
            if nx >= 0 && ny >= 0 && nx < SIZE as isize && ny < SIZE as isize {
                table[cell][index] = Some((ny as usize * SIZE + nx as usize) as u8);
            }
            index += 1;
        }
        cell += 1;
    }
    table
};

/// Whether `cell` is on `player`'s starting edge (the top row for Red, the left column for
/// Blue) or, with `far`, on the opposite edge.
const fn on_edge(player: u8, cell: usize, far: bool) -> bool {
    let line = if player == 0 {
        cell / SIZE
    } else {
        cell % SIZE
    };
    line == if far { SIZE - 1 } else { 0 }
}

/// Whether `player`'s stones on `board` join their two edges.
fn connects(board: &[Option<u8>; CELLS], player: u8) -> bool {
    // A depth-first search from the starting edge; `seen` is one bit per cell.
    let mut seen = 0u128;
    let mut stack: Vec<usize> = (0..CELLS)
        .filter(|&cell| on_edge(player, cell, false) && board[cell] == Some(player))
        .collect();
    for &cell in &stack {
        seen |= 1 << cell;
    }
    while let Some(cell) = stack.pop() {
        if on_edge(player, cell, true) {
            return true;
        }
        for next in NEIGHBORS[cell].into_iter().flatten().map(usize::from) {
            if seen & (1 << next) == 0 && board[next] == Some(player) {
                seen |= 1 << next;
                stack.push(next);
            }
        }
    }
    false
}

/// Win counts from random games: for each cell, how often the side to move held it, and
/// how often it held it and won.
struct Tally {
    held: [u32; CELLS],
    won: [u32; CELLS],
}

impl Tally {
    const fn new() -> Self {
        Self {
            held: [0; CELLS],
            won: [0; CELLS],
        }
    }

    fn merge(mut self, other: &Self) -> Self {
        for cell in 0..CELLS {
            self.held[cell] += other.held[cell];
            self.won[cell] += other.won[cell];
        }
        self
    }
}

/// A position of Hex.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hex {
    /// The player whose stone is on each cell.
    #[serde(with = "BigArray")]
    stones: [Option<u8>; CELLS],
    to_move: u8,
    winner: Option<u8>,
}

impl Default for Hex {
    fn default() -> Self {
        Self::new()
    }
}

impl Hex {
    /// The empty board, Red to move.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::ai::SearchGame;
    /// use gameforge_core::hex::{CELLS, Hex};
    ///
    /// assert_eq!(Hex::new().legal_moves().len(), CELLS);
    /// ```
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stones: [None; CELLS],
            to_move: 0,
            winner: None,
        }
    }

    /// The player whose stone is on `cell`.
    #[must_use]
    pub const fn stone(&self, cell: usize) -> Option<u8> {
        self.stones[cell]
    }

    /// The player to move.
    #[must_use]
    pub const fn to_move(&self) -> u8 {
        self.to_move
    }

    /// The player who joined their edges.
    #[must_use]
    pub const fn winner(&self) -> Option<u8> {
        self.winner
    }

    /// The winner's stones that touch a chain between their edges, for highlighting.
    #[must_use]
    pub fn winning_chain(&self) -> Vec<u8> {
        let Some(winner) = self.winner else {
            return Vec::new();
        };
        // A stone is on the chain if the edges stop joining without it.
        (0..CELLS)
            .filter(|&cell| self.stones[cell] == Some(winner))
            .filter(|&cell| {
                let mut without = self.stones;
                without[cell] = None;
                !connects(&without, winner)
            })
            .filter_map(|cell| u8::try_from(cell).ok())
            .collect()
    }

    /// One random game from here to a full board, counted into `tally`.
    fn playout<R: Rng + ?Sized>(&self, empty: &mut [u8], tally: &mut Tally, rng: &mut R) {
        empty.shuffle(rng);
        let mut board = self.stones;
        // The side to move takes the first, third, fifth... cells of the shuffle.
        let mut owner = self.to_move;
        for &cell in empty.iter() {
            board[usize::from(cell)] = Some(owner);
            owner = 1 - owner;
        }
        let won = connects(&board, self.to_move);
        for cell in empty.iter().map(|&cell| usize::from(cell)) {
            if board[cell] == Some(self.to_move) {
                tally.held[cell] += 1;
                tally.won[cell] += u32::from(won);
            }
        }
    }

    /// The empty cell whose holder won the largest share of `playouts` random games.
    fn best_by_playouts<R: Rng + ?Sized>(&self, playouts: u32, rng: &mut R) -> Option<u8> {
        let empty = self.legal_moves();
        let tasks = playouts.div_ceil(PLAYOUTS_PER_TASK);
        let seed: u64 = rng.random();
        // Each task has its own generator, seeded from one draw, so results repeat.
        let tally = (0..tasks)
            .into_par_iter()
            .map(|task| {
                let mut rng = StdRng::seed_from_u64(seed ^ u64::from(task));
                let mut cells = empty.clone();
                let mut tally = Tally::new();
                for _ in 0..PLAYOUTS_PER_TASK {
                    self.playout(&mut cells, &mut tally, &mut rng);
                }
                tally
            })
            .reduce(Tally::new, |total, part| total.merge(&part));
        empty.into_iter().max_by(|&a, &b| {
            let share = |cell: u8| {
                let cell = usize::from(cell);
                f64::from(tally.won[cell]) / f64::from(tally.held[cell].max(1))
            };
            share(a).total_cmp(&share(b))
        })
    }

    /// A cell that wins at once for `player`, if any.
    fn winning_cell(&self, player: u8) -> Option<u8> {
        self.legal_moves().into_iter().find(|&cell| {
            let mut board = self.stones;
            board[usize::from(cell)] = Some(player);
            connects(&board, player)
        })
    }
}

impl SearchGame for Hex {
    type Move = u8;

    /// Random games to play (the first value) and random-move chance at `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (2_000, 0.25),
            Difficulty::Medium => (20_000, 0.0),
            Difficulty::Hard => (300_000, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<u8> {
        if self.winner.is_some() {
            return Vec::new();
        }
        (0..CELLS)
            .filter(|&cell| self.stones[cell].is_none())
            .filter_map(|cell| u8::try_from(cell).ok())
            .collect()
    }

    fn play(&self, cell: u8) -> Self {
        let mut next = *self;
        next.stones[usize::from(cell)] = Some(self.to_move);
        if connects(&next.stones, self.to_move) {
            next.winner = Some(self.to_move);
        }
        next.to_move = 1 - self.to_move;
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move
    }

    fn terminal_score(&self) -> Option<i32> {
        // Only the player who just moved can have joined their edges.
        self.winner.map(|_| -WIN_SCORE)
    }

    /// Unused: the computer samples random games ([`Self::choose_move`]) instead of
    /// searching the tree.
    fn evaluate(&self) -> i32 {
        0
    }

    /// Win at once, else stop the opponent winning at once, else play the cell that won
    /// most often in `playouts` random games.
    fn choose_move<R: Rng + ?Sized>(
        &self,
        playouts: u32,
        random_chance: f64,
        rng: &mut R,
    ) -> Option<u8> {
        if self.winner.is_some() {
            return None;
        }
        if random_chance > 0.0 && rng.random_bool(random_chance.clamp(0.0, 1.0)) {
            let moves = self.legal_moves();
            return moves.get(rng.random_range(0..moves.len())).copied();
        }
        self.winning_cell(self.to_move)
            .or_else(|| self.winning_cell(1 - self.to_move))
            .or_else(|| self.best_by_playouts(playouts, rng))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(column: usize, row: usize) -> u8 {
        u8::try_from(row * SIZE + column).expect("on the board")
    }

    #[test]
    fn cells_have_six_neighbors_inside_and_fewer_on_the_edges() {
        let count = |cell: usize| NEIGHBORS[cell].iter().flatten().count();
        assert_eq!(count(usize::from(at(5, 5))), 6);
        // The acute corners touch two cells, the obtuse ones three.
        assert_eq!(count(0), 2);
        assert_eq!(count(CELLS - 1), 2);
        assert_eq!(count(SIZE - 1), 3);
        assert!(NEIGHBORS[usize::from(at(5, 5))].contains(&Some(at(6, 4))));
        assert!(NEIGHBORS[usize::from(at(5, 5))].contains(&Some(at(4, 6))));
    }

    #[test]
    fn red_wins_by_joining_top_and_bottom() {
        // Red plays straight down column 3; Blue plays down column 8, which joins nothing.
        let mut game = Hex::new();
        for row in 0..SIZE {
            game = game.play(at(3, row));
            if game.winner().is_none() {
                game = game.play(at(8, row));
            }
        }
        assert_eq!(game.winner(), Some(0));
        assert_eq!(game.terminal_score(), Some(-WIN_SCORE));
        assert_eq!(game.legal_moves(), []);
        assert_eq!(game.winning_chain().len(), SIZE);
    }

    #[test]
    fn a_full_random_board_always_has_one_winner() {
        let mut rng = StdRng::seed_from_u64(4);
        for _ in 0..50 {
            let mut empty = Hex::new().legal_moves();
            let mut tally = Tally::new();
            Hex::new().playout(&mut empty, &mut tally, &mut rng);
            let mut board = [None; CELLS];
            for (turn, &cell) in empty.iter().enumerate() {
                board[usize::from(cell)] = Some(u8::from(turn % 2 == 1));
            }
            assert_ne!(connects(&board, 0), connects(&board, 1));
        }
    }

    #[test]
    fn the_computer_takes_a_win_and_blocks_one() {
        // Red holds the left column down to the second-last row: only the corner below
        // finishes the chain.
        let mut game = Hex::new();
        for row in 0..SIZE - 1 {
            game = game.play(at(0, row));
            game = game.play(at(9, (row + 3) % SIZE));
        }
        let mut rng = StdRng::seed_from_u64(2);
        let win = game.choose_move(100, 0.0, &mut rng).expect("a move");
        assert_eq!(win, at(0, SIZE - 1));

        // With Blue to move instead, Blue must take a cell that stops Red.
        let blue_turn = Hex { to_move: 1, ..game };
        let block = blue_turn.choose_move(100, 0.0, &mut rng).expect("a move");
        assert_eq!(blue_turn.play(block).winning_cell(0), None);
    }
}
