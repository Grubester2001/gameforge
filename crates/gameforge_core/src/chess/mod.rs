//! Chess: the full rules on bitboards, standard notation, PGN export and a computer player.
//!
//! Squares are numbered 0 (a1) to 63 (h8), rank by rank. Each piece type of each color is
//! one `u64` with a bit per square. Sliding attacks come from precomputed rays: the first
//! blocker along a ray is found with a single bit scan and the squares behind it are cut
//! off. Positions are small `Copy` values, so making a move copies the position instead of
//! undoing it later.

pub mod mate;
mod notation;
mod search;
mod tables;

use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;
use std::fmt;

use rand::Rng;
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};
use tables::{
    CASTLE_MASK, KING_ATTACKS, KNIGHT_ATTACKS, PAWN_ATTACKS, ZOBRIST, bishop_attacks, rook_attacks,
};

pub use notation::FenError;

/// White moves first; Black is player 1.
pub const WHITE: u8 = 0;
/// The second player.
pub const BLACK: u8 = 1;

/// The six kinds of piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// Moves one square forward (two from its start), captures diagonally.
    Pawn,
    /// Jumps in an L shape.
    Knight,
    /// Slides diagonally.
    Bishop,
    /// Slides along ranks and files.
    Rook,
    /// Slides in all eight directions.
    Queen,
    /// Steps one square in any direction.
    King,
}

impl Kind {
    /// All kinds, in the order of their index.
    pub const ALL: [Self; 6] = [
        Self::Pawn,
        Self::Knight,
        Self::Bishop,
        Self::Rook,
        Self::Queen,
        Self::King,
    ];

    /// Index 0 to 5, for tables.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The kind's name in lower case, such as "knight".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pawn => "pawn",
            Self::Knight => "knight",
            Self::Bishop => "bishop",
            Self::Rook => "rook",
            Self::Queen => "queen",
            Self::King => "king",
        }
    }

    /// Letter used in notation: P, N, B, R, Q or K.
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Self::Pawn => 'P',
            Self::Knight => 'N',
            Self::Bishop => 'B',
            Self::Rook => 'R',
            Self::Queen => 'Q',
            Self::King => 'K',
        }
    }
}

/// A piece: its color (0 White, 1 Black) and kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Piece {
    /// 0 for White, 1 for Black.
    pub color: u8,
    /// What kind of piece it is.
    pub kind: Kind,
}

/// Moves that need more than lifting a piece and putting it down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Special {
    /// An ordinary move or capture.
    None,
    /// A pawn's two-square first move, which may allow en passant.
    DoublePush,
    /// A pawn capturing a pawn that just passed it.
    EnPassant,
    /// The king's two-square castling move; the rook moves too.
    Castle,
}

/// A move from one square to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Move {
    /// Square the piece leaves.
    pub from: u8,
    /// Square it lands on.
    pub to: u8,
    /// The piece a pawn becomes on the last rank.
    pub promotion: Option<Kind>,
    /// Castling, en passant or a double pawn push.
    pub special: Special,
}

impl Move {
    const fn new(from: usize, to: usize, special: Special) -> Self {
        // Squares are below 64, so they fit in a byte.
        #[allow(clippy::cast_possible_truncation)]
        Self {
            from: from as u8,
            to: to as u8,
            promotion: None,
            special,
        }
    }
}

/// Name of a square, such as "e4".
#[must_use]
pub fn square_name(square: u8) -> String {
    let file = char::from(b'a' + square % 8);
    let rank = char::from(b'1' + square / 8);
    format!("{file}{rank}")
}

/// Castling rights, one bit each.
const WHITE_KING_SIDE: u8 = 1;
const WHITE_QUEEN_SIDE: u8 = 2;
const BLACK_KING_SIDE: u8 = 4;
const BLACK_QUEEN_SIDE: u8 = 8;

/// Index of the lowest set bit as a square.
const fn lowest(bits: u64) -> usize {
    bits.trailing_zeros() as usize
}

/// Iterate over the squares of the set bits, lowest first.
fn squares(mut bits: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        (bits != 0).then(|| {
            let square = lowest(bits);
            bits &= bits - 1;
            square
        })
    })
}

