//! Nine Men's Morris on bitboards, with an evaluation for the alpha-beta search.
//!
//! The board has 24 points on three nested squares joined at their midpoints. Each player
//! places nine pieces, then slides them to neighboring points; with only three left, a
//! player's pieces may fly to any empty point. Three in a line (a mill) removes one of
//! the opponent's pieces, preferring pieces outside mills. A player left with two pieces,
//! or with no move, loses; fifty moves in a row without a capture draw the game.
//!
//! Each player's pieces are one `u32`, bit `ring * 8 + place` for the point at `place`
//! (clockwise from the top-left corner) on `ring` (0 outermost).

use serde::{Deserialize, Serialize};

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Points on the board.
pub const POINTS: usize = 24;

/// Pieces each player places.
pub const PIECES: u8 = 9;

/// Moves without a capture, once all pieces are placed, that draw the game.
pub const QUIET_LIMIT: u8 = 50;

/// Each point's place on a 7 x 7 grid, as (column, row).
pub const COORDINATES: [(u8, u8); POINTS] = {
    // `const` blocks run at compile time, where only `while` loops are allowed. Each
    // ring's eight places run clockwise from its top-left corner, `ring` steps inside
    // the edge of the grid.
    let mut table = [(0, 0); POINTS];
    let mut ring: u8 = 0;
    while ring < 3 {
        let low = ring;
        let high = 6 - low;
        let places = [
            (low, low),
            (3, low),
            (high, low),
            (high, 3),
            (high, high),
            (3, high),
            (low, high),
            (low, 3),
        ];
        let mut place = 0;
        while place < 8 {
            table[ring as usize * 8 + place] = places[place];
            place += 1;
        }
        ring += 1;
    }
    table
};

/// The neighbors of each point, as bits.
const NEIGHBORS: [u32; POINTS] = {
    let mut table = [0; POINTS];
    let mut point = 0;
    while point < POINTS {
        let (ring, place) = (point / 8, point % 8);
        // Along the ring, both ways.
        table[point] |= 1 << (ring * 8 + (place + 1) % 8);
        table[point] |= 1 << (ring * 8 + (place + 7) % 8);
        // Midpoints join the rings inside and outside.
        if place % 2 == 1 {
            if ring > 0 {
                table[point] |= 1 << (point - 8);
            }
            if ring < 2 {
                table[point] |= 1 << (point + 8);
            }
        }
        point += 1;
    }
    table
};

/// Every mill: three sides of each ring's square and the four lines across the rings.
const MILLS: [u32; 16] = {
    let mut table = [0; 16];
    let mut count = 0;
    let mut ring = 0;
    while ring < 3 {
        let mut side = 0;
        while side < 4 {
            let start = side * 2;
            table[count] = (1 << (ring * 8 + start))
                | (1 << (ring * 8 + start + 1))
                | (1 << (ring * 8 + (start + 2) % 8));
            count += 1;
            side += 1;
        }
        ring += 1;
    }
    let mut place = 1;
    while place < 8 {
        table[count] = (1 << place) | (1 << (place + 8)) | (1 << (place + 16));
        count += 1;
        place += 2;
    }
    table
};

/// One move: a piece placed (`from` is `None`) or moved to `to`, and the opponent's piece
/// it removes when it closes a mill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Move {
    /// The point the piece leaves, or `None` when placing a new piece.
    pub from: Option<u8>,
    /// The point the piece goes to.
    pub to: u8,
    /// The opponent's piece removed, when the move closes a mill.
    pub remove: Option<u8>,
}

/// A position of Nine Men's Morris.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Morris {
    pieces: [u32; 2],
    /// Pieces each player has still to place.
    in_hand: [u8; 2],
    to_move: u8,
    /// Moves since the last capture, once both players have placed every piece.
    quiet: u8,
}

impl Default for Morris {
    fn default() -> Self {
        Self::new()
    }
}

impl Morris {
    /// The empty board, White (player 0) to place first.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::ai::SearchGame;
    /// use gameforge_core::morris::{Morris, POINTS};
    ///
    /// let game = Morris::new();
    /// assert_eq!(game.legal_moves().len(), POINTS);
    /// ```
    #[must_use]
    pub const fn new() -> Self {
        Self {
            pieces: [0; 2],
            in_hand: [PIECES; 2],
            to_move: 0,
            quiet: 0,
        }
    }

