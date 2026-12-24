//! The chess computer's knowledge: material and piece-square evaluation and move
//! ordering. The search itself is the shared one in [`crate::deep_search`].

use std::time::Duration;

use rand::Rng;

use super::{Kind, Move, Position, Special, WHITE, squares};
use crate::deep_search::{self, DeepPosition, Limits};

/// Deepest search, in moves; Hard deepens toward it until time runs out.
pub const MAX_DEPTH: u32 = 64;
/// Longest the computer thinks about one move.
const TIME_LIMIT: Duration = Duration::from_millis(1500);

/// Piece values in centipawns: pawn, knight, bishop, rook, queen, king.
const VALUES: [i32; 6] = [100, 320, 330, 500, 900, 0];

/// Piece-square bonuses from White's side, written rank 8 first so they read like a
/// board (the widely used "simplified evaluation function" tables).
#[rustfmt::skip]
const TABLES: [[i32; 64]; 6] = [
    [
         0,  0,  0,  0,  0,  0,  0,  0,
        50, 50, 50, 50, 50, 50, 50, 50,
        10, 10, 20, 30, 30, 20, 10, 10,
         5,  5, 10, 25, 25, 10,  5,  5,
         0,  0,  0, 20, 20,  0,  0,  0,
         5, -5,-10,  0,  0,-10, -5,  5,
         5, 10, 10,-20,-20, 10, 10,  5,
         0,  0,  0,  0,  0,  0,  0,  0,
    ],
    [
       -50,-40,-30,-30,-30,-30,-40,-50,
       -40,-20,  0,  0,  0,  0,-20,-40,
       -30,  0, 10, 15, 15, 10,  0,-30,
       -30,  5, 15, 20, 20, 15,  5,-30,
       -30,  0, 15, 20, 20, 15,  0,-30,
       -30,  5, 10, 15, 15, 10,  5,-30,
       -40,-20,  0,  5,  5,  0,-20,-40,
       -50,-40,-30,-30,-30,-30,-40,-50,
    ],
    [
       -20,-10,-10,-10,-10,-10,-10,-20,
       -10,  0,  0,  0,  0,  0,  0,-10,
       -10,  0,  5, 10, 10,  5,  0,-10,
       -10,  5,  5, 10, 10,  5,  5,-10,
       -10,  0, 10, 10, 10, 10,  0,-10,
       -10, 10, 10, 10, 10, 10, 10,-10,
       -10,  5,  0,  0,  0,  0,  5,-10,
       -20,-10,-10,-10,-10,-10,-10,-20,
    ],
    [
         0,  0,  0,  0,  0,  0,  0,  0,
         5, 10, 10, 10, 10, 10, 10,  5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
        -5,  0,  0,  0,  0,  0,  0, -5,
         0,  0,  0,  5,  5,  0,  0,  0,
    ],
    [
       -20,-10,-10, -5, -5,-10,-10,-20,
       -10,  0,  0,  0,  0,  0,  0,-10,
       -10,  0,  5,  5,  5,  5,  0,-10,
        -5,  0,  5,  5,  5,  5,  0, -5,
         0,  0,  5,  5,  5,  5,  0, -5,
       -10,  5,  5,  5,  5,  5,  0,-10,
       -10,  0,  5,  0,  0,  0,  0,-10,
       -20,-10,-10, -5, -5,-10,-10,-20,
    ],
    // The king's middlegame table: stay sheltered behind the pawns.
    [
       -30,-40,-40,-50,-50,-40,-40,-30,
       -30,-40,-40,-50,-50,-40,-40,-30,
       -30,-40,-40,-50,-50,-40,-40,-30,
       -30,-40,-40,-50,-50,-40,-40,-30,
       -20,-30,-30,-40,-40,-30,-30,-20,
       -10,-20,-20,-20,-20,-20,-20,-10,
        20, 20,  0,  0,  0,  0, 20, 20,
        20, 30, 10,  0,  0, 10, 30, 20,
    ],
];

/// The king's endgame table: come to the center.
#[rustfmt::skip]
const KING_ENDGAME: [i32; 64] = [
   -50,-40,-30,-20,-20,-30,-40,-50,
   -30,-20,-10,  0,  0,-10,-20,-30,
   -30,-10, 20, 30, 30, 20,-10,-30,
   -30,-10, 30, 40, 40, 30,-10,-30,
   -30,-10, 30, 40, 40, 30,-10,-30,
   -30,-10, 20, 30, 30, 20,-10,-30,
   -30,-30,  0,  0,  0,  0,-30,-30,
   -50,-30,-30,-30,-30,-30,-30,-50,
];

/// Game phase weight of each kind, 24 in all at the start: the king's table blends from
/// middlegame to endgame as pieces come off.
const PHASE: [i32; 6] = [0, 1, 1, 2, 4, 0];
const FULL_PHASE: i32 = 24;