/// A chess position: pieces, side to move, castling rights, en passant square and the
/// move counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pieces: [[u64; 6]; 2],
    colors: [u64; 2],
    #[serde(with = "BigArray")]
    board: [Option<Piece>; 64],
    side: u8,
    castling: u8,
    en_passant: Option<u8>,
    halfmove: u16,
    fullmove: u16,
    hash: u64,
}

impl Default for Position {
    /// The standard starting position.
    fn default() -> Self {
        Self::from_fen(notation::START_FEN).unwrap_or_else(|_| Self::empty())
    }
}

impl Position {
    /// A board with no pieces, White to move.
    fn empty() -> Self {
        Self {
            pieces: [[0; 6]; 2],
            colors: [0; 2],
            board: [None; 64],
            side: WHITE,
            castling: 0,
            en_passant: None,
            halfmove: 0,
            fullmove: 1,
            hash: 0,
        }
    }

    /// The piece on `square`, if any.
    #[must_use]
    pub fn piece(&self, square: u8) -> Option<Piece> {
        self.board[usize::from(square)]
    }

    /// The side to move: 0 White, 1 Black.
    #[must_use]
    pub const fn side_to_move(&self) -> u8 {
        self.side
    }

    /// Half-moves since the last capture or pawn move, for the 50-move rule.
    #[must_use]
    pub const fn halfmove_clock(&self) -> u16 {
        self.halfmove
    }

    /// Zobrist hash: equal positions (for repetition) have equal hashes.
    #[must_use]
    pub const fn hash(&self) -> u64 {
        self.hash
    }

    fn put(&mut self, color: u8, kind: Kind, square: usize) {
        let bit = 1u64 << square;
        self.pieces[usize::from(color)][kind.index()] |= bit;
        self.colors[usize::from(color)] |= bit;
        self.board[square] = Some(Piece { color, kind });
        self.hash ^= ZOBRIST.pieces[usize::from(color)][kind.index()][square];
    }

    fn remove(&mut self, square: usize) -> Option<Piece> {
        let piece = self.board[square].take()?;
        let bit = 1u64 << square;
        self.pieces[usize::from(piece.color)][piece.kind.index()] &= !bit;
        self.colors[usize::from(piece.color)] &= !bit;
        self.hash ^= ZOBRIST.pieces[usize::from(piece.color)][piece.kind.index()][square];
        Some(piece)
    }

    fn occupied(&self) -> u64 {
        self.colors[0] | self.colors[1]
    }

    /// Square of `color`'s king.
    fn king_square(&self, color: u8) -> usize {
        lowest(self.pieces[usize::from(color)][Kind::King.index()])
    }

    /// Whether `square` is attacked by any piece of color `by`.
    fn attacked(&self, square: usize, by: u8) -> bool {
        let theirs = &self.pieces[usize::from(by)];
        let occupied = self.occupied();
        let diagonal = theirs[Kind::Bishop.index()] | theirs[Kind::Queen.index()];
        let straight = theirs[Kind::Rook.index()] | theirs[Kind::Queen.index()];
        // A pawn of the other color on `square` would attack exactly the squares from
        // which `by`'s pawns attack it.
        PAWN_ATTACKS[usize::from(1 - by)][square] & theirs[Kind::Pawn.index()] != 0
            || KNIGHT_ATTACKS[square] & theirs[Kind::Knight.index()] != 0
            || KING_ATTACKS[square] & theirs[Kind::King.index()] != 0
            || bishop_attacks(square, occupied) & diagonal != 0
            || rook_attacks(square, occupied) & straight != 0
    }

    /// Whether the side to move is in check.
    #[must_use]
    pub fn in_check(&self) -> bool {
        self.attacked(self.king_square(self.side), 1 - self.side)
    }

