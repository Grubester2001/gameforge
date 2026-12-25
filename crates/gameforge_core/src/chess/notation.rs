//! Text formats: FEN positions, standard algebraic notation (SAN) and PGN game records.

use std::fmt::Write;

use thiserror::Error;

use super::{
    BLACK, BLACK_KING_SIDE, BLACK_QUEEN_SIDE, Chess, Kind, Move, Position, Special, WHITE,
    WHITE_KING_SIDE, WHITE_QUEEN_SIDE, square_name, tables::ZOBRIST,
};

/// The starting position in FEN.
pub const START_FEN: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// Why a FEN string was refused.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FenError {
    /// The piece placement is malformed (wrong row count or length, unknown letter).
    #[error("bad piece placement: {0}")]
    Placement(String),
    /// A side has no king, or more than one.
    #[error("each side needs exactly one king")]
    Kings,
    /// The side to move, castling, en passant or a counter field is malformed.
    #[error("bad field: {0}")]
    Field(String),
}

impl Position {
    /// Read a position from FEN, the standard one-line description of a chess position.
    ///
    /// # Errors
    ///
    /// [`FenError`] if a field is malformed or a side does not have exactly one king.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::chess::Position;
    ///
    /// let after_e4 =
    ///     Position::from_fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1")?;
    /// assert_eq!(after_e4.side_to_move(), 1);
    /// # Ok::<(), gameforge_core::chess::FenError>(())
    /// ```
    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        let mut fields = fen.split_whitespace();
        let placement = fields.next().unwrap_or_default();
        let mut position = Self::empty();
        let rows: Vec<&str> = placement.split('/').collect();
        if rows.len() != 8 {
            return Err(FenError::Placement(placement.to_owned()));
        }
        for (row_index, row) in rows.iter().enumerate() {
            let rank = 7 - row_index;
            let mut file = 0;
            for symbol in row.chars() {
                if let Some(skip) = symbol.to_digit(10) {
                    file += skip as usize;
                    continue;
                }
                let kind = Kind::ALL
                    .into_iter()
                    .find(|kind| kind.letter() == symbol.to_ascii_uppercase())
                    .ok_or_else(|| FenError::Placement(placement.to_owned()))?;
                if file >= 8 {
                    return Err(FenError::Placement(placement.to_owned()));
                }
                let color = if symbol.is_ascii_uppercase() {
                    WHITE
                } else {
                    BLACK
                };
                position.put(color, kind, rank * 8 + file);
                file += 1;
            }
            if file != 8 {
                return Err(FenError::Placement(placement.to_owned()));
            }
        }
        if (0..2).any(|color| position.pieces[color][Kind::King.index()].count_ones() != 1) {
            return Err(FenError::Kings);
        }
        position.side = match fields.next() {
            Some("w") | None => WHITE,
            Some("b") => BLACK,
            Some(other) => return Err(FenError::Field(other.to_owned())),
        };
        if position.side == BLACK {
            position.hash ^= ZOBRIST.side;
        }
        let castling = fields.next().unwrap_or("-");
        for symbol in castling.chars().filter(|&symbol| symbol != '-') {
            position.castling |= match symbol {
                'K' => WHITE_KING_SIDE,
                'Q' => WHITE_QUEEN_SIDE,
                'k' => BLACK_KING_SIDE,
                'q' => BLACK_QUEEN_SIDE,
                _ => return Err(FenError::Field(castling.to_owned())),
            };
        }
        position.hash ^= ZOBRIST.castling[usize::from(position.castling)];
        let en_passant = fields.next().unwrap_or("-");
        if en_passant != "-" {
            let square =
                parse_square(en_passant).ok_or_else(|| FenError::Field(en_passant.to_owned()))?;
            position.en_passant = Some(square);
            position.hash ^= ZOBRIST.en_passant[usize::from(square % 8)];
        }
        let mut counter = |default: u16| -> Result<u16, FenError> {
            fields.next().map_or(Ok(default), |text| {
                text.parse().map_err(|_| FenError::Field(text.to_owned()))
            })
        };
        position.halfmove = counter(0)?;
        position.fullmove = counter(1)?;
        Ok(position)
    }

    /// The position in FEN, the standard one-line text form [`Self::from_fen`] reads.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::chess::Position;
    ///
    /// let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    /// assert_eq!(Position::from_fen(start)?.fen(), start);
    /// # Ok::<(), gameforge_core::chess::FenError>(())
    /// ```
    #[must_use]
    pub fn fen(&self) -> String {
        let mut fen = String::with_capacity(90);
        for rank in (0..8).rev() {
            let mut empty = 0u8;
            for file in 0..8 {
                match self.board[rank * 8 + file] {
                    Some(piece) => {
                        if empty > 0 {
                            fen.push(char::from(b'0' + empty));
                            empty = 0;
                        }
                        let letter = piece.kind.letter();
                        fen.push(if piece.color == WHITE {
                            letter
                        } else {
                            letter.to_ascii_lowercase()
                        });
                    }
                    None => empty += 1,
                }
            }
            if empty > 0 {
                fen.push(char::from(b'0' + empty));
            }
            if rank > 0 {
                fen.push('/');
            }
        }
        fen.push_str(if self.side == WHITE { " w " } else { " b " });
        let rights = [
            (WHITE_KING_SIDE, 'K'),
            (WHITE_QUEEN_SIDE, 'Q'),
            (BLACK_KING_SIDE, 'k'),
            (BLACK_QUEEN_SIDE, 'q'),
        ];
        let before = fen.len();
        for (right, letter) in rights {
            if self.castling & right != 0 {
                fen.push(letter);
            }
        }
        if fen.len() == before {
            fen.push('-');
        }
        let en_passant = self.en_passant.map_or_else(|| "-".to_owned(), square_name);
        // Writing to a `String` cannot fail, so the `fmt::Result` is ignored.
        let _ = write!(fen, " {en_passant} {} {}", self.halfmove, self.fullmove);
        fen
    }

    /// `mv` in standard algebraic notation, such as "Nbd7", "exd5", "e8=Q+" or "O-O".
    #[must_use]
    pub fn san(&self, mv: Move) -> String {
        let mut text = if mv.special == Special::Castle {
            if mv.to > mv.from { "O-O" } else { "O-O-O" }.to_owned()
        } else {
            self.san_body(mv)
        };
        let after = self.make(mv);
        if after.in_check() {
            text.push(if after.legal_moves().is_empty() {
                '#'
            } else {
                '+'
            });
        }
        text
    }

    /// The piece, disambiguation, capture and destination of a non-castling move.
    fn san_body(&self, mv: Move) -> String {
        let Some(piece) = self.piece(mv.from) else {
            return uci(mv);
        };
        let capture = self.piece(mv.to).is_some() || mv.special == Special::EnPassant;
        let mut text = String::with_capacity(7);
        if piece.kind == Kind::Pawn {
            if capture {
                text.push(char::from(b'a' + mv.from % 8));
            }
        } else {
            text.push(piece.kind.letter());
            // Other pieces of the same kind that could also reach the square.
            let rivals: Vec<u8> = self
                .legal_moves()
                .into_iter()
                .filter(|other| {
                    other.to == mv.to
                        && other.from != mv.from
                        && self.piece(other.from).is_some_and(|p| p.kind == piece.kind)
                })
                .map(|other| other.from)
                .collect();
            if !rivals.is_empty() {
                let same_file = rivals.iter().any(|&from| from % 8 == mv.from % 8);
                let same_rank = rivals.iter().any(|&from| from / 8 == mv.from / 8);
                let name = square_name(mv.from);
                if !same_file {
                    text.push_str(&name[..1]);
                } else if !same_rank {
                    text.push_str(&name[1..]);
                } else {
                    text.push_str(&name);
                }
            }
        }
        if capture {
            text.push('x');
        }
        text.push_str(&square_name(mv.to));
        if let Some(kind) = mv.promotion {
            text.push('=');
            text.push(kind.letter());
        }
        text
    }
}

