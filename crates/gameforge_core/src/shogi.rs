//! Shogi (Japanese chess): the full rules, including drops, promotion, the pawn rules,
//! repetition and perpetual check, with a computer player.
//!
//! Squares are numbered row by row from the top left, 0 to 80. Sente (player 0, who moves
//! first) sits at the bottom and moves up; Gote (player 1) sits at the top. Moves are
//! defined from the mover's side, with "forward" one row up for Sente and one row down
//! for Gote. Positions are small `Copy` values, like chess positions.

use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;
use std::time::Duration;

use rand::Rng;
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};
use crate::deep_search::{self, DeepPosition, Limits};

/// Rows and columns on the board.
pub const SIZE: usize = 9;
const SQUARES: usize = SIZE * SIZE;
/// [`SIZE`] as a signed number, for (row, column) offset arithmetic.
const SIZE_I32: i32 = 9;
/// The player who moves first, at the bottom.
pub const SENTE: u8 = 0;
/// The second player, at the top.
pub const GOTE: u8 = 1;
/// Longest the computer thinks about one move.
const TIME_LIMIT: Duration = Duration::from_millis(1500);
/// Deepest search; Hard deepens toward it until time runs out.
const MAX_DEPTH: u32 = 32;

/// The kinds of piece, unpromoted then promoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// Steps one square forward.
    Pawn,
    /// Slides any distance forward.
    Lance,
    /// Jumps two forward and one sideways.
    Knight,
    /// Steps forward or diagonally.
    Silver,
    /// Steps in any direction except diagonally backward.
    Gold,
    /// Slides diagonally.
    Bishop,
    /// Slides along rows and columns.
    Rook,
    /// Steps one square in any direction.
    King,
    /// A promoted pawn; moves like a gold.
    Tokin,
    /// A promoted lance; moves like a gold.
    PromotedLance,
    /// A promoted knight; moves like a gold.
    PromotedKnight,
    /// A promoted silver; moves like a gold.
    PromotedSilver,
    /// A promoted bishop: a bishop that can also step one square sideways or straight.
    Horse,
    /// A promoted rook: a rook that can also step one square diagonally.
    Dragon,
}

/// Name of a square in notation, such as "7f": the file counted from 9 at the left (as
/// Sente sees the board) to 1 at the right, then the rank as a letter from "a" at the top.
///
/// # Examples
///
/// ```
/// use gameforge_core::shogi::square_name;
/// assert_eq!(square_name(0), "9a");
/// assert_eq!(square_name(80), "1i");
/// ```
#[must_use]
pub fn square_name(square: u8) -> String {
    let file = SIZE - usize::from(square) % SIZE;
    let rank = char::from(b'a' + square / 9);
    format!("{file}{rank}")
}

/// The kinds a captured piece can be held as, in hand order.
pub const HAND_KINDS: [Kind; 7] = [
    Kind::Pawn,
    Kind::Lance,
    Kind::Knight,
    Kind::Silver,
    Kind::Gold,
    Kind::Bishop,
    Kind::Rook,
];

impl Kind {
    /// Index 0 to 13, for tables.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// What this kind becomes when it promotes, if it can.
    #[must_use]
    pub const fn promoted(self) -> Option<Self> {
        match self {
            Self::Pawn => Some(Self::Tokin),
            Self::Lance => Some(Self::PromotedLance),
            Self::Knight => Some(Self::PromotedKnight),
            Self::Silver => Some(Self::PromotedSilver),
            Self::Bishop => Some(Self::Horse),
            Self::Rook => Some(Self::Dragon),
            _ => None,
        }
    }

    /// The unpromoted kind: what a captured piece becomes in hand.
    #[must_use]
    pub const fn unpromoted(self) -> Self {
        match self {
            Self::Tokin => Self::Pawn,
            Self::PromotedLance => Self::Lance,
            Self::PromotedKnight => Self::Knight,
            Self::PromotedSilver => Self::Silver,
            Self::Horse => Self::Bishop,
            Self::Dragon => Self::Rook,
            other => other,
        }
    }

    /// Whether this is a promoted piece.
    #[must_use]
    pub const fn is_promoted(self) -> bool {
        self.index() >= Self::Tokin.index()
    }

