//! The chess computer: material and piece-square evaluation, alpha-beta search with
//! quiescence, and iterative deepening against a time limit.
//!
//! The root moves are split across CPU cores with rayon. Each thread starts its move with
//! the best score found so far by any thread (shared through an atomic), so later moves
//! are searched with a narrower window and prune more.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

use rand::seq::IndexedRandom;
use rand::{Rng, RngExt};
use rayon::prelude::*;

use super::{Kind, Move, Position, WHITE, squares};

/// Deepest search, in moves; Hard deepens toward it until time runs out.
pub const MAX_DEPTH: u32 = 64;
/// Longest the computer thinks about one move.
const TIME_LIMIT: Duration = Duration::from_millis(1500);
/// Score of being checkmated at the root; mates found sooner score further from zero.
const MATE: i32 = 30_000;
/// Larger than any score.
const INFINITY: i32 = 32_000;
/// How often (in nodes) a search checks the clock.
const CLOCK_INTERVAL: u64 = 4096;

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

/// Sort key for move ordering: captures by most valuable victim and least valuable
/// attacker first, then promotions, then the killer moves, then quiet moves.
fn order_key(position: &Position, mv: Move, killers: [Option<Move>; 2]) -> i32 {
    let victim = position
        .piece(mv.to)
        .map(|piece| VALUES[piece.kind.index()]);
    let attacker = position
        .piece(mv.from)
        .map_or(0, |piece| VALUES[piece.kind.index()]);
    if let Some(victim) = victim.or((mv.special == super::Special::EnPassant).then_some(100)) {
        return 10_000 + victim * 10 - attacker / 10;
    }
    if let Some(kind) = mv.promotion {
        return 9_000 + VALUES[kind.index()];
    }
    if killers.contains(&Some(mv)) {
        return 8_000;
    }
    0
}

/// One thread's search state.
struct Searcher<'a> {
    /// Hashes of the game's positions before the root, for repetition.
    history: &'a [u64],
    /// Hashes from the root down to the current node.
    path: Vec<u64>,
    /// Two quiet moves per ply that recently caused a cutoff.
    killers: Vec<[Option<Move>; 2]>,
    nodes: u64,
    deadline: Instant,
    stopped: &'a AtomicBool,
}

impl Searcher<'_> {
    fn out_of_time(&mut self) -> bool {
        self.nodes += 1;
        if self.nodes.is_multiple_of(CLOCK_INTERVAL) && Instant::now() >= self.deadline {
            self.stopped.store(true, Ordering::Relaxed);
        }
        self.stopped.load(Ordering::Relaxed)
    }

    /// Whether `hash` already occurred on the path or since the last irreversible move.
    fn repeats(&self, hash: u64, halfmove: u16) -> bool {
        let recent = usize::from(halfmove);
        self.path
            .iter()
            .rev()
            .chain(self.history.iter().rev())
            .take(recent)
            .any(|&h| h == hash)
    }

    /// Alpha-beta negamax: the score for the side to move, within (`alpha`, `beta`).
    fn negamax(
        &mut self,
        position: &Position,
        depth: u32,
        mut alpha: i32,
        beta: i32,
        ply: usize,
    ) -> i32 {
        if self.out_of_time() {
            return 0;
        }
        if ply > 0 && (position.halfmove >= 100 || self.repeats(position.hash, position.halfmove)) {
            return 0;
        }
        if depth == 0 {
            return self.quiesce(position, alpha, beta);
        }
        let mut moves = position.legal_moves();
        if moves.is_empty() {
            let ply = i32::try_from(ply).unwrap_or(0);
            return if position.in_check() { -MATE + ply } else { 0 };
        }
        if self.killers.len() <= ply {
            self.killers.resize(ply + 1, [None; 2]);
        }
        let killers = self.killers[ply];
        moves.sort_by_cached_key(|&mv| -order_key(position, mv, killers));
        self.path.push(position.hash);
        let mut best = -INFINITY;
        for mv in moves {
            let score = -self.negamax(&position.make(mv), depth - 1, -beta, -alpha, ply + 1);
            best = best.max(score);
            alpha = alpha.max(score);
            if alpha >= beta {
                let quiet = position.piece(mv.to).is_none() && mv.promotion.is_none();
                if quiet && self.killers[ply][0] != Some(mv) {
                    self.killers[ply] = [Some(mv), self.killers[ply][0]];
                }
                break;
            }
        }
        self.path.pop();
        best
    }

    /// Search captures only until the position is quiet, so the evaluation is not taken
    /// in the middle of an exchange.
    fn quiesce(&mut self, position: &Position, mut alpha: i32, beta: i32) -> i32 {
        if self.out_of_time() {
            return 0;
        }
        let stand_pat = evaluate(position);
        if stand_pat >= beta {
            return stand_pat;
        }
        alpha = alpha.max(stand_pat);
        let mut captures = position.legal_captures();
        captures.sort_by_cached_key(|&mv| -order_key(position, mv, [None; 2]));
        let mut best = stand_pat;
        for mv in captures {
            let score = -self.quiesce(&position.make(mv), -beta, -alpha);
            best = best.max(score);
            alpha = alpha.max(score);
            if alpha >= beta {
                break;
            }
        }
        best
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
    let moves = position.legal_moves();
    if moves.is_empty() {
        return None;
    }
    if random_chance > 0.0 && rng.random_bool(random_chance.clamp(0.0, 1.0)) {
        return moves.choose(rng).copied();
    }
    let deadline = Instant::now() + TIME_LIMIT;
    let stopped = AtomicBool::new(false);
    // The root itself is in `history`; the search's own path starts below it.
    let earlier = history.split_last().map_or(&[][..], |(_, earlier)| earlier);
    let mut ordered: Vec<Move> = moves;
    ordered.sort_by_cached_key(|&mv| -order_key(position, mv, [None; 2]));
    let mut best: Vec<Move> = Vec::new();
    for depth in 1..=max_depth.max(1) {
        let alpha = AtomicI32::new(-INFINITY);
        let mut scored: Vec<(Move, i32)> = ordered
            .par_iter()
            .map(|&mv| {
                let mut searcher = Searcher {
                    history: earlier,
                    path: vec![position.hash],
                    killers: Vec::new(),
                    nodes: 0,
                    deadline,
                    stopped: &stopped,
                };
                // Open the window one below the best so far: a move that cannot beat it
                // fails low, and any score at or above it is exact.
                let floor = alpha
                    .load(Ordering::Relaxed)
                    .saturating_sub(1)
                    .max(-INFINITY);
                let score = -searcher.negamax(&position.make(mv), depth - 1, -INFINITY, -floor, 1);
                alpha.fetch_max(score, Ordering::Relaxed);
                (mv, score)
            })
            .collect();
        if stopped.load(Ordering::Relaxed) && !best.is_empty() {
            break;
        }
        scored.sort_by_key(|&(_, score)| -score);
        let top = scored[0].1;
        best = scored
            .iter()
            .take_while(|&&(_, score)| score == top)
            .map(|&(mv, _)| mv)
            .collect();
        ordered = scored.into_iter().map(|(mv, _)| mv).collect();
        if top.abs() >= MATE - 100 || stopped.load(Ordering::Relaxed) {
            break;
        }
    }
    best.choose(rng).copied()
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