/// `mv` in UCI form, such as "e2e4" or "e7e8q".
#[must_use]
pub fn uci(mv: Move) -> String {
    let promotion = mv
        .promotion
        .map(|kind| kind.letter().to_ascii_lowercase().to_string())
        .unwrap_or_default();
    format!("{}{}{promotion}", square_name(mv.from), square_name(mv.to))
}

/// The square named like "e3".
fn parse_square(name: &str) -> Option<u8> {
    let bytes = name.as_bytes();
    let (file, rank) = (*bytes.first()?, *bytes.get(1)?);
    ((b'a'..=b'h').contains(&file) && (b'1'..=b'8').contains(&rank) && bytes.len() == 2)
        .then(|| (rank - b'1') * 8 + (file - b'a'))
}

/// Characters per line of PGN move text, as the standard recommends.
const PGN_LINE: usize = 80;

/// The game in PGN: the seven standard header tags, then the numbered moves.
pub fn pgn(game: &Chess, white: &str, black: &str) -> String {
    let result = game.outcome().map_or("*", |outcome| outcome.result());
    let mut text = format!(
        "[Event \"Casual game\"]\n[Site \"GameForge\"]\n[Date \"????.??.??\"]\n\
         [Round \"-\"]\n[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{result}\"]\n\n"
    );
    let tokens = game
        .san_moves()
        .chunks(2)
        .enumerate()
        .flat_map(|(index, pair)| {
            std::iter::once(format!("{}.", index + 1)).chain(pair.iter().cloned())
        })
        .chain(std::iter::once(result.to_owned()));
    let mut line_length = 0;
    for token in tokens {
        if line_length > 0 && line_length + 1 + token.len() > PGN_LINE {
            text.push('\n');
            line_length = 0;
        } else if line_length > 0 {
            text.push(' ');
            line_length += 1;
        }
        line_length += token.len();
        text.push_str(&token);
    }
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn san_of(fen: &str, from: &str, to: &str) -> String {
        let position = Position::from_fen(fen).expect("valid");
        let (from, to) = (
            parse_square(from).expect("square"),
            parse_square(to).expect("square"),
        );
        let mv = position
            .legal_moves()
            .into_iter()
            .find(|mv| mv.from == from && mv.to == to && mv.promotion != Some(Kind::Knight))
            .expect("legal");
        position.san(mv)
    }

    #[test]
    fn fen_errors() {
        assert!(matches!(
            Position::from_fen("8/8/8"),
            Err(FenError::Placement(_))
        ));
        assert_eq!(
            Position::from_fen("8/8/8/8/8/8/8/8 w - - 0 1"),
            Err(FenError::Kings)
        );
        assert!(matches!(
            Position::from_fen("4k3/8/8/8/8/8/8/4K3 x - - 0 1"),
            Err(FenError::Field(_))
        ));
        assert_eq!(parse_square("e3"), Some(20));
        assert_eq!(parse_square("i9"), None);
    }

    #[test]
    fn san_disambiguates_and_marks_checks() {
        // Knights on b1 and f1 can both reach d2.
        let fen = "4k3/8/8/8/8/8/8/1N2KN2 w - - 0 1";
        assert_eq!(san_of(fen, "b1", "d2"), "Nbd2");
        // Rooks on a1 and a5 can both reach a3.
        let fen = "4k3/8/8/R7/8/8/8/R3K3 w - - 0 1";
        assert_eq!(san_of(fen, "a1", "a3"), "R1a3");
        assert_eq!(san_of(START_FEN, "g1", "f3"), "Nf3");
        // Promotion with check.
        let fen = "4k3/1P6/8/8/8/8/8/4K3 w - - 0 1";
        assert_eq!(san_of(fen, "b7", "b8"), "b8=Q+");
        assert_eq!(
            san_of("r3k3/8/8/8/8/8/8/4K3 b q - 0 1", "e8", "c8"),
            "O-O-O"
        );
    }

    #[test]
    fn pgn_lists_moves_and_result() {
        let mut game = Chess::new();
        for (from, to) in [("e2", "e4"), ("e7", "e5")] {
            let (from, to) = (
                parse_square(from).expect("sq"),
                parse_square(to).expect("sq"),
            );
            let mv = game
                .position()
                .legal_moves()
                .into_iter()
                .find(|mv| mv.from == from && mv.to == to)
                .expect("legal");
            game.play_move(mv).expect("legal");
        }

        let text = game.pgn("You", "Computer");

        assert!(text.contains("[White \"You\"]"));
        assert!(text.contains("[Result \"*\"]"));
        assert!(text.ends_with("1. e4 e5 *\n"));
    }
}