    /// The kind's name in lower case, such as "silver general" or "dragon".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pawn => "pawn",
            Self::Lance => "lance",
            Self::Knight => "knight",
            Self::Silver => "silver general",
            Self::Gold => "gold general",
            Self::Bishop => "bishop",
            Self::Rook => "rook",
            Self::King => "king",
            Self::Tokin => "tokin",
            Self::PromotedLance => "promoted lance",
            Self::PromotedKnight => "promoted knight",
            Self::PromotedSilver => "promoted silver",
            Self::Horse => "horse",
            Self::Dragon => "dragon",
        }
    }

    /// The kanji written on the piece, as on a traditional set. The two kings differ:
    /// Sente's is the jewel general (玉) and Gote's the king general (王).
    ///
    /// # Arguments
    ///
    /// * `owner` - [`SENTE`] or [`GOTE`], which tells the kings apart.
    #[must_use]
    pub const fn kanji(self, owner: u8) -> &'static str {
        match self {
            Self::Pawn => "歩",
            Self::Lance => "香",
            Self::Knight => "桂",
            Self::Silver => "銀",
            Self::Gold => "金",
            Self::Bishop => "角",
            Self::Rook => "飛",
            Self::King if owner == SENTE => "玉",
            Self::King => "王",
            Self::Tokin => "と",
            Self::PromotedLance => "杏",
            Self::PromotedKnight => "圭",
            Self::PromotedSilver => "全",
            Self::Horse => "馬",
            Self::Dragon => "龍",
        }
    }

    /// A short English label that fits under the kanji on a piece, such as "Silver" or
    /// "+Lance".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pawn => "Pawn",
            Self::Lance => "Lance",
            Self::Knight => "Knight",
            Self::Silver => "Silver",
            Self::Gold => "Gold",
            Self::Bishop => "Bishop",
            Self::Rook => "Rook",
            Self::King => "King",
            Self::Tokin => "Tokin",
            Self::PromotedLance => "+Lance",
            Self::PromotedKnight => "+Knight",
            Self::PromotedSilver => "+Silver",
            Self::Horse => "Horse",
            Self::Dragon => "Dragon",
        }
    }

    /// Notation letters: "P", "L", "N", "S", "G", "B", "R", "K", or "+" and the original
    /// letter for promoted pieces.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Pawn => "P",
            Self::Lance => "L",
            Self::Knight => "N",
            Self::Silver => "S",
            Self::Gold => "G",
            Self::Bishop => "B",
            Self::Rook => "R",
            Self::King => "K",
            Self::Tokin => "+P",
            Self::PromotedLance => "+L",
            Self::PromotedKnight => "+N",
            Self::PromotedSilver => "+S",
            Self::Horse => "+B",
            Self::Dragon => "+R",
        }
    }

    /// Position in [`HAND_KINDS`], for the unpromoted kinds that can be held.
    const fn hand_index(self) -> Option<usize> {
        match self {
            Self::Pawn => Some(0),
            Self::Lance => Some(1),
            Self::Knight => Some(2),
            Self::Silver => Some(3),
            Self::Gold => Some(4),
            Self::Bishop => Some(5),
            Self::Rook => Some(6),
            _ => None,
        }
    }

    /// Single steps, as (row, column) offsets from the owner's side (row -1 is forward).
    const fn steps(self) -> &'static [(i8, i8)] {
        match self {
            Self::Pawn => &[(-1, 0)],
            Self::Knight => &[(-2, -1), (-2, 1)],
            Self::Silver => &[(-1, -1), (-1, 0), (-1, 1), (1, -1), (1, 1)],
            Self::Gold
            | Self::Tokin
            | Self::PromotedLance
            | Self::PromotedKnight
            | Self::PromotedSilver => &[(-1, -1), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, 0)],
            Self::King => &[
                (-1, -1),
                (-1, 0),
                (-1, 1),
                (0, -1),
                (0, 1),
                (1, -1),
                (1, 0),
                (1, 1),
            ],
            Self::Horse => &ORTHOGONAL,
            Self::Dragon => &DIAGONAL,
            Self::Lance | Self::Bishop | Self::Rook => &[],
        }
    }

    /// Sliding directions, as (row, column) steps from the owner's side.
    const fn slides(self) -> &'static [(i8, i8)] {
        match self {
            Self::Lance => &[(-1, 0)],
            Self::Bishop | Self::Horse => &DIAGONAL,
            Self::Rook | Self::Dragon => &ORTHOGONAL,
            _ => &[],
        }
    }
}

const ORTHOGONAL: [(i8, i8); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
const DIAGONAL: [(i8, i8); 4] = [(-1, -1), (-1, 1), (1, -1), (1, 1)];
const DIRECTIONS: [(i8, i8); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

/// A piece: its owner (0 Sente, 1 Gote) and kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Piece {
    /// 0 for Sente, 1 for Gote.
    pub owner: u8,
    /// What kind of piece it is.
    pub kind: Kind,
}

/// A move: a piece moving on the board, or a piece from hand dropped onto an empty square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Move {
    /// A piece moves from one square to another, promoting if `promote` is set.
    Step {
        /// Square it leaves.
        from: u8,
        /// Square it lands on.
        to: u8,
        /// Whether it promotes on arrival.
        promote: bool,
    },
    /// A captured piece of `kind` is put back on the board on the mover's side.
    Drop {
        /// The kind dropped.
        kind: Kind,
        /// The empty square it goes on.
        to: u8,
    },
}

impl Move {
    /// The square the move lands on.
    #[must_use]
    pub const fn to(self) -> u8 {
        match self {
            Self::Step { to, .. } | Self::Drop { to, .. } => to,
        }
    }
}

/// The square at `row`, `column` if that is on the board.
fn square_at(row: i32, column: i32) -> Option<usize> {
    let size = SIZE_I32;
    ((0..size).contains(&row) && (0..size).contains(&column))
        .then(|| usize::try_from(row * size + column).unwrap_or(0))
}

/// (row, column) of `square`, signed for offset arithmetic.
fn coordinates(square: usize) -> (i32, i32) {
    let size = SIZE_I32;
    let square = i32::try_from(square).unwrap_or(0);
    (square / size, square % size)
}

/// Rows from `square` to the far edge as `owner` sees it: 0 on the last row.
fn rows_to_go(owner: u8, square: usize) -> usize {
    let row = square / SIZE;
    if owner == SENTE { row } else { SIZE - 1 - row }
}

/// A (row, column) step from `owner`'s side turned into board directions.
const fn oriented(owner: u8, (row, column): (i8, i8)) -> (i8, i8) {
    if owner == SENTE {
        (row, column)
    } else {
        (-row, column)
    }
}

/// Random keys for hashing positions, made at compile time with splitmix64.
struct Keys {
    pieces: [[[u64; SQUARES]; 14]; 2],
    /// Keys per count in hand; the key for a count of zero is zero.
    hands: [[[u64; 19]; 7]; 2],
    side: u64,
}

const fn splitmix(state: u64) -> (u64, u64) {
    let next = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = next;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (next, z ^ (z >> 31))
}

static KEYS: Keys = {
    let mut state = 0x5_0471_5EED;
    let mut keys = Keys {
        pieces: [[[0; SQUARES]; 14]; 2],
        hands: [[[0; 19]; 7]; 2],
        side: 0,
    };
    let mut owner = 0;
    while owner < 2 {
        let mut kind = 0;
        while kind < 14 {
            let mut square = 0;
            while square < SQUARES {
                let (next, key) = splitmix(state);
                state = next;
                keys.pieces[owner][kind][square] = key;
                square += 1;
            }
            kind += 1;
        }
        let mut kind = 0;
        while kind < 7 {
            let mut count = 1;
            while count < 19 {
                let (next, key) = splitmix(state);
                state = next;
                keys.hands[owner][kind][count] = key;
                count += 1;
            }
            kind += 1;
        }
        owner += 1;
    }
    keys.side = splitmix(state).1;
    keys
};