    /// Moves that obey how pieces move, before checking that the king is left safe.
    /// With `captures_only`, only captures and promotions (for the quiescence search).
    fn pseudo_moves(&self, captures_only: bool, out: &mut Vec<Move>) {
        let us = self.side;
        let own = self.colors[usize::from(us)];
        let enemy = self.colors[usize::from(1 - us)];
        let occupied = own | enemy;
        let targets = if captures_only { enemy } else { !own };
        self.pawn_moves(captures_only, out);
        let mine = &self.pieces[usize::from(us)];
        for kind in [
            Kind::Knight,
            Kind::Bishop,
            Kind::Rook,
            Kind::Queen,
            Kind::King,
        ] {
            for from in squares(mine[kind.index()]) {
                let attacks = match kind {
                    Kind::Knight => KNIGHT_ATTACKS[from],
                    Kind::Bishop => bishop_attacks(from, occupied),
                    Kind::Rook => rook_attacks(from, occupied),
                    Kind::Queen => bishop_attacks(from, occupied) | rook_attacks(from, occupied),
                    Kind::King | Kind::Pawn => KING_ATTACKS[from],
                };
                out.extend(squares(attacks & targets).map(|to| Move::new(from, to, Special::None)));
            }
        }
        if !captures_only {
            self.castling_moves(out);
        }
    }

    fn pawn_moves(&self, captures_only: bool, out: &mut Vec<Move>) {
        let us = self.side;
        let enemy = self.colors[usize::from(1 - us)];
        let empty = !self.occupied();
        let (forward, start_rank, last_rank): (isize, usize, usize) =
            if us == WHITE { (8, 1, 7) } else { (-8, 6, 0) };
        let push = |out: &mut Vec<Move>, from: usize, to: usize, special: Special| {
            if to / 8 == last_rank {
                for kind in [Kind::Queen, Kind::Knight, Kind::Rook, Kind::Bishop] {
                    let mut promotion = Move::new(from, to, special);
                    promotion.promotion = Some(kind);
                    out.push(promotion);
                }
            } else {
                out.push(Move::new(from, to, special));
            }
        };
        for from in squares(self.pieces[usize::from(us)][Kind::Pawn.index()]) {
            let one = from.wrapping_add_signed(forward);
            if empty & (1 << one) != 0 && (!captures_only || one / 8 == last_rank) {
                push(out, from, one, Special::None);
                let two = one.wrapping_add_signed(forward);
                if !captures_only && from / 8 == start_rank && empty & (1 << two) != 0 {
                    out.push(Move::new(from, two, Special::DoublePush));
                }
            }
            for to in squares(PAWN_ATTACKS[usize::from(us)][from] & enemy) {
                push(out, from, to, Special::None);
            }
            if let Some(target) = self.en_passant
                && PAWN_ATTACKS[usize::from(us)][from] & (1 << target) != 0
            {
                out.push(Move::new(from, usize::from(target), Special::EnPassant));
            }
        }
    }

    fn castling_moves(&self, out: &mut Vec<Move>) {
        let us = self.side;
        let (king_side, queen_side, base) = if us == WHITE {
            (WHITE_KING_SIDE, WHITE_QUEEN_SIDE, 0)
        } else {
            (BLACK_KING_SIDE, BLACK_QUEEN_SIDE, 56)
        };
        if self.castling & (king_side | queen_side) == 0 || self.in_check() {
            return;
        }
        let occupied = self.occupied();
        let them = 1 - us;
        let king = base + 4;
        let free = |offsets: &[usize]| offsets.iter().all(|&o| occupied & (1 << (base + o)) == 0);
        let safe = |offsets: &[usize]| offsets.iter().all(|&o| !self.attacked(base + o, them));
        if self.castling & king_side != 0 && free(&[5, 6]) && safe(&[5, 6]) {
            out.push(Move::new(king, base + 6, Special::Castle));
        }
        if self.castling & queen_side != 0 && free(&[1, 2, 3]) && safe(&[2, 3]) {
            out.push(Move::new(king, base + 2, Special::Castle));
        }
    }