/// Evaluation in centipawns from the side to move's point of view.
pub fn evaluate(position: &Position) -> i32 {
    let mut score = 0;
    let mut phase = 0;
    let mut king_middle = 0;
    let mut king_end = 0;
    for color in 0..2u8 {
        let sign = if color == WHITE { 1 } else { -1 };
        let pieces = &position.pieces[usize::from(color)];
        for kind in Kind::ALL {
            for square in squares(pieces[kind.index()]) {
                // The tables are drawn from White's side with rank 8 first; flipping the
                // rank (XOR 0b111000, which is 56) gives White's index, and Black reads them as drawn.
                let index = if color == WHITE {
                    square ^ 0b11_1000
                } else {
                    square
                };
                phase += PHASE[kind.index()];
                if kind == Kind::King {
                    king_middle += sign * TABLES[kind.index()][index];
                    king_end += sign * KING_ENDGAME[index];
                } else {
                    score += sign * (VALUES[kind.index()] + TABLES[kind.index()][index]);
                }
            }
        }
        if pieces[Kind::Bishop.index()].count_ones() >= 2 {
            score += sign * 30;
        }
    }
    let phase = phase.min(FULL_PHASE);
    score += (king_middle * phase + king_end * (FULL_PHASE - phase)) / FULL_PHASE;
    if position.side == WHITE {
        score
    } else {
        -score
    }
}

impl DeepPosition for Position {
    type Move = Move;

    fn legal_moves(&self) -> Vec<Move> {
        Position::legal_moves(self)
    }

    fn legal_captures(&self) -> Vec<Move> {
        Position::legal_captures(self)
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

    /// Checkmate loses; stalemate is a draw.
    fn stuck_loses(&self) -> bool {
        self.in_check()
    }

    /// A position can only repeat one since the last capture or pawn move.
    fn repetition_window(&self) -> usize {
        usize::from(self.halfmove)
    }

    fn rule_draw(&self) -> bool {
        self.halfmove >= 100
    }

    /// Captures by most valuable victim and least valuable attacker, then promotions.
    fn order_score(&self, mv: Move) -> i32 {
        let victim = self.piece(mv.to).map(|piece| VALUES[piece.kind.index()]);
        let attacker = self
            .piece(mv.from)
            .map_or(0, |piece| VALUES[piece.kind.index()]);
        if let Some(victim) = victim.or((mv.special == Special::EnPassant).then_some(100)) {
            return 10_000 + victim * 10 - attacker / 10;
        }
        mv.promotion.map_or(0, |kind| 9_000 + VALUES[kind.index()])
    }
}

/// Choose a move for the side to move in `position`.
///
/// # Arguments
///
/// * `position` - The position to move in.
/// * `history` - Hashes of the game's positions so far (the current one last), so the
///   search treats repeating a position as a draw.
/// * `max_depth` - Deepest iteration; iterations also stop at the time limit.
/// * `random_chance` - Probability of a random legal move instead.
/// * `rng` - Breaks ties between equally good moves.
pub fn best_move<R: Rng + ?Sized>(
    position: &Position,
    history: &[u64],
    max_depth: u32,
    random_chance: f64,
    rng: &mut R,
) -> Option<Move> {
    let limits = Limits {
        max_depth,
        time: TIME_LIMIT,
        random_chance,
    };
    deep_search::best_move(position, history, limits, rng)
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn choose(fen: &str, depth: u32) -> String {
        let position = Position::from_fen(fen).expect("valid");
        let mv = best_move(
            &position,
            &[position.hash],
            depth,
            0.0,
            &mut StdRng::seed_from_u64(1),
        )
        .expect("a move");
        super::super::notation::uci(mv)
    }

    #[test]
    fn evaluation_is_symmetric() {
        assert_eq!(evaluate(&Position::default()), 0);
        let white_up = Position::from_fen("4k3/8/8/8/8/8/8/3QK3 w - - 0 1").expect("valid");
        let black_up = Position::from_fen("3qk3/8/8/8/8/8/8/4K3 b - - 0 1").expect("valid");
        assert_eq!(evaluate(&white_up), evaluate(&black_up));
        assert!(evaluate(&white_up) > 800);
    }

    #[test]
    fn finds_mate_in_one() {
        // Back-rank mate: Ra8#.
        assert_eq!(choose("6k1/5ppp/8/8/8/8/8/R5K1 w - - 0 1", 2), "a1a8");
    }

    #[test]
    fn takes_a_hanging_queen_and_sees_recaptures() {
        // The queen on d5 is free.
        assert_eq!(choose("4k3/8/8/3q4/8/8/3R4/4K3 w - - 0 1", 1), "d2d5");
        // The queen on d5 is defended by a pawn on e6: taking it with the rook still wins
        // material (rook for queen), quiescence sees the recapture either way.
        assert_eq!(choose("4k3/8/4p3/3q4/8/8/3R4/4K3 w - - 0 1", 2), "d2d5");
    }
}