/// A shogi position: the board, both hands and the side to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    #[serde(with = "BigArray")]
    board: [Option<Piece>; SQUARES],
    hands: [[u8; 7]; 2],
    kings: [u8; 2],
    side: u8,
    hash: u64,
}

impl Default for Position {
    /// The standard starting position.
    fn default() -> Self {
        let mut position = Self::empty();
        let back = [
            Kind::Lance,
            Kind::Knight,
            Kind::Silver,
            Kind::Gold,
            Kind::King,
            Kind::Gold,
            Kind::Silver,
            Kind::Knight,
            Kind::Lance,
        ];
        for (column, kind) in back.into_iter().enumerate() {
            position.put(SENTE, kind, 8 * SIZE + column);
            position.put(GOTE, kind, column);
            position.put(SENTE, Kind::Pawn, 6 * SIZE + column);
            position.put(GOTE, Kind::Pawn, 2 * SIZE + column);
        }
        // From each player's side the bishop is on the left and the rook on the right.
        position.put(SENTE, Kind::Bishop, 7 * SIZE + 1);
        position.put(SENTE, Kind::Rook, 7 * SIZE + 7);
        position.put(GOTE, Kind::Bishop, SIZE + 7);
        position.put(GOTE, Kind::Rook, SIZE + 1);
        position
    }
}

/// Most of one kind a hand can hold: all 18 pawns. The hash keys cover counts up to this.
const MOST_IN_HAND: u8 = 18;

/// Why an SFEN string could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SfenError {
    /// The board, the side to move or the hands is missing.
    #[error("an SFEN needs a board, a side to move and the hands")]
    MissingField,
    /// The board is not 9 rows of 9 squares.
    #[error("the board must be 9 rows of 9 squares")]
    BadBoard,
    /// A letter that names no piece, or a piece that cannot promote marked "+".
    #[error("'{0}' is not a piece")]
    BadPiece(char),
    /// Each player needs exactly one king.
    #[error("each player needs exactly one king")]
    Kings,
    /// The side to move is not "b" (Sente) or "w" (Gote).
    #[error("the side to move must be b or w")]
    BadSide,
    /// The hands are not "-" or counts and letters such as "2Pb", or hold too many.
    #[error("the pieces in hand cannot be read")]
    BadHand,
}

/// The owner and kind an SFEN letter names: capitals are Sente's, small letters Gote's.
fn sfen_piece(letter: char) -> Result<(u8, Kind), SfenError> {
    let owner = if letter.is_ascii_uppercase() {
        SENTE
    } else {
        GOTE
    };
    let kind = match letter.to_ascii_uppercase() {
        'P' => Kind::Pawn,
        'L' => Kind::Lance,
        'N' => Kind::Knight,
        'S' => Kind::Silver,
        'G' => Kind::Gold,
        'B' => Kind::Bishop,
        'R' => Kind::Rook,
        'K' => Kind::King,
        _ => return Err(SfenError::BadPiece(letter)),
    };
    Ok((owner, kind))
}

impl Position {
    /// A board with no pieces, Sente to move.
    const fn empty() -> Self {
        Self {
            board: [None; SQUARES],
            hands: [[0; 7]; 2],
            kings: [0; 2],
            side: SENTE,
            hash: 0,
        }
    }

    /// Read a position written in SFEN, the usual notation for shogi positions: the rows
    /// from the top, each from file 9 to file 1 (capitals for Sente, small letters for
    /// Gote, "+" before a promoted piece, a digit for that many empty squares), then "b"
    /// or "w" for Sente or Gote to move, then the pieces in hand ("-" for none, or counts
    /// and letters such as "2Pb"). A move number may follow and is ignored.
    ///
    /// # Errors
    ///
    /// Returns an [`SfenError`] saying which part could not be read.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::shogi::{Kind, Position, SENTE};
    ///
    /// let position = Position::from_sfen("4k4/9/9/9/9/9/9/9/4K4 b G 1")?;
    /// assert_eq!(position.in_hand(SENTE, Kind::Gold), 1);
    /// # Ok::<(), gameforge_core::shogi::SfenError>(())
    /// ```
    pub fn from_sfen(sfen: &str) -> Result<Self, SfenError> {
        let mut fields = sfen.split_whitespace();
        let (Some(board), Some(side), Some(hands)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(SfenError::MissingField);
        };
        let mut position = Self::empty();
        position.read_board(board)?;
        match side {
            "b" => {}
            "w" => {
                position.side = GOTE;
                position.hash ^= KEYS.side;
            }
            _ => return Err(SfenError::BadSide),
        }
        position.read_hands(hands)?;
        Ok(position)
    }

    /// Place the pieces of an SFEN board on this empty board.
    fn read_board(&mut self, board: &str) -> Result<(), SfenError> {
        let rows: Vec<&str> = board.split('/').collect();
        if rows.len() != SIZE {
            return Err(SfenError::BadBoard);
        }
        let mut kings = [0; 2];
        for (row, text) in rows.into_iter().enumerate() {
            let mut column = 0;
            let mut promoted = false;
            for symbol in text.chars() {
                match (symbol, symbol.to_digit(10)) {
                    (_, Some(empty @ 1..=9)) if !promoted => {
                        // `as usize` is safe: the digit is at most 9.
                        column += empty as usize;
                    }
                    ('+', None) if !promoted => promoted = true,
                    (letter, None) if column < SIZE => {
                        let (owner, kind) = sfen_piece(letter)?;
                        let kind = if promoted {
                            kind.promoted().ok_or(SfenError::BadPiece(letter))?
                        } else {
                            kind
                        };
                        if kind == Kind::King {
                            kings[usize::from(owner)] += 1;
                        }
                        self.put(owner, kind, row * SIZE + column);
                        column += 1;
                        promoted = false;
                    }
                    _ => return Err(SfenError::BadBoard),
                }
            }
            if column != SIZE || promoted {
                return Err(SfenError::BadBoard);
            }
        }
        if kings == [1, 1] {
            Ok(())
        } else {
            Err(SfenError::Kings)
        }
    }

