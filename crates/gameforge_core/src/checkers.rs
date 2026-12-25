//! Checkers (American rules): forced captures, multi-jumps, kings and a 40-move draw rule.

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

/// Squares per side.
pub const SIZE: usize = 8;
/// Longest jump path stored: a start square plus up to 11 landings, more than any
/// legal checkers capture needs.
const MAX_PATH: usize = 12;
/// Plies with no capture and no man moving before the game is drawn (40 moves each).
const DRAW_PLIES: u8 = 80;

/// A piece on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Piece {
    /// 0 for Dark, who starts at the bottom and moves up; 1 for Light.
    pub owner: u8,
    /// Kings move and jump in all four diagonal directions.
    pub king: bool,
}

/// A move: the squares a piece visits, start first. Each step is a slide (one move only)
/// or a jump over the square between two path squares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Move {
    path: [u8; MAX_PATH],
    len: u8,
}

impl Move {
    /// A path that has only its starting square so far.
    fn start(from: u8) -> Self {
        let mut path = [0; MAX_PATH];
        path[0] = from;
        Self { path, len: 1 }
    }

    fn new(from: u8, to: u8) -> Self {
        let mut path = [0; MAX_PATH];
        path[0] = from;
        path[1] = to;
        Self { path, len: 2 }
    }

    fn extended(mut self, to: u8) -> Self {
        self.path[usize::from(self.len)] = to;
        self.len += 1;
        self
    }

    /// The squares visited, start first; squares are `row * 8 + column`, row 0 at the top.
    #[must_use]
    pub fn path(&self) -> &[u8] {
        &self.path[..usize::from(self.len)]
    }

    /// The starting square.
    #[must_use]
    pub fn from(&self) -> u8 {
        self.path[0]
    }

    /// The final square.
    #[must_use]
    pub fn to(&self) -> u8 {
        self.path[usize::from(self.len) - 1]
    }

    /// Whether the move captures (jumps two rows at a time).
    #[must_use]
    pub fn is_capture(&self) -> bool {
        self.path[0].abs_diff(self.path[1]) > 9
    }

    /// The squares of the pieces captured.
    pub fn captured(&self) -> impl Iterator<Item = u8> + '_ {
        let capture = self.is_capture();
        self.path()
            .windows(2)
            .filter(move |_| capture)
            .map(|step| u8::midpoint(step[0], step[1]))
    }
}

/// Diagonal steps as (row change, column change).
const DIRECTIONS: [(i8, i8); 4] = [(-1, -1), (-1, 1), (1, -1), (1, 1)];

/// The square `steps` diagonal steps from `square` in `direction`, if on the board.
fn step(square: u8, (row_step, column_step): (i8, i8), steps: i8) -> Option<u8> {
    let row = i8::try_from(square / 8).ok()? + row_step * steps;
    let column = i8::try_from(square % 8).ok()? + column_step * steps;
    let on_board = (0..8).contains(&row) && (0..8).contains(&column);
    on_board
        .then(|| u8::try_from(row * 8 + column).ok())
        .flatten()
}

/// A Checkers position. Dark (player 0) moves first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Checkers {
    #[serde(with = "BigArray")]
    squares: [Option<Piece>; SIZE * SIZE],
    to_move: u8,
    /// Plies since the last capture or man move, for the draw rule.
    quiet_plies: u8,
}

impl Default for Checkers {
    fn default() -> Self {
        Self::new()
    }
}

impl Checkers {
    /// The starting position: 12 men each on the dark squares of the three nearest rows.
    #[must_use]
    pub fn new() -> Self {
        let mut squares = [None; SIZE * SIZE];
        for (index, square) in squares.iter_mut().enumerate() {
            let (row, column) = (index / SIZE, index % SIZE);
            if (row + column) % 2 == 1 {
                let owner = match row {
                    0..=2 => Some(1),
                    5..=7 => Some(0),
                    _ => None,
                };
                *square = owner.map(|owner| Piece { owner, king: false });
            }
        }
        Self {
            squares,
            to_move: 0,
            quiet_plies: 0,
        }
    }

    /// The player (0 Dark, 1 Light) whose turn it is.
    #[must_use]
    pub fn to_move(&self) -> u8 {
        self.to_move
    }

    /// The piece on `square` (`row * 8 + column`), if any.
    #[must_use]
    pub fn piece(&self, square: u8) -> Option<Piece> {
        self.squares.get(usize::from(square)).copied().flatten()
    }

    /// Whether the game is drawn by the 40-move rule.
    #[must_use]
    pub fn is_draw(&self) -> bool {
        self.quiet_plies >= DRAW_PLIES
    }

    /// The winner, if the side to move has no legal move (no pieces or all blocked).
    #[must_use]
    pub fn winner(&self) -> Option<u8> {
        (!self.is_draw() && self.moves().is_empty()).then_some(1 - self.to_move)
    }

