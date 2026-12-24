//! A deeper search for games with large move trees (chess, shogi): iterative deepening
//! alpha-beta with move ordering, killer moves, a quiescence search over captures, draws
//! by repetition, and a time limit.
//!
//! The root moves are split across CPU cores with rayon. Each thread starts its move with
//! the best score found so far by any thread (shared through an atomic), so later moves
//! are searched with a narrower window and prune more.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

use rand::seq::IndexedRandom;
use rand::{Rng, RngExt};
use rayon::prelude::*;

/// Score of being checkmated at the root; mates found sooner score further from zero.
pub const MATE: i32 = 30_000;
/// Larger than any score.
const INFINITY: i32 = 32_000;
/// How often (in nodes) a search checks the clock.
const CLOCK_INTERVAL: u64 = 4096;
/// Ordering bonus of a killer move: after captures and promotions, before quiet moves.
const KILLER_BONUS: i32 = 8_000;

/// A position the deep search can explore. Positions are small `Copy` values, so making
/// a move returns a new position rather than changing this one.
pub trait DeepPosition: Copy + Send + Sync {
    /// One move.
    type Move: Copy + PartialEq + Send + Sync;

    /// Every legal move.
    fn legal_moves(&self) -> Vec<Self::Move>;

    /// The legal captures (and promotions), searched until the position is quiet.
    fn legal_captures(&self) -> Vec<Self::Move>;

    /// The position after `mv`.
    fn make(&self, mv: Self::Move) -> Self;

    /// Evaluation for the side to move, in hundredths of a pawn; higher is better.
    fn evaluate(&self) -> i32;

    /// Hash identifying the position, for repetition.
    fn hash(&self) -> u64;

    /// When the side to move has no legal move: `true` if that loses (checkmate), `false`
    /// if it is a draw (stalemate in chess).
    fn stuck_loses(&self) -> bool;

    /// How many earlier positions could repeat this one (in chess, the positions since
    /// the last capture or pawn move).
    fn repetition_window(&self) -> usize;

    /// Whether the position is drawn by a rule such as chess's 50-move rule.
    fn rule_draw(&self) -> bool;

    /// Ordering score: captures (most valuable victim first) and promotions above zero,
    /// quiet moves zero. Higher is searched first.
    fn order_score(&self, mv: Self::Move) -> i32;
}

/// One thread's search state.
struct Searcher<'a, P: DeepPosition> {
    /// Hashes of the game's positions before the root, for repetition.
    history: &'a [u64],
    /// Hashes from the root down to the current node.
    path: Vec<u64>,
    /// Two quiet moves per ply that recently caused a cutoff.
    killers: Vec<[Option<P::Move>; 2]>,
    nodes: u64,
    deadline: Instant,
    stopped: &'a AtomicBool,
}

impl<P: DeepPosition> Searcher<'_, P> {
    fn out_of_time(&mut self) -> bool {
        self.nodes += 1;
        if self.nodes.is_multiple_of(CLOCK_INTERVAL) && Instant::now() >= self.deadline {
            self.stopped.store(true, Ordering::Relaxed);
        }
        self.stopped.load(Ordering::Relaxed)
    }

    /// Whether `position` already occurred on the path or earlier in the game.
    fn repeats(&self, position: &P) -> bool {
        let hash = position.hash();
        self.path
            .iter()
            .rev()
            .chain(self.history.iter().rev())
            .take(position.repetition_window())
            .any(|&earlier| earlier == hash)
    }

    fn ordered(&self, position: &P, mut moves: Vec<P::Move>, ply: usize) -> Vec<P::Move> {
        let killers = self.killers.get(ply).copied().unwrap_or([None; 2]);
        moves.sort_by_cached_key(|&mv| {
            let score = position.order_score(mv);
            if score == 0 && killers.contains(&Some(mv)) {
                -KILLER_BONUS
            } else {
                -score
            }
        });
        moves
    }

    /// Alpha-beta negamax: the score for the side to move, within (`alpha`, `beta`).
    fn negamax(&mut self, position: &P, depth: u32, mut alpha: i32, beta: i32, ply: usize) -> i32 {
        if self.out_of_time() {
            return 0;
        }
        if ply > 0 && (position.rule_draw() || self.repeats(position)) {
            return 0;
        }
        if depth == 0 {
            return self.quiesce(position, alpha, beta);
        }
        let moves = position.legal_moves();
        if moves.is_empty() {
            let ply = i32::try_from(ply).unwrap_or(0);
            return if position.stuck_loses() {
                -MATE + ply
            } else {
                0
            };
        }
        let moves = self.ordered(position, moves, ply);
        self.path.push(position.hash());
        let mut best = -INFINITY;
        for mv in moves {
            let score = -self.negamax(&position.make(mv), depth - 1, -beta, -alpha, ply + 1);
            best = best.max(score);
            alpha = alpha.max(score);
            if alpha >= beta {
                if position.order_score(mv) == 0 {
                    if self.killers.len() <= ply {
                        self.killers.resize(ply + 1, [None; 2]);
                    }
                    let slot = &mut self.killers[ply];
                    if slot[0] != Some(mv) {
                        *slot = [Some(mv), slot[0]];
                    }
                }
                break;
            }
        }
        self.path.pop();
        best
    }

    /// Search captures only until the position is quiet, so the evaluation is not taken
    /// in the middle of an exchange.
    fn quiesce(&mut self, position: &P, mut alpha: i32, beta: i32) -> i32 {
        if self.out_of_time() {
            return 0;
        }
        let stand_pat = position.evaluate();
        if stand_pat >= beta {
            return stand_pat;
        }
        alpha = alpha.max(stand_pat);
        let captures = self.ordered(position, position.legal_captures(), usize::MAX);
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

/// Search limits for [`best_move`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Deepest iteration, in moves.
    pub max_depth: u32,
    /// Longest the search may run.
    pub time: Duration,
    /// Probability of playing a random legal move instead.
    pub random_chance: f64,
}

/// Choose a move for the side to move in `position`.
///
/// # Arguments
///
/// * `position` - The position to move in.
/// * `history` - Hashes of the game's positions so far (the current one last), so the
///   search treats repeating a position as a draw.
/// * `limits` - Depth, time and randomness.
/// * `rng` - Breaks ties between equally good moves.
///
/// # Returns
///
/// The chosen move, or `None` with no legal move.
pub fn best_move<P: DeepPosition, R: Rng + ?Sized>(
    position: &P,
    history: &[u64],
    limits: Limits,
    rng: &mut R,
) -> Option<P::Move> {
    let moves = position.legal_moves();
    if moves.is_empty() {
        return None;
    }
    if limits.random_chance > 0.0 && rng.random_bool(limits.random_chance.clamp(0.0, 1.0)) {
        return moves.choose(rng).copied();
    }
    let deadline = Instant::now() + limits.time;
    let stopped = AtomicBool::new(false);
    // The root itself is in `history`; the search's own path starts below it.
    let earlier = history.split_last().map_or(&[][..], |(_, earlier)| earlier);
    let mut ordered = moves;
    ordered.sort_by_cached_key(|&mv| -position.order_score(mv));
    let mut best: Vec<P::Move> = Vec::new();
    for depth in 1..=limits.max_depth.max(1) {
        let alpha = AtomicI32::new(-INFINITY);
        let mut scored: Vec<(P::Move, i32)> = ordered
            .par_iter()
            .map(|&mv| {
                let mut searcher = Searcher::<P> {
                    history: earlier,
                    path: vec![position.hash()],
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