    /// Add the pieces of an SFEN hand field, such as "-" or "2Pb", to the hands.
    fn read_hands(&mut self, hands: &str) -> Result<(), SfenError> {
        if hands == "-" {
            return Ok(());
        }
        // The count read so far before a letter; `None` means a single piece.
        let mut count: Option<u8> = None;
        for symbol in hands.chars() {
            if let Some(digit) = symbol.to_digit(10) {
                let digit = u8::try_from(digit).map_err(|_| SfenError::BadHand)?;
                let tens = count
                    .unwrap_or(0)
                    .checked_mul(10)
                    .ok_or(SfenError::BadHand)?;
                count = Some(tens.saturating_add(digit));
                continue;
            }
            let (owner, kind) = sfen_piece(symbol).map_err(|_| SfenError::BadHand)?;
            let index = kind.hand_index().ok_or(SfenError::BadHand)?;
            let wanted = count.take().unwrap_or(1);
            let held = self.hands[usize::from(owner)][index];
            if wanted == 0 || held.saturating_add(wanted) > MOST_IN_HAND {
                return Err(SfenError::BadHand);
            }
            for _ in 0..wanted {
                self.change_hand(owner, index, true);
            }
        }
        if count.is_some() {
            return Err(SfenError::BadHand);
        }
        Ok(())
    }

    /// The piece on `square`, if any.
    #[must_use]
    pub fn piece(&self, square: u8) -> Option<Piece> {
        self.board[usize::from(square)]
    }

    /// How many pieces of `kind` `owner` holds in hand.
    #[must_use]
    pub fn in_hand(&self, owner: u8, kind: Kind) -> u8 {
        kind.hand_index()
            .map_or(0, |index| self.hands[usize::from(owner)][index])
    }

    /// The side to move: 0 Sente, 1 Gote.
    #[must_use]
    pub const fn side_to_move(&self) -> u8 {
        self.side
    }

    /// Hash identifying the position, for repetition.
    #[must_use]
    pub const fn hash(&self) -> u64 {
        self.hash
    }

    fn put(&mut self, owner: u8, kind: Kind, square: usize) {
        self.board[square] = Some(Piece { owner, kind });
        self.hash ^= KEYS.pieces[usize::from(owner)][kind.index()][square];
        if kind == Kind::King {
            self.kings[usize::from(owner)] = u8::try_from(square).unwrap_or(0);
        }
    }

    fn remove(&mut self, square: usize) -> Option<Piece> {
        let piece = self.board[square].take()?;
        self.hash ^= KEYS.pieces[usize::from(piece.owner)][piece.kind.index()][square];
        Some(piece)
    }

    /// Change `owner`'s count of the hand kind at `index` by one.
    fn change_hand(&mut self, owner: u8, index: usize, add: bool) {
        let counts = &mut self.hands[usize::from(owner)];
        let keys = &KEYS.hands[usize::from(owner)][index];
        self.hash ^= keys[usize::from(counts[index])];
        counts[index] = if add {
            counts[index] + 1
        } else {
            counts[index].saturating_sub(1)
        };
        self.hash ^= keys[usize::from(counts[index])];
    }

    /// Whether a piece of `piece`'s kind, `distance` squares away along board direction
    /// `direction` from `square`, attacks it.
    fn attacks_along(piece: Piece, direction: (i8, i8), distance: i32) -> bool {
        // From the piece's own side, the step it takes toward the target square.
        let toward = oriented(piece.owner, (-direction.0, -direction.1));
        (distance == 1 && piece.kind.steps().contains(&toward))
            || piece.kind.slides().contains(&toward)
    }

    /// Whether `square` is attacked by any piece of `by`.
    fn attacked(&self, square: usize, by: u8) -> bool {
        let (row, column) = coordinates(square);
        for direction in DIRECTIONS {
            let (row_step, column_step) = (i32::from(direction.0), i32::from(direction.1));
            let mut distance = 1;
            while let Some(other) =
                square_at(row + row_step * distance, column + column_step * distance)
            {
                if let Some(piece) = self.board[other] {
                    if piece.owner == by && Self::attacks_along(piece, direction, distance) {
                        return true;
                    }
                    break;
                }
                distance += 1;
            }
        }
        // A knight two rows behind the square (from its owner's side) and one column off.
        let behind = if by == SENTE { 2 } else { -2 };
        [-1, 1].into_iter().any(|offset| {
            square_at(row + behind, column + offset).is_some_and(|other| {
                self.board[other]
                    == Some(Piece {
                        owner: by,
                        kind: Kind::Knight,
                    })
            })
        })
    }

    /// Whether the side to move is in check.
    #[must_use]
    pub fn in_check(&self) -> bool {
        self.attacked(
            usize::from(self.kings[usize::from(self.side)]),
            1 - self.side,
        )
    }

    /// Add the move of `kind` from `from` to `to`, with the promotion choices the rules
    /// allow.
    fn push_step(&self, kind: Kind, from: usize, to: usize, out: &mut Vec<Move>) {
        let owner = self.side;
        let to_go = rows_to_go(owner, to);
        let can_promote = kind.promoted().is_some() && (rows_to_go(owner, from) <= 2 || to_go <= 2);
        // A piece that could never move again must promote.
        let must_promote = match kind {
            Kind::Pawn | Kind::Lance => to_go == 0,
            Kind::Knight => to_go <= 1,
            _ => false,
        };
        let (from, to) = (
            u8::try_from(from).unwrap_or(0),
            u8::try_from(to).unwrap_or(0),
        );
        if can_promote {
            out.push(Move::Step {
                from,
                to,
                promote: true,
            });
        }
        if !must_promote {
            out.push(Move::Step {
                from,
                to,
                promote: false,
            });
        }
    }