    /// The position after `mv`, which must be at least pseudo-legal.
    #[must_use]
    pub fn make(&self, mv: Move) -> Self {
        let mut next = *self;
        let us = self.side;
        let them = 1 - us;
        let (from, to) = (usize::from(mv.from), usize::from(mv.to));
        let Some(piece) = next.remove(from) else {
            return next;
        };
        let mut captured = next.remove(to);
        if mv.special == Special::EnPassant {
            let victim = if us == WHITE { to - 8 } else { to + 8 };
            captured = next.remove(victim);
        }
        next.put(us, mv.promotion.unwrap_or(piece.kind), to);
        if mv.special == Special::Castle {
            let (rook_from, rook_to) = if to > from {
                (from + 3, from + 1)
            } else {
                (from - 4, from - 1)
            };
            if let Some(rook) = next.remove(rook_from) {
                next.put(us, rook.kind, rook_to);
            }
        }
        next.hash ^= ZOBRIST.castling[usize::from(next.castling)];
        next.castling &= CASTLE_MASK[from] & CASTLE_MASK[to];
        next.hash ^= ZOBRIST.castling[usize::from(next.castling)];
        if let Some(square) = next.en_passant.take() {
            next.hash ^= ZOBRIST.en_passant[usize::from(square % 8)];
        }
        if mv.special == Special::DoublePush {
            let passed = usize::midpoint(from, to);
            // Only record it when an enemy pawn could actually capture, so positions
            // repeat exactly as the rules count them.
            if PAWN_ATTACKS[usize::from(us)][passed] & next.pieces[usize::from(them)][0] != 0 {
                let square = u8::try_from(passed).unwrap_or(0);
                next.en_passant = Some(square);
                next.hash ^= ZOBRIST.en_passant[passed % 8];
            }
        }
        next.halfmove = if piece.kind == Kind::Pawn || captured.is_some() {
            0
        } else {
            self.halfmove.saturating_add(1)
        };
        if us == BLACK {
            next.fullmove = next.fullmove.saturating_add(1);
        }
        next.side = them;
        next.hash ^= ZOBRIST.side;
        next
    }

    /// Whether the side that just moved left its own king safe.
    fn mover_king_safe(&self) -> bool {
        let mover = 1 - self.side;
        !self.attacked(self.king_square(mover), self.side)
    }

    /// Every legal move for the side to move.
    #[must_use]
    pub fn legal_moves(&self) -> Vec<Move> {
        self.legal(false)
    }

    /// Legal captures and promotions only.
    fn legal_captures(&self) -> Vec<Move> {
        self.legal(true)
    }

    fn legal(&self, captures_only: bool) -> Vec<Move> {
        let mut moves = Vec::with_capacity(48);
        self.pseudo_moves(captures_only, &mut moves);
        moves.retain(|&mv| self.make(mv).mover_king_safe());
        moves
    }

    /// Whether neither side has enough material to checkmate: kings alone, or a king and
    /// one bishop or knight against a lone king.
    #[must_use]
    pub fn insufficient_material(&self) -> bool {
        let heavy_or_pawns = [Kind::Pawn, Kind::Rook, Kind::Queen]
            .iter()
            .any(|kind| self.pieces[0][kind.index()] | self.pieces[1][kind.index()] != 0);
        let minors: u32 = (0..2)
            .map(|color| {
                (self.pieces[color][Kind::Knight.index()]
                    | self.pieces[color][Kind::Bishop.index()])
                .count_ones()
            })
            .sum();
        !heavy_or_pawns && minors <= 1
    }

    /// Count the leaf positions `depth` moves deep: the standard check of a move
    /// generator against published numbers.
    #[must_use]
    pub fn perft(&self, depth: u32) -> u64 {
        if depth == 0 {
            return 1;
        }
        let moves = self.legal_moves();
        if depth == 1 {
            return moves.len() as u64;
        }
        moves.iter().map(|&mv| self.make(mv).perft(depth - 1)).sum()
    }
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// The side to move is checkmated; `winner` is the other side.
    Checkmate {
        /// The player who delivered mate.
        winner: u8,
    },
    /// The side to move has no legal move and is not in check: a draw.
    Stalemate,
    /// The same position has occurred three times: a draw.
    Repetition,
    /// Fifty moves each without a capture or pawn move: a draw.
    FiftyMoves,
    /// Neither side can possibly checkmate: a draw.
    InsufficientMaterial,
}

impl Outcome {
    /// The PGN result: "1-0", "0-1" or "1/2-1/2".
    #[must_use]
    pub const fn result(self) -> &'static str {
        match self {
            Self::Checkmate { winner: WHITE } => "1-0",
            Self::Checkmate { .. } => "0-1",
            _ => "1/2-1/2",
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Checkmate { winner: WHITE } => "Checkmate: White wins",
            Self::Checkmate { .. } => "Checkmate: Black wins",
            Self::Stalemate => "Draw by stalemate",
            Self::Repetition => "Draw by threefold repetition",
            Self::FiftyMoves => "Draw by the 50-move rule",
            Self::InsufficientMaterial => "Draw: not enough material to mate",
        };
        f.write_str(text)
    }
}