    /// The player whose piece is on `point`.
    #[must_use]
    pub fn piece(&self, point: usize) -> Option<u8> {
        (0..2).find(|&player| self.pieces[usize::from(player)] & (1 << point) != 0)
    }

    /// Pieces `player` has still to place.
    #[must_use]
    pub const fn in_hand(&self, player: u8) -> u8 {
        self.in_hand[player as usize]
    }

    /// Pieces `player` has on the board.
    #[must_use]
    pub const fn on_board(&self, player: u8) -> u32 {
        self.pieces[player as usize].count_ones()
    }

    /// The player to move.
    #[must_use]
    pub const fn to_move(&self) -> u8 {
        self.to_move
    }

    /// Moves since the last capture, once every piece is placed.
    #[must_use]
    pub const fn quiet_moves(&self) -> u8 {
        self.quiet
    }

    /// Whether `player`'s pieces may fly: all placed, and only three left.
    #[must_use]
    pub const fn can_fly(&self, player: u8) -> bool {
        self.in_hand[player as usize] == 0 && self.pieces[player as usize].count_ones() == 3
    }

    /// The points of every mill on the board, as bits, for highlighting.
    #[must_use]
    pub fn mills(&self) -> u32 {
        MILLS
            .iter()
            .filter(|&&mill| self.pieces.iter().any(|&own| own & mill == mill))
            .fold(0, |all, mill| all | mill)
    }

    /// The winner, once the game is over and someone has won.
    #[must_use]
    pub fn winner(&self) -> Option<u8> {
        self.terminal_score()
            .filter(|&score| score != 0)
            .map(|_| 1 - self.to_move)
    }

    /// Whether the game is over.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.terminal_score().is_some()
    }

    fn empty(&self) -> u32 {
        !(self.pieces[0] | self.pieces[1]) & ((1 << POINTS) - 1)
    }

    /// Whether `own` (a player's pieces after a move to `to`) closes a mill through `to`.
    fn closes_mill(own: u32, to: u8) -> bool {
        MILLS
            .iter()
            .any(|&mill| mill & (1 << to) != 0 && own & mill == mill)
    }

    /// The opponent pieces a mill may remove: those outside mills, or any if none is.
    fn removable(&self, opponent: usize) -> u32 {
        let theirs = self.pieces[opponent];
        let in_mills = MILLS
            .iter()
            .filter(|&&mill| theirs & mill == mill)
            .fold(0, |all, mill| all | mill);
        let free = theirs & !in_mills;
        if free == 0 { theirs } else { free }
    }

    /// Add the moves from `from` to `to`, one per possible removal if it closes a mill.
    fn push_moves(&self, moves: &mut Vec<Move>, from: Option<u8>, to: u8) {
        let me = usize::from(self.to_move);
        let mut own = self.pieces[me] | (1 << to);
        if let Some(from) = from {
            own &= !(1 << from);
        }
        if Self::closes_mill(own, to) {
            let removable = self.removable(1 - me);
            // Closing a mill always removes something, so the search tries these first.
            moves.extend(bits(removable).map(|remove| Move {
                from,
                to,
                remove: Some(remove),
            }));
        } else {
            moves.push(Move {
                from,
                to,
                remove: None,
            });
        }
    }

    /// Whether the side to move has any move, checked on the bits without listing them.
    fn has_move(&self) -> bool {
        let me = usize::from(self.to_move);
        let empty = self.empty();
        // Placing or flying needs only an empty point.
        if self.in_hand[me] > 0 || self.can_fly(self.to_move) {
            return empty != 0;
        }
        bits(self.pieces[me]).any(|from| NEIGHBORS[usize::from(from)] & empty != 0)
    }

    /// Every legal move, without checking whether the game is over.
    fn moves(&self) -> Vec<Move> {
        let me = usize::from(self.to_move);
        let empty = self.empty();
        let mut moves = Vec::new();
        if self.in_hand[me] > 0 {
            for to in bits(empty) {
                self.push_moves(&mut moves, None, to);
            }
            return moves;
        }
        let flying = self.can_fly(self.to_move);
        for from in bits(self.pieces[me]) {
            let targets = if flying {
                empty
            } else {
                NEIGHBORS[usize::from(from)] & empty
            };
            for to in bits(targets) {
                self.push_moves(&mut moves, Some(from), to);
            }
        }
        // Captures first: searching them early prunes far more.
        moves.sort_by_key(|mv| mv.remove.is_none());
        moves
    }

    /// Whether `player` is down to two pieces with none left to place.
    fn beaten(&self, player: usize) -> bool {
        u32::from(self.in_hand[player]) + self.pieces[player].count_ones() < 3
    }
}