    /// Moves that obey how pieces move and drop, before checking the king is left safe.
    fn pseudo_moves(&self, captures_only: bool, out: &mut Vec<Move>) {
        let us = self.side;
        for from in 0..SQUARES {
            let Some(piece) = self.board[from].filter(|piece| piece.owner == us) else {
                continue;
            };
            let (row, column) = coordinates(from);
            let target = |to: usize, out: &mut Vec<Move>| -> bool {
                match self.board[to] {
                    Some(other) if other.owner == us => false,
                    Some(_) => {
                        self.push_step(piece.kind, from, to, out);
                        false
                    }
                    None => {
                        if !captures_only {
                            self.push_step(piece.kind, from, to, out);
                        }
                        true
                    }
                }
            };
            for &step in piece.kind.steps() {
                let (row_step, column_step) = oriented(us, step);
                if let Some(to) =
                    square_at(row + i32::from(row_step), column + i32::from(column_step))
                {
                    target(to, out);
                }
            }
            for &slide in piece.kind.slides() {
                let (row_step, column_step) = oriented(us, slide);
                let mut distance = 1;
                while let Some(to) = square_at(
                    row + i32::from(row_step) * distance,
                    column + i32::from(column_step) * distance,
                ) {
                    if !target(to, out) {
                        break;
                    }
                    distance += 1;
                }
            }
        }
        if !captures_only {
            self.drops(out);
        }
    }

    /// Drops: a held piece onto any empty square where it could still move, and a pawn
    /// only on a column without another of the player's unpromoted pawns.
    fn drops(&self, out: &mut Vec<Move>) {
        let us = self.side;
        let pawn_columns: [bool; SIZE] = std::array::from_fn(|column| {
            (0..SIZE).any(|row| {
                self.board[row * SIZE + column]
                    == Some(Piece {
                        owner: us,
                        kind: Kind::Pawn,
                    })
            })
        });
        for (index, &count) in self.hands[usize::from(us)].iter().enumerate() {
            if count == 0 {
                continue;
            }
            let kind = HAND_KINDS[index];
            for to in (0..SQUARES).filter(|&to| self.board[to].is_none()) {
                let to_go = rows_to_go(us, to);
                let allowed = match kind {
                    Kind::Pawn => to_go >= 1 && !pawn_columns[to % SIZE],
                    Kind::Lance => to_go >= 1,
                    Kind::Knight => to_go >= 2,
                    _ => true,
                };
                if allowed {
                    out.push(Move::Drop {
                        kind,
                        to: u8::try_from(to).unwrap_or(0),
                    });
                }
            }
        }
    }

    /// The position after `mv`, which must be at least pseudo-legal.
    #[must_use]
    pub fn make(&self, mv: Move) -> Self {
        let mut next = *self;
        let us = self.side;
        match mv {
            Move::Step { from, to, promote } => {
                let (from, to) = (usize::from(from), usize::from(to));
                if let Some(piece) = next.remove(from) {
                    if let Some(captured) = next.remove(to)
                        && let Some(index) = captured.kind.unpromoted().hand_index()
                    {
                        next.change_hand(us, index, true);
                    }
                    let kind = if promote {
                        piece.kind.promoted().unwrap_or(piece.kind)
                    } else {
                        piece.kind
                    };
                    next.put(us, kind, to);
                }
            }
            Move::Drop { kind, to } => {
                if let Some(index) = kind.hand_index() {
                    next.change_hand(us, index, false);
                }
                next.put(us, kind, usize::from(to));
            }
        }
        next.side = 1 - us;
        next.hash ^= KEYS.side;
        next
    }

    /// Whether the player who just moved left its own king safe.
    fn mover_king_safe(&self) -> bool {
        let mover = 1 - self.side;
        !self.attacked(usize::from(self.kings[usize::from(mover)]), self.side)
    }

    /// Every legal move for the side to move.
    #[must_use]
    pub fn legal_moves(&self) -> Vec<Move> {
        self.legal(false)
    }

    fn legal(&self, captures_only: bool) -> Vec<Move> {
        let mut moves = Vec::with_capacity(if captures_only { 16 } else { 128 });
        self.pseudo_moves(captures_only, &mut moves);
        moves.retain(|&mv| {
            let after = self.make(mv);
            after.mover_king_safe() && !Self::pawn_drop_mate(mv, &after)
        });
        moves
    }

    /// Whether `mv` is a pawn drop that checkmates, which the rules forbid.
    fn pawn_drop_mate(mv: Move, after: &Self) -> bool {
        matches!(
            mv,
            Move::Drop {
                kind: Kind::Pawn,
                ..
            }
        ) && after.in_check()
            && after.legal_moves().is_empty()
    }

    /// Count the leaf positions `depth` moves deep, to check move generation against
    /// published numbers.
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

    /// `mv` in Western shogi notation, such as "P-7f", "Bx3c+", "S*5e" or "N-2c=".
    /// Files count 9 to 1 from Sente's left; ranks a to i from the top.
    #[must_use]
    pub fn notation(&self, mv: Move) -> String {
        match mv {
            Move::Drop { kind, to } => format!("{}*{}", kind.symbol(), square_name(to)),
            Move::Step { from, to, promote } => {
                let Some(piece) = self.piece(from) else {
                    return String::new();
                };
                // Name the starting square when another piece of the kind could also go.
                let ambiguous = self.legal_moves().into_iter().any(|other| {
                    matches!(other, Move::Step { from: other_from, to: other_to, .. }
                        if other_to == to && other_from != from
                            && self.piece(other_from).is_some_and(|p| p.kind == piece.kind))
                });
                let origin = if ambiguous {
                    square_name(from)
                } else {
                    String::new()
                };
                let action = if self.piece(to).is_some() { "x" } else { "-" };
                let could_promote = self.legal_moves().contains(&Move::Step {
                    from,
                    to,
                    promote: true,
                });
                let suffix = if promote {
                    "+"
                } else if could_promote {
                    "="
                } else {
                    ""
                };
                format!(
                    "{}{origin}{action}{}{suffix}",
                    piece.kind.symbol(),
                    square_name(to)
                )
            }
        }
    }
}