/// Why a move was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The move is not legal in this position.
    #[error("that move is not legal")]
    Illegal,
    /// The game has ended.
    #[error("the game is over")]
    GameOver,
}

/// A game of chess: the current position, every earlier position (for repetition) and
/// the moves played in standard notation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Chess {
    position: Position,
    /// Hashes of every position so far, the current one last.
    history: Vec<u64>,
    moves: Vec<Move>,
    san: Vec<String>,
}

impl Chess {
    /// A game from the starting position.
    #[must_use]
    pub fn new() -> Self {
        Self::from_position(Position::default())
    }

    /// A game starting from `position`.
    #[must_use]
    pub fn from_position(position: Position) -> Self {
        Self {
            history: vec![position.hash()],
            position,
            moves: Vec::new(),
            san: Vec::new(),
        }
    }

    /// A game starting from a FEN string.
    ///
    /// # Errors
    ///
    /// [`FenError`] if the FEN is malformed.
    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        Position::from_fen(fen).map(Self::from_position)
    }

    /// The current position.
    #[must_use]
    pub const fn position(&self) -> &Position {
        &self.position
    }

    /// The moves played so far.
    #[must_use]
    pub fn moves(&self) -> &[Move] {
        &self.moves
    }

    /// The moves played so far in standard algebraic notation, such as "Nf3".
    #[must_use]
    pub fn san_moves(&self) -> &[String] {
        &self.san
    }

    /// How the game ended, or `None` while it goes on.
    #[must_use]
    pub fn outcome(&self) -> Option<Outcome> {
        let position = &self.position;
        if position.legal_moves().is_empty() {
            return Some(if position.in_check() {
                Outcome::Checkmate {
                    winner: 1 - position.side_to_move(),
                }
            } else {
                Outcome::Stalemate
            });
        }
        if position.insufficient_material() {
            return Some(Outcome::InsufficientMaterial);
        }
        if position.halfmove_clock() >= 100 {
            return Some(Outcome::FiftyMoves);
        }
        let repeats = self
            .history
            .iter()
            .filter(|&&hash| hash == position.hash())
            .count();
        (repeats >= 3).then_some(Outcome::Repetition)
    }

    /// Play `mv` for the side to move.
    ///
    /// # Errors
    ///
    /// [`MoveError::GameOver`] once the game has ended, [`MoveError::Illegal`] if the move
    /// is not legal.
    pub fn play_move(&mut self, mv: Move) -> Result<(), MoveError> {
        if self.outcome().is_some() {
            return Err(MoveError::GameOver);
        }
        if !self.position.legal_moves().contains(&mv) {
            return Err(MoveError::Illegal);
        }
        self.san.push(self.position.san(mv));
        self.position = self.position.make(mv);
        self.history.push(self.position.hash());
        self.moves.push(mv);
        Ok(())
    }

    /// The game in PGN, the standard text format chess programs exchange.
    ///
    /// # Arguments
    ///
    /// * `white` - Name for the White player.
    /// * `black` - Name for the Black player.
    #[must_use]
    pub fn pgn(&self, white: &str, black: &str) -> String {
        notation::pgn(self, white, black)
    }
}

impl SearchGame for Chess {
    type Move = Move;