    /// Whether the game has ended.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.is_draw() || self.moves().is_empty()
    }

    /// Directions a piece may move in: forward for men, all four for kings.
    fn directions(piece: Piece) -> impl Iterator<Item = (i8, i8)> {
        let forward = if piece.owner == 0 { -1 } else { 1 };
        DIRECTIONS
            .into_iter()
            .filter(move |&(row_step, _)| piece.king || row_step == forward)
    }

    /// The row where `owner`'s men are crowned.
    const fn crown_row(owner: u8) -> u8 {
        if owner == 0 { 0 } else { 7 }
    }

    /// Every capture sequence continuing `partial` from its last square, with
    /// `board` reflecting the jumps so far (captured pieces removed). Appends finished
    /// sequences to `out`.
    fn extend_jumps(board: &[Option<Piece>; 64], piece: Piece, partial: Move, out: &mut Vec<Move>) {
        let at = partial.to();
        let mut extended = false;
        for direction in Self::directions(piece) {
            let (Some(over), Some(land)) = (step(at, direction, 1), step(at, direction, 2)) else {
                continue;
            };
            let enemy = board[usize::from(over)].is_some_and(|other| other.owner != piece.owner);
            if !enemy || board[usize::from(land)].is_some() {
                continue;
            }
            extended = true;
            let next = partial.extended(land);
            // A man reaching the crown row is crowned, which ends the move.
            if !piece.king && land / 8 == Self::crown_row(piece.owner) {
                out.push(next);
                continue;
            }
            let mut after = *board;
            after[usize::from(over)] = None;
            if usize::from(next.len) < MAX_PATH {
                Self::extend_jumps(&after, piece, next, out);
            } else {
                out.push(next);
            }
        }
        if !extended && partial.len > 1 {
            out.push(partial);
        }
    }

    /// Every legal move for the side to move. Captures are mandatory, so if any exist
    /// only captures are returned.
    #[must_use]
    pub fn moves(&self) -> Vec<Move> {
        if self.is_draw() {
            return Vec::new();
        }
        let own = (0..64u8).filter_map(|square| {
            self.piece(square)
                .filter(|piece| piece.owner == self.to_move)
                .map(|piece| (square, piece))
        });
        let mut captures = Vec::new();
        for (square, piece) in own.clone() {
            // Lift the piece off the board while it jumps, so it never blocks itself.
            let mut board = self.squares;
            board[usize::from(square)] = None;
            Self::extend_jumps(&board, piece, Move::start(square), &mut captures);
        }
        if !captures.is_empty() {
            return captures;
        }
        own.flat_map(|(square, piece)| {
            Self::directions(piece)
                .filter_map(move |direction| step(square, direction, 1))
                .filter(|&to| self.piece(to).is_none())
                .map(move |to| Move::new(square, to))
        })
        .collect()
    }

    /// Play `mv`, which must be one of [`moves`](Self::moves).
    ///
    /// # Returns
    ///
    /// Whether the move was legal and played.
    pub fn play_move(&mut self, mv: &Move) -> bool {
        if !self.moves().contains(mv) {
            return false;
        }
        self.apply(mv);
        true
    }

    fn apply(&mut self, mv: &Move) {
        let Some(mut piece) = self.squares[usize::from(mv.from())].take() else {
            return;
        };
        for captured in mv.captured() {
            self.squares[usize::from(captured)] = None;
        }
        let quiet = piece.king && !mv.is_capture();
        if mv.to() / 8 == Self::crown_row(piece.owner) {
            piece.king = true;
        }
        self.squares[usize::from(mv.to())] = Some(piece);
        self.quiet_plies = if quiet { self.quiet_plies + 1 } else { 0 };
        self.to_move = 1 - self.to_move;
    }
}

impl SearchGame for Checkers {
    type Move = Move;

    /// Search depth and random-move chance for a computer at `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (2, 0.25),
            Difficulty::Medium => (6, 0.05),
            Difficulty::Hard => (10, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<Move> {
        let mut moves = self.moves();
        // Longer captures first: they tend to be best, which helps alpha-beta prune.
        moves.sort_by_key(|mv| std::cmp::Reverse(mv.len));
        moves
    }

    fn play(&self, mv: Move) -> Self {
        let mut next = *self;
        next.apply(&mv);
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move
    }

    fn terminal_score(&self) -> Option<i32> {
        if self.is_draw() {
            Some(0)
        } else if self.moves().is_empty() {
            Some(-WIN_SCORE)
        } else {
            None
        }
    }

    /// Material (kings worth more than men), advancement of men toward the crown row,
    /// and a bonus for keeping the back row guarded.
    fn evaluate(&self) -> i32 {
        let mut score = 0;
        for square in 0..64u8 {
            let Some(piece) = self.piece(square) else {
                continue;
            };
            let row = i32::from(square / 8);
            let value = if piece.king {
                160
            } else {
                // Rows advanced from the owner's back row, 0 to 6.
                let advanced = if piece.owner == 0 { 7 - row } else { row };
                let back_row = if advanced == 0 { 8 } else { 0 };
                100 + 3 * advanced + back_row
            };
            score += if piece.owner == self.to_move {
                value
            } else {
                -value
            };
        }
        score
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::ai::best_move;

    const fn sq(row: u8, column: u8) -> u8 {
        row * 8 + column
    }

    /// A position with only the given pieces.
    fn position(pieces: &[(u8, u8, bool)], to_move: u8) -> Checkers {
        let mut game = Checkers {
            squares: [None; 64],
            to_move,
            quiet_plies: 0,
        };
        for &(square, owner, king) in pieces {
            game.squares[usize::from(square)] = Some(Piece { owner, king });
        }
        game
    }

    #[test]
    fn opening_has_seven_moves_and_24_pieces() {
        let game = Checkers::new();

        assert_eq!(game.moves().len(), 7);
        assert_eq!((0..64).filter(|&s| game.piece(s).is_some()).count(), 24);
    }

    #[test]
    fn captures_are_mandatory() {
        // Dark man at f3 (row 5, col 5) can jump Light at e4 (row 4, col 4).
        let game = position(
            &[
                (sq(5, 5), 0, false),
                (sq(4, 4), 1, false),
                (sq(5, 1), 0, false),
            ],
            0,
        );

        let moves = game.moves();

        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].path(), [sq(5, 5), sq(3, 3)]);
        assert_eq!(moves[0].captured().collect::<Vec<_>>(), [sq(4, 4)]);
    }