/// Piece values in hundredths of a pawn, by kind index.
const VALUES: [i32; 14] = [
    100, 260, 300, 420, 500, 650, 760, 0, 520, 500, 500, 500, 900, 1040,
];
/// Extra worth of a piece in hand, which can be dropped anywhere.
const HAND_BONUS_PERCENT: i32 = 10;

/// Evaluation for the side to move: material on the board and in hand, a bonus for
/// pieces advanced toward the enemy, and gold and silver generals guarding the king.
fn evaluate(position: &Position) -> i32 {
    let mut score = [0i32; 2];
    for (square, piece) in position.board.iter().enumerate() {
        let Some(piece) = piece else {
            continue;
        };
        let owner = usize::from(piece.owner);
        score[owner] += VALUES[piece.kind.index()];
        if matches!(piece.kind, Kind::Pawn | Kind::Silver | Kind::Tokin) {
            // Up to 16 for a piece deep in enemy territory.
            let advance = i32::try_from(SIZE - 1 - rows_to_go(piece.owner, square)).unwrap_or(0);
            score[owner] += 2 * advance;
        }
        if matches!(piece.kind, Kind::Gold | Kind::Silver) {
            let (row, column) = coordinates(square);
            let (king_row, king_column) = coordinates(usize::from(position.kings[owner]));
            if (row - king_row).abs() <= 1 && (column - king_column).abs() <= 1 {
                score[owner] += 25;
            }
        }
    }
    for owner in 0..2 {
        for (index, &count) in position.hands[owner].iter().enumerate() {
            let value = VALUES[HAND_KINDS[index].index()];
            score[owner] += i32::from(count) * value * (100 + HAND_BONUS_PERCENT) / 100;
        }
    }
    let us = usize::from(position.side);
    score[us] - score[1 - us]
}

impl DeepPosition for Position {
    type Move = Move;

    fn legal_moves(&self) -> Vec<Move> {
        Position::legal_moves(self)
    }

    fn legal_captures(&self) -> Vec<Move> {
        self.legal(true)
    }

    fn make(&self, mv: Move) -> Self {
        Position::make(self, mv)
    }

    fn evaluate(&self) -> i32 {
        evaluate(self)
    }

    fn hash(&self) -> u64 {
        self.hash
    }

    /// In shogi, having no legal move always loses.
    fn stuck_loses(&self) -> bool {
        true
    }

    fn repetition_window(&self) -> usize {
        usize::MAX
    }

    fn rule_draw(&self) -> bool {
        false
    }

    /// Captures by most valuable victim and least valuable attacker, then promotions.
    fn order_score(&self, mv: Move) -> i32 {
        let Move::Step { from, to, promote } = mv else {
            return 0;
        };
        let attacker = self
            .piece(from)
            .map_or(0, |piece| VALUES[piece.kind.index()]);
        if let Some(victim) = self.piece(to) {
            return 10_000 + VALUES[victim.kind.index()] * 10 - attacker / 10;
        }
        if promote { 9_000 + attacker } else { 0 }
    }
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// The side to move has no legal move (in shogi that loses, in check or not).
    Checkmate {
        /// The player who delivered it.
        winner: u8,
    },
    /// The same position four times: a draw (sennichite).
    Repetition,
    /// The same position four times while one player checked on every move: that player
    /// loses.
    PerpetualCheck {
        /// The player who was being checked.
        winner: u8,
    },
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

/// One position of the game so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Visited {
    hash: u64,
    side: u8,
    in_check: bool,
}

/// A game of shogi: the position, the positions so far (for repetition) and the moves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shogi {
    position: Position,
    history: Vec<Visited>,
    moves: Vec<Move>,
    notation: Vec<String>,
}

impl Default for Shogi {
    fn default() -> Self {
        Self::new()
    }
}

impl Shogi {
    /// A game from the starting position.
    #[must_use]
    pub fn new() -> Self {
        Self::from_position(Position::default())
    }

    /// A game that starts from `position`, such as one read with [`Position::from_sfen`].
    #[must_use]
    pub fn from_position(position: Position) -> Self {
        Self {
            history: vec![Visited {
                hash: position.hash,
                side: position.side,
                in_check: position.in_check(),
            }],
            position,
            moves: Vec::new(),
            notation: Vec::new(),
        }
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

    /// The moves played so far in notation.
    #[must_use]
    pub fn notation(&self) -> &[String] {
        &self.notation
    }

    /// How the game ended, or `None` while it goes on.
    #[must_use]
    pub fn outcome(&self) -> Option<Outcome> {
        if self.position.legal_moves().is_empty() {
            return Some(Outcome::Checkmate {
                winner: 1 - self.position.side,
            });
        }
        let hash = self.position.hash;
        let first = self.history.iter().position(|visit| visit.hash == hash)?;
        let repeats = self.history[first..]
            .iter()
            .filter(|visit| visit.hash == hash)
            .count();
        if repeats < 4 {
            return None;
        }
        // A player checked on every move of the cycle: every position with the other
        // player to move was check.
        let cycle = &self.history[first..];
        let checked_throughout = |victim: u8| {
            cycle
                .iter()
                .filter(|visit| visit.side == victim)
                .all(|visit| visit.in_check)
        };
        Some(
            match (checked_throughout(SENTE), checked_throughout(GOTE)) {
                (true, false) => Outcome::PerpetualCheck { winner: SENTE },
                (false, true) => Outcome::PerpetualCheck { winner: GOTE },
                _ => Outcome::Repetition,
            },
        )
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
        self.notation.push(self.position.notation(mv));
        self.position = self.position.make(mv);
        self.history.push(Visited {
            hash: self.position.hash,
            side: self.position.side,
            in_check: self.position.in_check(),
        });
        self.moves.push(mv);
        Ok(())
    }
}

impl SearchGame for Shogi {
    type Move = Move;

    /// Search depth and random-move chance for a computer at `difficulty`. Hard deepens
    /// until its time runs out.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (1, 0.25),
            Difficulty::Medium => (2, 0.0),
            Difficulty::Hard => (MAX_DEPTH, 0.0),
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
        self.position.side
    }