    /// Search depth and random-move chance for a computer at `difficulty`. Hard deepens
    /// until its time runs out.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (1, 0.2),
            Difficulty::Medium => (3, 0.0),
            Difficulty::Hard => (search::MAX_DEPTH, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<Move> {
        if self.outcome().is_some() {
            return Vec::new();
        }
        self.position.legal_moves()
    }

    fn play(&self, mv: Move) -> Self {
        let mut next = self.clone();
        // Only legal moves are played.
        let _ = next.play_move(mv);
        next
    }

    fn side_to_move(&self) -> u8 {
        self.position.side_to_move()
    }

    fn terminal_score(&self) -> Option<i32> {
        self.outcome().map(|outcome| match outcome {
            Outcome::Checkmate { .. } => -WIN_SCORE,
            _ => 0,
        })
    }

    fn evaluate(&self) -> i32 {
        search::evaluate(&self.position)
    }

    /// Iterative deepening alpha-beta with quiescence search; see the `search` module.
    fn choose_move<R: Rng + ?Sized>(
        &self,
        depth: u32,
        random_chance: f64,
        rng: &mut R,
    ) -> Option<Move> {
        if self.outcome().is_some() {
            return None;
        }
        search::best_move(&self.position, &self.history, depth, random_chance, rng)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn position(fen: &str) -> Position {
        Position::from_fen(fen).expect("valid FEN")
    }

    /// Published perft counts; see the Chess Programming Wiki's "Perft Results" page.
    #[test]
    fn perft_start_position() {
        let start = Position::default();
        assert_eq!(
            (1..=4).map(|depth| start.perft(depth)).collect::<Vec<_>>(),
            [20, 400, 8_902, 197_281]
        );
    }

    #[test]
    fn perft_kiwipete() {
        let kiwipete =
            position("r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1");
        assert_eq!(
            (1..=3)
                .map(|depth| kiwipete.perft(depth))
                .collect::<Vec<_>>(),
            [48, 2_039, 97_862]
        );
    }

    #[test]
    fn perft_endgame_and_promotions() {
        let third = position("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1");
        assert_eq!(third.perft(4), 43_238);
        let fourth = position("r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1");
        assert_eq!(fourth.perft(3), 9_467);
        let fifth = position("rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8");
        assert_eq!(fifth.perft(3), 62_379);
    }

    #[test]
    fn hashes_follow_the_position_not_the_path() {
        let start = Chess::new();
        let knights_out_and_back = ["g1f3", "g8f6", "f3g1", "f6g8"];
        let mut game = start.clone();
        for text in knights_out_and_back {
            let mv = game.parse_uci(text);
            game.play_move(mv).expect("legal");
        }
        assert_eq!(game.position().hash(), start.position().hash());
        assert_eq!(game.outcome(), None, "twice is not yet a draw");
        for text in knights_out_and_back {
            let mv = game.parse_uci(text);
            game.play_move(mv).expect("legal");
        }
        assert_eq!(game.outcome(), Some(Outcome::Repetition));
    }

    #[test]
    fn checkmate_and_stalemate() {
        let mut fools_mate = Chess::new();
        for text in ["f2f3", "e7e5", "g2g4", "d8h4"] {
            let mv = fools_mate.parse_uci(text);
            fools_mate.play_move(mv).expect("legal");
        }
        assert_eq!(
            fools_mate.outcome(),
            Some(Outcome::Checkmate { winner: BLACK })
        );
        assert_eq!(fools_mate.san_moves(), ["f3", "e5", "g4", "Qh4#"]);

        let stalemate = Chess::from_fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1").expect("valid");
        assert_eq!(stalemate.outcome(), Some(Outcome::Stalemate));
        let bare = Chess::from_fen("8/8/4k3/8/8/3NK3/8/8 w - - 0 1").expect("valid");
        assert_eq!(bare.outcome(), Some(Outcome::InsufficientMaterial));
        let fifty = Chess::from_fen("8/8/4k3/8/8/3RK3/8/8 w - - 100 80").expect("valid");
        assert_eq!(fifty.outcome(), Some(Outcome::FiftyMoves));
    }

    #[test]
    fn castling_through_check_is_refused() {
        // The black rook on f8 covers f1, so White cannot castle king side.
        let game = position("5r1k/8/8/8/8/8/8/R3K2R w KQ - 0 1");
        let castles: Vec<u8> = game
            .legal_moves()
            .iter()
            .filter(|mv| mv.special == Special::Castle)
            .map(|mv| mv.to)
            .collect();
        assert_eq!(castles, [2]);
    }

    impl Chess {
        /// The legal move given in UCI form, such as "e2e4" or "e7e8q".
        fn parse_uci(&self, text: &str) -> Move {
            *self
                .position
                .legal_moves()
                .iter()
                .find(|mv| notation::uci(**mv) == text)
                .unwrap_or_else(|| panic!("{text} is not legal here"))
        }
    }
}