/// The point numbers of the set bits of `mask`, lowest first.
fn bits(mask: u32) -> impl Iterator<Item = u8> {
    // `trailing_zeros` finds the lowest set bit; clearing it walks the bits in order.
    std::iter::successors((mask != 0).then_some(mask), |&rest| {
        let next = rest & (rest - 1);
        (next != 0).then_some(next)
    })
    // At most 24 bits are set, so the bit number fits in a `u8`.
    .map(|rest| u8::try_from(rest.trailing_zeros()).unwrap_or(u8::MAX))
}

impl SearchGame for Morris {
    type Move = Move;

    /// Search depth and random-move chance for a computer at `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (2, 0.3),
            Difficulty::Medium => (4, 0.05),
            Difficulty::Hard => (7, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<Move> {
        if self.is_over() {
            return Vec::new();
        }
        self.moves()
    }

    fn play(&self, mv: Move) -> Self {
        let mut next = *self;
        let me = usize::from(self.to_move);
        match mv.from {
            Some(from) => next.pieces[me] &= !(1 << from),
            None => next.in_hand[me] = next.in_hand[me].saturating_sub(1),
        }
        next.pieces[me] |= 1 << mv.to;
        let placing = next.in_hand.iter().any(|&left| left > 0);
        if let Some(remove) = mv.remove {
            next.pieces[1 - me] &= !(1 << remove);
            next.quiet = 0;
        } else if !placing && mv.from.is_some() {
            next.quiet = next.quiet.saturating_add(1);
        }
        next.to_move = 1 - self.to_move;
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move
    }

    fn terminal_score(&self) -> Option<i32> {
        let me = usize::from(self.to_move);
        if self.beaten(me) || !self.has_move() {
            Some(-WIN_SCORE)
        } else if self.beaten(1 - me) {
            Some(WIN_SCORE)
        } else if self.quiet >= QUIET_LIMIT {
            Some(0)
        } else {
            None
        }
    }

    /// Material first, then mills, open two-in-a-rows and room to move.
    fn evaluate(&self) -> i32 {
        let me = usize::from(self.to_move);
        let empty = self.empty();
        let side = |player: usize| -> i32 {
            let own = self.pieces[player];
            let material = i32::from(self.in_hand[player]) + own.count_ones().cast_signed();
            let mut mills = 0;
            let mut twos = 0;
            for &mill in &MILLS {
                let held = (own & mill).count_ones();
                if held == 3 {
                    mills += 1;
                } else if held == 2 && empty & mill != 0 {
                    twos += 1;
                }
            }
            let mobility: i32 = bits(own)
                .map(|point| {
                    (NEIGHBORS[usize::from(point)] & empty)
                        .count_ones()
                        .cast_signed()
                })
                .sum();
            material * 100 + mills * 20 + twos * 12 + mobility * 3
        };
        side(me) - side(1 - me)
    }
}

#[cfg(test)]
mod tests {
    use rand::{RngExt, SeedableRng};

    use super::*;

    fn point(column: u8, row: u8) -> u8 {
        let index = COORDINATES
            .iter()
            .position(|&place| place == (column, row))
            .expect("a point of the board");
        u8::try_from(index).expect("small")
    }

    fn place(game: Morris, to: u8) -> Morris {
        let mv = game
            .legal_moves()
            .into_iter()
            .find(|mv| mv.to == to && mv.from.is_none())
            .expect("an empty point");
        game.play(mv)
    }

    #[test]
    fn has_move_agrees_with_the_move_list() {
        let mut game = Morris::new();
        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        while !game.is_over() {
            assert_eq!(game.has_move(), !game.moves().is_empty());
            let moves = game.legal_moves();
            game = game.play(moves[rng.random_range(0..moves.len())]);
        }
        assert_eq!(game.has_move(), !game.moves().is_empty());
    }