    #[test]
    fn multi_jumps_must_continue() {
        let game = position(
            &[
                (sq(7, 0), 0, false),
                (sq(6, 1), 1, false),
                (sq(4, 3), 1, false),
                (sq(0, 7), 1, false),
            ],
            0,
        );

        let moves = game.moves();

        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].path(), [sq(7, 0), sq(5, 2), sq(3, 4)]);
        let after = game.play(moves[0]);
        assert_eq!(after.piece(sq(6, 1)), None);
        assert_eq!(after.piece(sq(4, 3)), None);
    }

    #[test]
    fn men_are_crowned_and_crowning_ends_a_jump() {
        // The Dark man jumps onto row 0 and is crowned; it may not jump on as a king.
        let game = position(
            &[
                (sq(2, 1), 0, false),
                (sq(1, 2), 1, false),
                (sq(1, 4), 1, false),
                (sq(7, 7), 1, false),
            ],
            0,
        );

        let moves = game.moves();

        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].path(), [sq(2, 1), sq(0, 3)]);
        let after = game.play(moves[0]);
        assert_eq!(
            after.piece(sq(0, 3)),
            Some(Piece {
                owner: 0,
                king: true
            })
        );
        assert_eq!(
            after.piece(sq(1, 4)),
            Some(Piece {
                owner: 1,
                king: false
            })
        );
    }

    #[test]
    fn men_move_forward_only_and_kings_both_ways() {
        let man = position(&[(sq(4, 3), 0, false), (sq(0, 1), 1, false)], 0);
        let king = position(&[(sq(4, 3), 0, true), (sq(0, 1), 1, false)], 0);

        assert_eq!(man.moves().len(), 2);
        assert_eq!(king.moves().len(), 4);
    }

    #[test]
    fn a_player_with_no_moves_loses() {
        // Dark has no pieces left.
        let game = position(&[(sq(0, 1), 1, false)], 0);

        assert_eq!(game.winner(), Some(1));
        assert_eq!(game.terminal_score(), Some(-WIN_SCORE));
    }

    #[test]
    fn quiet_king_moves_lead_to_a_draw() {
        let mut game = position(&[(sq(4, 3), 0, true), (sq(0, 1), 1, true)], 0);
        game.quiet_plies = DRAW_PLIES - 1;

        let mv = game.moves()[0];
        game.play_move(&mv);

        assert!(game.is_draw());
        assert_eq!(game.winner(), None);
        assert_eq!(game.moves(), []);
    }

    #[test]
    fn illegal_moves_are_refused() {
        let mut game = Checkers::new();

        assert!(!game.play_move(&Move::new(sq(5, 0), sq(3, 2))));
        assert_eq!(game, Checkers::new());
    }

    #[test]
    fn computer_takes_a_double_jump() {
        let game = position(
            &[
                (sq(7, 0), 0, false),
                (sq(6, 1), 1, false),
                (sq(4, 3), 1, false),
                (sq(5, 7), 0, false),
                (sq(0, 1), 1, false),
            ],
            0,
        );
        let mut rng = StdRng::seed_from_u64(3);

        let mv = best_move(&game, 4, 0.0, &mut rng).expect("a move");

        assert_eq!(mv.path().len(), 3);
    }

    #[test]
    fn random_games_end_and_never_stack_pieces() {
        let mut rng = StdRng::seed_from_u64(11);
        for _ in 0..10 {
            let mut game = Checkers::new();
            let mut plies = 0;
            while let Some(mv) = best_move(&game, 1, 1.0, &mut rng) {
                let pieces_before = (0..64).filter(|&s| game.piece(s).is_some()).count();
                game = game.play(mv);
                let pieces_after = (0..64).filter(|&s| game.piece(s).is_some()).count();
                assert_eq!(pieces_before - pieces_after, mv.captured().count());
                plies += 1;
                assert!(plies < 1000, "a game must end");
            }
            assert!(game.is_over());
        }
    }
}