    fn terminal_score(&self) -> Option<i32> {
        self.outcome().map(|outcome| match outcome {
            Outcome::PerpetualCheck { winner } if winner == self.position.side => WIN_SCORE,
            Outcome::Checkmate { .. } | Outcome::PerpetualCheck { .. } => -WIN_SCORE,
            Outcome::Repetition => 0,
        })
    }

    fn evaluate(&self) -> i32 {
        evaluate(&self.position)
    }

    /// Iterative deepening alpha-beta with quiescence, as in the shared deep search.
    fn choose_move<R: Rng + ?Sized>(
        &self,
        depth: u32,
        random_chance: f64,
        rng: &mut R,
    ) -> Option<Move> {
        if self.outcome().is_some() {
            return None;
        }
        let hashes: Vec<u64> = self.history.iter().map(|visit| visit.hash).collect();
        let limits = Limits {
            max_depth: depth,
            time: TIME_LIMIT,
            random_chance,
        };
        deep_search::best_move(&self.position, &hashes, limits, rng)
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    /// A position from (row, column, owner, kind) placements, with hands, `side` to move.
    fn setup(pieces: &[(usize, usize, u8, Kind)], hands: [[u8; 7]; 2], side: u8) -> Position {
        let mut position = Position::empty();
        for &(row, column, owner, kind) in pieces {
            position.put(owner, kind, row * SIZE + column);
        }
        for owner in 0..2u8 {
            for (index, &count) in hands[usize::from(owner)].iter().enumerate() {
                for _ in 0..count {
                    position.change_hand(owner, index, true);
                }
            }
        }
        if side == GOTE {
            position.side = GOTE;
            position.hash ^= KEYS.side;
        }
        position
    }

    fn drops_of(position: &Position, kind: Kind) -> Vec<u8> {
        position
            .legal_moves()
            .into_iter()
            .filter_map(|mv| match mv {
                Move::Drop { kind: dropped, to } if dropped == kind => Some(to),
                _ => None,
            })
            .collect()
    }

    /// Published perft counts for the starting position.
    #[test]
    fn perft_start_position() {
        let start = Position::default();
        assert_eq!(
            (1..=4).map(|depth| start.perft(depth)).collect::<Vec<_>>(),
            [30, 900, 25_470, 719_731]
        );
    }

    #[test]
    fn captures_go_to_hand_unpromoted_and_can_be_dropped() {
        // Sente's dragon on 5e takes Gote's tokin on 5d.
        let position = setup(
            &[
                (4, 4, SENTE, Kind::Dragon),
                (3, 4, GOTE, Kind::Tokin),
                (8, 0, SENTE, Kind::King),
                (0, 8, GOTE, Kind::King),
            ],
            [[0; 7]; 2],
            SENTE,
        );
        let after = position.make(Move::Step {
            from: 40,
            to: 31,
            promote: false,
        });

        assert_eq!(after.in_hand(SENTE, Kind::Pawn), 1);
        assert_eq!(
            after.piece(31),
            Some(Piece {
                owner: SENTE,
                kind: Kind::Dragon
            })
        );
    }

    #[test]
    fn pawn_drops_follow_the_pawn_rules() {
        // Sente holds a pawn and already has a pawn on column 0.
        let position = setup(
            &[
                (6, 0, SENTE, Kind::Pawn),
                (8, 4, SENTE, Kind::King),
                (0, 4, GOTE, Kind::King),
            ],
            [[1, 0, 0, 0, 0, 0, 0], [0; 7]],
            SENTE,
        );
        let drops = drops_of(&position, Kind::Pawn);

        assert!(
            drops.iter().all(|&to| usize::from(to) % SIZE != 0),
            "two pawns on a file"
        );
        assert!(
            drops.iter().all(|&to| usize::from(to) / SIZE != 0),
            "last row"
        );
        assert_ne!(drops, Vec::<u8>::new());
    }

    #[test]
    fn knights_and_lances_cannot_be_dropped_where_they_cannot_move() {
        let position = setup(
            &[(8, 4, SENTE, Kind::King), (0, 4, GOTE, Kind::King)],
            [[0, 1, 1, 0, 0, 0, 0], [0; 7]],
            SENTE,
        );
        assert!(drops_of(&position, Kind::Lance).iter().all(|&to| to >= 9));
        assert!(drops_of(&position, Kind::Knight).iter().all(|&to| to >= 18));
    }

    #[test]
    fn dropping_a_pawn_to_checkmate_is_illegal() {
        // Gote's king on 1a (row 0, column 8) is boxed in by its own lance and knight;
        // a Sente gold on row 2 covers the escape. A pawn drop on row 1 column 8 would mate.
        let position = setup(
            &[
                (0, 8, GOTE, Kind::King),
                (0, 7, GOTE, Kind::Knight),
                (1, 7, GOTE, Kind::Lance),
                (2, 8, SENTE, Kind::Gold),
                (8, 0, SENTE, Kind::King),
            ],
            [[1, 0, 0, 0, 0, 0, 0], [0; 7]],
            SENTE,
        );
        let mate_square = u8::try_from(SIZE + 8).expect("small");
        let mate = Move::Drop {
            kind: Kind::Pawn,
            to: mate_square,
        };

        let after = position.make(mate);
        assert!(
            after.in_check() && after.legal_moves().is_empty(),
            "the drop would mate"
        );
        assert!(!position.legal_moves().contains(&mate));
    }

    #[test]
    fn promotion_is_optional_in_the_zone_and_forced_when_stuck() {
        let position = setup(
            &[
                (3, 0, SENTE, Kind::Silver),
                (1, 2, SENTE, Kind::Pawn),
                (8, 4, SENTE, Kind::King),
                (0, 6, GOTE, Kind::King),
            ],
            [[0; 7]; 2],
            SENTE,
        );
        let moves = position.legal_moves();
        let silver_to_zone: Vec<bool> = moves
            .iter()
            .filter_map(|mv| match *mv {
                Move::Step {
                    from: 27,
                    to: 18,
                    promote,
                } => Some(promote),
                _ => None,
            })
            .collect();
        assert_eq!(silver_to_zone.len(), 2, "promote or not");
        let pawn_to_last: Vec<bool> = moves
            .iter()
            .filter_map(|mv| match *mv {
                Move::Step {
                    from: 11,
                    to: 2,
                    promote,
                } => Some(promote),
                _ => None,
            })
            .collect();
        assert_eq!(pawn_to_last, [true], "a pawn on the last row must promote");
    }

    #[test]
    fn notation_names_drops_captures_and_promotions() {
        let start = Position::default();
        // Sente's pawn on 7g (row 6, column 2) to 7f.
        assert_eq!(
            start.notation(Move::Step {
                from: 56,
                to: 47,
                promote: false
            }),
            "P-7f"
        );
        let position = setup(
            &[(8, 4, SENTE, Kind::King), (0, 4, GOTE, Kind::King)],
            [[0, 0, 0, 1, 0, 0, 0], [0; 7]],
            SENTE,
        );
        assert_eq!(
            position.notation(Move::Drop {
                kind: Kind::Silver,
                to: 40
            }),
            "S*5e"
        );
    }

    #[test]
    fn computer_moves_stay_legal() {
        let mut rng = StdRng::seed_from_u64(4);
        let mut game = Shogi::new();
        for _ in 0..120 {
            if game.outcome().is_some() {
                break;
            }
            let mv = game.choose_move(1, 0.5, &mut rng).expect("a move");
            game.play_move(mv).expect("legal");
        }
        assert_eq!(game.notation().len(), game.moves().len());
    }

    #[test]
    fn computer_takes_a_free_rook() {
        // Sente's rook on 5i sees Gote's rook on 5c with nothing between.
        let position = setup(
            &[
                (8, 4, SENTE, Kind::Rook),
                (2, 4, GOTE, Kind::Rook),
                (8, 0, SENTE, Kind::King),
                (0, 8, GOTE, Kind::King),
            ],
            [[0; 7]; 2],
            SENTE,
        );
        let limits = Limits {
            max_depth: 2,
            time: TIME_LIMIT,
            random_chance: 0.0,
        };
        let mv = deep_search::best_move(
            &position,
            &[position.hash],
            limits,
            &mut StdRng::seed_from_u64(1),
        );
        assert!(matches!(
            mv,
            Some(Move::Step {
                from: 76,
                to: 22,
                ..
            })
        ));
    }

    #[test]
    fn fourfold_repetition_draws() {
        let mut game = Shogi::new();
        // Both kings step out and back, twice... three cycles reach the fourth occurrence.
        let cycle = [
            Move::Step {
                from: 76,
                to: 67,
                promote: false,
            },
            Move::Step {
                from: 4,
                to: 13,
                promote: false,
            },
            Move::Step {
                from: 67,
                to: 76,
                promote: false,
            },
            Move::Step {
                from: 13,
                to: 4,
                promote: false,
            },
        ];
        for _ in 0..3 {
            for mv in cycle {
                game.play_move(mv).expect("legal");
            }
        }
        assert_eq!(game.outcome(), Some(Outcome::Repetition));
    }

    #[test]
    fn the_starting_sfen_is_the_starting_position() -> Result<(), SfenError> {
        let start = "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1";

        assert_eq!(Position::from_sfen(start)?, Position::default());
        Ok(())
    }

    #[test]
    fn sfen_reads_promotions_hands_and_the_side_to_move() -> Result<(), SfenError> {
        let position = Position::from_sfen("4k4/9/9/9/4+B4/9/9/9/4K4 w 2Pb")?;

        assert_eq!(
            position.piece(40),
            Some(Piece {
                owner: SENTE,
                kind: Kind::Horse
            })
        );
        assert_eq!(position.side_to_move(), GOTE);
        assert_eq!(position.in_hand(SENTE, Kind::Pawn), 2);
        assert_eq!(position.in_hand(GOTE, Kind::Bishop), 1);
        let same = setup(
            &[
                (0, 4, GOTE, Kind::King),
                (4, 4, SENTE, Kind::Horse),
                (8, 4, SENTE, Kind::King),
            ],
            [[2, 0, 0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 1, 0]],
            GOTE,
        );
        assert_eq!(position.hash(), same.hash());
        Ok(())
    }

    #[test]
    fn broken_sfen_is_refused_with_the_reason() {
        let cases = [
            ("4k4/9/9/9/9/9/9/9/4K4 b", SfenError::MissingField),
            ("4k4/9/9/9/9/9/9/4K4 b -", SfenError::BadBoard),
            ("4k4/9/9/9/9/9/9/9/4K5 b -", SfenError::BadBoard),
            ("4k4/9/9/9/9/9/9/9/4K3+ b -", SfenError::BadBoard),
            ("4k4/9/9/9/4X4/9/9/9/4K4 b -", SfenError::BadPiece('X')),
            ("4k4/9/9/9/4+G4/9/9/9/4K4 b -", SfenError::BadPiece('G')),
            ("9/9/9/9/9/9/9/9/4K4 b -", SfenError::Kings),
            ("4k4/9/9/9/9/9/9/9/4K4 x -", SfenError::BadSide),
            ("4k4/9/9/9/9/9/9/9/4K4 b K", SfenError::BadHand),
            ("4k4/9/9/9/9/9/9/9/4K4 b 19P", SfenError::BadHand),
            ("4k4/9/9/9/9/9/9/9/4K4 b 2", SfenError::BadHand),
        ];
        for (sfen, error) in cases {
            assert_eq!(Position::from_sfen(sfen), Err(error), "{sfen}");
        }
    }

    #[test]
    fn a_game_from_a_position_starts_there() -> Result<(), SfenError> {
        let position = Position::from_sfen("4k4/9/9/9/9/9/9/9/4K4 b G 1")?;
        let game = Shogi::from_position(position);

        assert_eq!(*game.position(), position);
        assert_eq!(game.moves(), []);
        assert_eq!(game.outcome(), None);
        Ok(())
    }
}