    #[test]
    fn the_board_has_its_lines_and_neighbors() {
        assert_eq!(COORDINATES[0], (0, 0));
        assert_eq!(COORDINATES[9], (3, 1));
        assert_eq!(COORDINATES[23], (2, 3));
        // The top midpoint of the outer square touches both corners and the middle ring.
        assert_eq!(NEIGHBORS[1], 0b101 | (1 << 9));
        // A corner touches only the two midpoints beside it.
        assert_eq!(NEIGHBORS[0].count_ones(), 2);
        assert!(MILLS.iter().all(|mill| mill.count_ones() == 3));
        let all = MILLS.iter().fold(0, |all, mill| all | mill);
        assert_eq!(all, (1 << POINTS) - 1, "every point is in a mill");
    }

    #[test]
    fn closing_a_mill_removes_a_piece_outside_mills() {
        // White builds the top row of the outer square while Black places elsewhere.
        let mut game = Morris::new();
        for (white, black) in [(point(0, 0), point(1, 1)), (point(3, 0), point(5, 1))] {
            game = place(game, white);
            game = place(game, black);
        }
        let closing: Vec<Move> = game
            .legal_moves()
            .into_iter()
            .filter(|mv| mv.to == point(6, 0))
            .collect();
        assert_eq!(closing.len(), 2, "one move per Black piece to remove");
        assert!(closing.iter().all(|mv| mv.remove.is_some()));

        let after = game.play(closing[0]);
        assert_eq!(after.on_board(1), 1);
        assert_eq!(after.mills().count_ones(), 3);
    }

    #[test]
    fn moving_follows_lines_and_three_pieces_fly() {
        let mut game = Morris::new();
        game.pieces = [
            1 << 0 | 1 << 9 | 1 << 20 | 1 << 13,
            1 << 4 | 1 << 6 | 1 << 22,
        ];
        game.in_hand = [0, 0];
        let from_corner: Vec<u8> = game
            .legal_moves()
            .iter()
            .filter(|mv| mv.from == Some(0))
            .map(|mv| mv.to)
            .collect();
        assert_eq!(from_corner, [1, 7]);

        game.to_move = 1;
        assert!(game.can_fly(1));
        let from_four = game
            .legal_moves()
            .iter()
            .filter(|mv| mv.from == Some(4))
            .count();
        assert_eq!(
            from_four,
            POINTS - 7,
            "a flying piece reaches every empty point"
        );
    }

    #[test]
    fn two_pieces_or_no_moves_lose() {
        let mut game = Morris::new();
        game.pieces = [0b111 << 8, 1 << 0 | 1 << 2];
        game.in_hand = [0, 0];
        game.to_move = 1;
        assert_eq!(game.terminal_score(), Some(-WIN_SCORE));
        assert_eq!(game.winner(), Some(0));

        // White's corner piece is boxed in by Black; White cannot move.
        let mut blocked = Morris::new();
        blocked.pieces = [1 << 0, 1 << 1 | 1 << 7 | 1 << 12 | 1 << 20];
        blocked.in_hand = [0, 0];
        // Three pieces may fly, so give White a fourth that is boxed in too.
        blocked.pieces[0] |= 1 << 6 | 1 << 4 | 1 << 2;
        blocked.pieces[1] |= 1 << 5 | 1 << 3;
        assert_eq!(blocked.legal_moves(), []);
        assert_eq!(blocked.terminal_score(), Some(-WIN_SCORE));
    }

    #[test]
    fn the_search_closes_the_mill_that_wins() {
        // Black is down to three pieces; sliding 3 to 2 closes the top row and wins.
        let mut game = Morris::new();
        game.pieces = [
            1 << 0 | 1 << 1 | 1 << 3 | 1 << 5,
            1 << 12 | 1 << 14 | 1 << 20,
        ];
        game.in_hand = [0, 0];
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let mv = game.choose_move(3, 0.0, &mut rng).expect("a move");
        assert_eq!((mv.from, mv.to), (Some(3), 2));
        assert_eq!(game.play(mv).winner(), Some(0));
    }
}
