//! Go on a 9 x 9 board with area scoring.
//!
//! Black and White take turns placing stones on the intersections. A group of stones with
//! no empty point beside it is captured. A player may pass; two passes in a row end the
//! game, and each side scores its stones plus the empty areas only it surrounds, with
//! White adding a 7.5-point komi for moving second.
//!
//! The board is two 81-bit sets (`u128`), one per colour, so groups, liberties and areas
//! are found with a few shifts and masks. The computer uses Monte Carlo tree search: it
//! plays many quick random games from the current position and favours the moves that win
//! most often.

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use rand::rngs::StdRng;
use rand::{Rng, RngExt, SeedableRng};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Lines along each side of the board.
pub const SIZE: usize = 9;

/// Intersections on the board.
pub const POINTS: usize = SIZE * SIZE;

/// The move that passes the turn.
pub const PASS: u8 = 81;

/// Points White adds to its score for moving second. The half point rules out ties.
pub const KOMI: f32 = 7.5;

/// Black, as a side; Black moves first.
pub const BLACK: usize = 0;

/// White, as a side.
pub const WHITE: usize = 1;

/// Column letters as Go players write them: A to J, skipping I so it is not taken for J.
const COLUMN_LETTERS: [char; SIZE] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J'];

/// Longest the computer thinks about one move.
const THINK_TIME: Duration = Duration::from_millis(1500);

/// Random games per unit of search "depth" from [`Go::ai_settings`].
const PLAYOUTS_PER_LEVEL: u32 = 1000;

/// Every point of the board.
pub(crate) const FULL: u128 = (1 << POINTS) - 1;

/// The points of the first and last columns.
const LEFT_EDGE: u128 = column_mask(0);
const RIGHT_EDGE: u128 = column_mask(SIZE - 1);

/// How a move is written down: "Pass", or the point's column letter and its row counted
/// from the bottom, such as "C7" for the third column of the third row from the top.
///
/// # Examples
///
/// ```
/// use gameforge_core::go::{PASS, move_name};
/// assert_eq!(move_name(0), "A9");
/// assert_eq!(move_name(80), "J1");
/// assert_eq!(move_name(PASS), "Pass");
/// ```
#[must_use]
pub fn move_name(mv: u8) -> String {
    let point = usize::from(mv);
    if point >= POINTS {
        return "Pass".to_owned();
    }
    format!("{}{}", COLUMN_LETTERS[point % SIZE], SIZE - point / SIZE)
}

/// SGF's letters for columns and rows, from the top left.
const SGF_LETTERS: &[u8; SIZE] = b"abcdefghi";

/// A game in SGF (Smart Game Format), the file format Go programs share: the board size,
/// komi, area scoring, the players, the result once the game is over, and every move.
///
/// # Arguments
///
/// * `moves` - The moves played from the empty board, in order: points, or [`PASS`].
/// * `black` - Black's name.
/// * `white` - White's name.
///
/// # Returns
///
/// The SGF text. Moves that the rules refuse (which a game never holds) are left out.
///
/// # Examples
///
/// ```
/// use gameforge_core::go::{PASS, sgf};
/// let text = sgf(&[40, PASS], "You", "The computer");
/// assert!(text.ends_with(";B[ee];W[])"));
/// ```
#[must_use]
pub fn sgf(moves: &[u8], black: &str, white: &str) -> String {
    let mut game = Go::new();
    let mut record = String::with_capacity(moves.len() * 6);
    for &mv in moves {
        let side = if game.to_move() == BLACK { 'B' } else { 'W' };
        if game.place(mv).is_err() {
            continue;
        }
        // SGF names a point by column then row, each a letter from "a" at the top left;
        // an empty value is a pass.
        // `write!` into a String cannot fail, so its result is safely ignored.
        let point = usize::from(mv);
        let _ = if point < POINTS {
            let letter = |index: usize| char::from(SGF_LETTERS[index]);
            write!(
                record,
                ";{side}[{}{}]",
                letter(point % SIZE),
                letter(point / SIZE)
            )
        } else {
            write!(record, ";{side}[]")
        };
    }
    let result = if game.is_over() {
        let margin = game.score();
        let winner = if margin > 0.0 { 'B' } else { 'W' };
        format!("RE[{winner}+{:.1}]", margin.abs())
    } else {
        String::new()
    };
    format!(
        "(;FF[4]GM[1]CA[UTF-8]AP[GameForge]SZ[{SIZE}]KM[{KOMI:.1}]RU[Chinese]\
         PB[{}]PW[{}]{result}\n{record})",
        sgf_text(black),
        sgf_text(white)
    )
}

/// `text` made safe inside an SGF value, where `]` and `\` must be escaped.
fn sgf_text(text: &str) -> String {
    text.replace('\\', "\\\\").replace(']', "\\]")
}

/// The points of column `column`.
const fn column_mask(column: usize) -> u128 {
    let mut mask = 0;
    let mut row = 0;
    while row < SIZE {
        mask |= 1 << (row * SIZE + column);
        row += 1;
    }
    mask
}

/// The bit of `point`.
const fn bit(point: usize) -> u128 {
    1 << point
}

/// Every point beside a point of `set` (up, down, left or right), on the board.
pub(crate) const fn expand(set: u128) -> u128 {
    ((set << SIZE) | (set >> SIZE) | ((set & !RIGHT_EDGE) << 1) | ((set & !LEFT_EDGE) >> 1)) & FULL
}

/// The connected part of `within` that contains the points of `seed`.
pub(crate) fn flood(seed: u128, within: u128) -> u128 {
    let mut region = seed & within;
    loop {
        let grown = (region | expand(region)) & within;
        if grown == region {
            return region;
        }
        region = grown;
    }
}

/// The connected groups of points in `set`.
pub(crate) fn components(mut set: u128) -> Vec<u128> {
    let mut groups = Vec::new();
    while set != 0 {
        // `set & set.wrapping_neg()` keeps only the lowest set bit: one seed point.
        let group = flood(set & set.wrapping_neg(), set);
        set &= !group;
        groups.push(group);
    }
    groups
}

/// Why a move was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The point is off the board.
    #[error("that point is off the board")]
    OffBoard,
    /// A stone is already there.
    #[error("that point is taken")]
    Occupied,
    /// It would retake a single stone at once, repeating the position (ko).
    #[error("ko: that would repeat the position, so play elsewhere first")]
    Ko,
    /// The stone would have no liberty and capture nothing.
    #[error("that stone would be captured at once")]
    Suicide,
    /// Both players have passed.
    #[error("the game is over")]
    GameOver,
}

/// A game of 9 x 9 Go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Go {
    /// Black's stones and White's stones.
    stones: [u128; 2],
    to_move: usize,
    /// The point the side to move may not play at because of ko.
    ko: Option<u8>,
    /// Passes in a row, up to 2.
    passes: u8,
    /// Stones each side has captured.
    captures: [u32; 2],
}

impl Default for Go {
    fn default() -> Self {
        Self::new()
    }
}

impl Go {
    /// An empty board with Black to move.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stones: [0; 2],
            to_move: BLACK,
            ko: None,
            passes: 0,
            captures: [0; 2],
        }
    }

    /// A board with these stones (one bit per point, row by row) and Black to move.
    pub(crate) const fn from_stones(black: u128, white: u128) -> Self {
        Self {
            stones: [black, white],
            to_move: BLACK,
            ko: None,
            passes: 0,
            captures: [0; 2],
        }
    }

    /// The points holding `side`'s stones, one bit per point.
    pub(crate) const fn stones_of(&self, side: usize) -> u128 {
        self.stones[side]
    }

    /// The stone on `point`: `Some(BLACK)`, `Some(WHITE)` or `None` for empty.
    #[must_use]
    pub fn stone(&self, point: usize) -> Option<usize> {
        let mask = bit(point);
        (0..2).find(|&side| self.stones[side] & mask != 0)
    }

    /// The side to move.
    #[must_use]
    pub const fn to_move(&self) -> usize {
        self.to_move
    }

    /// Stones captured by `side`.
    #[must_use]
    pub const fn captures(&self, side: usize) -> u32 {
        self.captures[side % 2]
    }

    /// Whether both players passed in a row.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        self.passes >= 2
    }

    /// Whether the last move was a pass.
    #[must_use]
    pub const fn last_was_pass(&self) -> bool {
        self.passes > 0
    }

    fn empty(&self) -> u128 {
        !(self.stones[0] | self.stones[1]) & FULL
    }

    /// Play `point` (row * 9 + column) or [`PASS`] for the side to move.
    ///
    /// # Errors
    ///
    /// [`MoveError::GameOver`], [`MoveError::OffBoard`], [`MoveError::Occupied`],
    /// [`MoveError::Ko`] or [`MoveError::Suicide`]; a refused move changes nothing.
    pub fn place(&mut self, point: u8) -> Result<(), MoveError> {
        if self.is_over() {
            return Err(MoveError::GameOver);
        }
        if point == PASS {
            self.passes += 1;
            self.ko = None;
            self.to_move = 1 - self.to_move;
            return Ok(());
        }
        let index = usize::from(point);
        if index >= POINTS {
            return Err(MoveError::OffBoard);
        }
        let mask = bit(index);
        if self.empty() & mask == 0 {
            return Err(MoveError::Occupied);
        }
        if self.ko == Some(point) {
            return Err(MoveError::Ko);
        }
        let (me, them) = (self.to_move, 1 - self.to_move);
        let mut next = *self;
        next.stones[me] |= mask;
        // Capture every neighbouring enemy group left without a liberty.
        let mut captured = 0;
        let mut enemies = expand(mask) & next.stones[them];
        while enemies != 0 {
            let group = flood(enemies & enemies.wrapping_neg(), next.stones[them]);
            enemies &= !group;
            if expand(group) & next.empty() == 0 {
                next.stones[them] &= !group;
                captured |= group;
            }
        }
        let own_group = flood(mask, next.stones[me]);
        let liberties = expand(own_group) & next.empty();
        if liberties == 0 {
            return Err(MoveError::Suicide);
        }
        // A lone stone that took a lone stone, and could be taken back at once, is ko.
        next.ko = (captured.is_power_of_two() && own_group == mask && liberties == captured)
            .then(|| u8::try_from(captured.trailing_zeros()).unwrap_or(PASS));
        next.captures[me] += captured.count_ones();
        next.passes = 0;
        next.to_move = them;
        *self = next;
        Ok(())
    }

    /// Whether `point` is a legal move for the side to move.
    #[must_use]
    pub fn is_legal(&self, point: u8) -> bool {
        let mut copy = *self;
        copy.place(point).is_ok()
    }

    /// Each side's area: its stones plus the empty regions that touch only its stones.
    #[must_use]
    pub fn areas(&self) -> [u32; 2] {
        let mut areas = [self.stones[0].count_ones(), self.stones[1].count_ones()];
        let mut empty = self.empty();
        while empty != 0 {
            let region = flood(empty & empty.wrapping_neg(), empty);
            empty &= !region;
            let border = expand(region) & !region;
            for side in 0..2 {
                if border != 0 && border & !self.stones[side] == 0 {
                    areas[side] += region.count_ones();
                }
            }
        }
        areas
    }

    /// Black's area minus White's area and komi: above zero means Black is ahead.
    #[must_use]
    pub fn score(&self) -> f32 {
        let [black, white] = self.areas();
        // Areas are at most 81, so the conversions are exact.
        f32::from(u16::try_from(black).unwrap_or(0))
            - f32::from(u16::try_from(white).unwrap_or(0))
            - KOMI
    }

    /// The side ahead by [`Self::score`]; once the game is over, the winner.
    #[must_use]
    pub fn leader(&self) -> usize {
        if self.score() > 0.0 { BLACK } else { WHITE }
    }

    /// Whether `point` is an eye of the side to move: empty, surrounded by its stones,
    /// with at most one diagonal held by the other side (none on the edge). Filling such a
    /// point only harms its owner, so random games never play there.
    fn is_own_eye(&self, point: usize) -> bool {
        let own = self.stones[self.to_move];
        let mask = bit(point);
        if expand(mask) & !own != 0 {
            return false;
        }
        let (row, column) = (point / SIZE, point % SIZE);
        let on_edge = row == 0 || column == 0 || row == SIZE - 1 || column == SIZE - 1;
        let enemy = self.stones[1 - self.to_move];
        let bad_diagonals = [(-1, -1), (-1, 1), (1, -1), (1, 1)]
            .into_iter()
            .filter_map(|(rows, columns)| {
                let r = row.checked_add_signed(rows)?;
                let c = column.checked_add_signed(columns)?;
                (r < SIZE && c < SIZE).then_some(r * SIZE + c)
            })
            .filter(|&diagonal| enemy & bit(diagonal) != 0)
            .count();
        bad_diagonals == 0 || (!on_edge && bad_diagonals == 1)
    }

    /// The moves a random game considers: every legal point that is not one of the
    /// mover's own eyes.
    fn candidates(&self) -> Vec<u8> {
        (0..POINTS)
            .filter(|&point| self.empty() & bit(point) != 0 && !self.is_own_eye(point))
            .filter_map(|point| u8::try_from(point).ok())
            .filter(|&point| self.is_legal(point))
            .collect()
    }

    /// The single liberty of the group holding `stone`, if it has only one.
    fn last_liberty(&self, stone: u128, side: usize) -> Option<u8> {
        let liberties = expand(flood(stone, self.stones[side])) & self.empty();
        liberties
            .is_power_of_two()
            .then(|| u8::try_from(liberties.trailing_zeros()).unwrap_or(PASS))
    }

    /// An urgent answer to the opponent's move at `last`: capture its group if that
    /// group is down to one liberty, else save one of the mover's groups beside it
    /// that it left with one liberty. Checking only around the last move keeps this
    /// cheap enough to run on every move of a random game.
    fn urgent_reply(&self, last: u8) -> Option<u8> {
        let index = usize::from(last);
        if index >= POINTS {
            return None;
        }
        let (me, them) = (self.to_move, 1 - self.to_move);
        let stone = bit(index);
        if self.stones[them] & stone != 0
            && let Some(capture) = self.last_liberty(stone, them)
            && self.is_legal(capture)
        {
            return Some(capture);
        }
        let mut threatened = expand(stone) & self.stones[me];
        while threatened != 0 {
            let first = threatened & threatened.wrapping_neg();
            threatened &= !flood(first, self.stones[me]);
            let Some(escape) = self.last_liberty(first, me) else {
                continue;
            };
            let mut after = *self;
            // Extending only helps if the group then has two liberties or more.
            if after.place(escape).is_ok()
                && after.last_liberty(bit(usize::from(escape)), me).is_none()
            {
                return Some(escape);
            }
        }
        None
    }

    /// Play a random game from here to the end and return Black's share of the result,
    /// from 0 (a heavy loss) to 1 (a big win). `last` is the
    /// move that led here; each side answers captures and threats to its groups at
    /// once, which makes the random games far more telling than pure chance.
    fn playout<R: Rng + ?Sized>(mut self, mut last: u8, rng: &mut R) -> f64 {
        // A random game rarely needs more than three moves per point.
        for _ in 0..POINTS * 3 {
            if self.is_over() {
                break;
            }
            if let Some(reply) = self.urgent_reply(last) {
                let _ = self.place(reply);
                last = reply;
                continue;
            }
            let mut empties: Vec<u8> = (0..POINTS)
                .filter(|&point| self.empty() & bit(point) != 0)
                .filter_map(|point| u8::try_from(point).ok())
                .collect();
            let mut chosen = PASS;
            // Try random empty points until one is legal and not an own eye.
            while !empties.is_empty() {
                let index = rng.random_range(0..empties.len());
                let point = empties.swap_remove(index);
                if !self.is_own_eye(usize::from(point)) && self.is_legal(point) {
                    chosen = point;
                    break;
                }
            }
            // `chosen` is legal or a pass, which is always legal before the game ends.
            let _ = self.place(chosen);
            last = chosen;
        }
        // Winning is what counts; the margin only breaks ties between moves that win
        // (or lose) every random game, so the search still prefers the bigger capture.
        // 81 is POINTS: the margin can never exceed the whole board plus komi.
        let margin = f64::from(self.score()) / (2.0 * (81.0 + f64::from(KOMI)));
        let won = if self.leader() == BLACK { 1.0 } else { 0.0 };
        0.8 * won + 0.2 * (0.5 + margin)
    }

    /// Choose a move by Monte Carlo tree search with `playouts` random games in all,
    /// spread over every CPU core, stopping early at [`THINK_TIME`].
    fn search<R: Rng + ?Sized>(&self, playouts: u32, rng: &mut R) -> u8 {
        let deadline = Instant::now() + THINK_TIME;
        let threads = u32::try_from(rayon::current_num_threads())
            .unwrap_or(1)
            .max(1);
        let seeds: Vec<u64> = (0..threads).map(|_| rng.random()).collect();
        // Each thread grows its own tree; their root visit counts are added together.
        let totals = seeds
            .into_par_iter()
            .map(|seed| {
                let mut tree = Tree::new(*self);
                let mut rng = StdRng::seed_from_u64(seed);
                for _ in 0..playouts.div_ceil(threads) {
                    if Instant::now() >= deadline {
                        break;
                    }
                    tree.step(&mut rng);
                }
                tree.root_visits()
            })
            .reduce(Vec::new, |mut sum, visits| {
                for (mv, count) in visits {
                    match sum.iter_mut().find(|(seen, _)| *seen == mv) {
                        Some((_, total)) => *total += count,
                        None => sum.push((mv, count)),
                    }
                }
                sum
            });
        totals
            .into_iter()
            .max_by_key(|&(_, count)| count)
            .map_or(PASS, |(mv, _)| mv)
    }

    /// The computer's move: pass when you just passed and it is ahead, else search.
    fn computer_move<R: Rng + ?Sized>(&self, level: u32, random_chance: f64, rng: &mut R) -> u8 {
        if self.last_was_pass() && self.leader() == self.to_move {
            return PASS;
        }
        let candidates = self.candidates();
        if candidates.is_empty() {
            return PASS;
        }
        if random_chance > 0.0 && rng.random_bool(random_chance.clamp(0.0, 1.0)) {
            return candidates[rng.random_range(0..candidates.len())];
        }
        self.search(level.saturating_mul(PLAYOUTS_PER_LEVEL), rng)
    }
}

/// One node of the search tree: the position after a move, with its statistics.
#[derive(Debug, Serialize, Deserialize)]
struct Node {
    game: Go,
    /// The move that led here.
    mv: u8,
    parent: Option<usize>,
    children: Vec<usize>,
    /// Moves not yet tried from here.
    untried: Vec<u8>,
    visits: u32,
    /// Total result of the random games for the side that made `mv`, each from 0 to 1.
    reward: f64,
}

/// A Monte Carlo search tree, stored as a list of nodes that refer to each other by index.
#[derive(Debug, Serialize, Deserialize)]
struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    fn new(root: Go) -> Self {
        Self {
            nodes: vec![Self::node(root, PASS, None)],
        }
    }

    fn node(game: Go, mv: u8, parent: Option<usize>) -> Node {
        let mut untried = if game.is_over() {
            Vec::new()
        } else {
            game.candidates()
        };
        if untried.is_empty() && !game.is_over() {
            untried.push(PASS);
        }
        Node {
            game,
            mv,
            parent,
            children: Vec::new(),
            untried,
            visits: 0,
            reward: 0.0,
        }
    }

    /// One round: pick a promising path, add a node, play a random game from it and
    /// count the result along the path.
    fn step<R: Rng + ?Sized>(&mut self, rng: &mut R) {
        // Selection: follow the child with the best upper confidence bound (UCT).
        let mut current = 0;
        while self.nodes[current].untried.is_empty() && !self.nodes[current].children.is_empty() {
            let parent_visits = f64::from(self.nodes[current].visits.max(1)).ln();
            current = self.nodes[current]
                .children
                .iter()
                .copied()
                .max_by(|&a, &b| {
                    let score = |index: usize| {
                        let node = &self.nodes[index];
                        let visits = f64::from(node.visits.max(1));
                        node.reward / visits + 0.7 * (parent_visits / visits).sqrt()
                    };
                    score(a).total_cmp(&score(b))
                })
                .unwrap_or(current);
        }
        // Expansion: add one untried move.
        if !self.nodes[current].untried.is_empty() {
            let untried = &mut self.nodes[current].untried;
            let mv = untried.swap_remove(rng.random_range(0..untried.len()));
            let mut game = self.nodes[current].game;
            let _ = game.place(mv);
            let child = self.nodes.len();
            self.nodes.push(Self::node(game, mv, Some(current)));
            self.nodes[current].children.push(child);
            current = child;
        }
        // Simulation and backpropagation.
        let black_share = self.nodes[current]
            .game
            .playout(self.nodes[current].mv, rng);
        let mut walk = Some(current);
        while let Some(index) = walk {
            let node = &mut self.nodes[index];
            node.visits += 1;
            // The side that made the node's move is the one not to move in its position.
            node.reward += if node.game.to_move() == BLACK {
                1.0 - black_share
            } else {
                black_share
            };
            walk = node.parent;
        }
    }

    /// Each root move with how many times the search visited it.
    fn root_visits(&self) -> Vec<(u8, u32)> {
        self.nodes[0]
            .children
            .iter()
            .map(|&child| (self.nodes[child].mv, self.nodes[child].visits))
            .collect()
    }
}

impl SearchGame for Go {
    type Move = u8;

    /// Search strength (thousands of random games) and random-move chance at
    /// `difficulty`. Hard also stops at a time limit.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (1, 0.1),
            Difficulty::Medium => (8, 0.0),
            Difficulty::Hard => (200, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<u8> {
        if self.is_over() {
            return Vec::new();
        }
        let mut moves: Vec<u8> = (0..POINTS)
            .filter_map(|point| u8::try_from(point).ok())
            .filter(|&point| self.is_legal(point))
            .collect();
        moves.push(PASS);
        moves
    }

    fn play(&self, mv: u8) -> Self {
        let mut next = *self;
        // The search only plays legal moves.
        let _ = next.place(mv);
        next
    }

    fn side_to_move(&self) -> u8 {
        u8::try_from(self.to_move).unwrap_or(0)
    }

    fn terminal_score(&self) -> Option<i32> {
        self.is_over().then(|| {
            if self.leader() == self.to_move {
                WIN_SCORE
            } else {
                -WIN_SCORE
            }
        })
    }

    fn evaluate(&self) -> i32 {
        // Whole points are close enough for a heuristic; the score is within +-90.
        #[allow(clippy::cast_possible_truncation)]
        let black_lead = self.score().round() as i32;
        if self.to_move == BLACK {
            black_lead
        } else {
            -black_lead
        }
    }

    fn choose_move<R: Rng + ?Sized>(
        &self,
        depth: u32,
        random_chance: f64,
        rng: &mut R,
    ) -> Option<u8> {
        (!self.is_over()).then(|| self.computer_move(depth, random_chance, rng))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The point at `row`, `column`.
    fn at(row: usize, column: usize) -> u8 {
        u8::try_from(row * SIZE + column).expect("on the board")
    }

    #[test]
    fn moves_are_named_by_column_letter_and_row_from_the_bottom() {
        assert_eq!(move_name(at(2, 2)), "C7");
        assert_eq!(move_name(at(8, 8)), "J1");
        assert_eq!(move_name(at(0, 7)), "H9");
        assert_eq!(move_name(PASS), "Pass");
    }

    fn play_all(moves: &[u8]) -> Go {
        let mut game = Go::new();
        for &mv in moves {
            game.place(mv).expect("legal move");
        }
        game
    }

    #[test]
    fn a_surrounded_stone_is_captured_and_counted() {
        // Black surrounds the White stone at (1, 1).
        let game = play_all(&[
            at(0, 1),
            at(1, 1),
            at(1, 0),
            at(8, 8),
            at(1, 2),
            at(8, 7),
            at(2, 1),
        ]);

        assert_eq!(game.stone(usize::from(at(1, 1))), None);
        assert_eq!(game.captures(BLACK), 1);
    }

    #[test]
    fn suicide_and_occupied_points_are_refused() {
        // Black stones around the corner point (0, 0) leave White no liberty there.
        let mut game = play_all(&[at(0, 1), at(8, 8), at(1, 0)]);

        assert_eq!(game.place(at(0, 0)), Err(MoveError::Suicide));
        assert_eq!(game.place(at(0, 1)), Err(MoveError::Occupied));
        assert_eq!(game.place(PASS + 1), Err(MoveError::OffBoard));
    }

    #[test]
    fn ko_forbids_retaking_at_once_but_not_later() {
        // Black captures White's stone at (4, 4) by playing (4, 5); Black's new stone then
        // has (4, 4) as its only liberty, so White may not retake there at once.
        let mut game = play_all(&[
            at(3, 4),
            at(3, 5),
            at(5, 4),
            at(5, 5),
            at(4, 3),
            at(4, 6),
            at(8, 0),
            at(4, 4),
            at(4, 5),
        ]);
        assert_eq!(game.stone(usize::from(at(4, 4))), None);

        assert_eq!(game.place(at(4, 4)), Err(MoveError::Ko));
        game.place(at(8, 8)).expect("elsewhere");
        game.place(at(0, 8)).expect("elsewhere");
        game.place(at(4, 4))
            .expect("ko can be retaken after a move elsewhere");
    }

    #[test]
    fn area_scoring_counts_stones_and_surrounded_empty_points() {
        // Black walls off the left three columns; White holds the rest of the board.
        let mut game = Go::new();
        for row in 0..SIZE {
            game.place(at(row, 2)).expect("black wall");
            game.place(at(row, 3)).expect("white wall");
        }
        game.place(PASS).expect("pass");
        game.place(PASS).expect("pass");

        assert_eq!(game.areas(), [27, 54]);
        assert!((game.score() - (27.0 - 54.0 - KOMI)).abs() < f32::EPSILON);
        assert_eq!(game.leader(), WHITE);
        assert!(game.is_over());
        assert_eq!(game.place(at(0, 0)), Err(MoveError::GameOver));
        assert_eq!(game.terminal_score(), Some(-WIN_SCORE));
    }

    #[test]
    fn eyes_are_recognised_so_random_games_end() {
        let game = play_all(&[at(0, 1), at(8, 8), at(1, 0), at(8, 7), at(1, 1)]);
        // White to move: the corner is Black's eye, not White's.
        let mut black_to_move = game;
        black_to_move.place(PASS).expect("pass");

        assert!(black_to_move.is_own_eye(0));
        assert!(!game.is_own_eye(0));
        let mut rng = StdRng::seed_from_u64(1);
        let black_share = Go::new().playout(PASS, &mut rng);
        assert!((0.0..=1.0).contains(&black_share));
    }

    #[test]
    fn the_computer_wins_a_capturing_race() {
        // Black's row 1 and White's row 0 each have one liberty left: (0, 8) for White,
        // (1, 8) for Black. Whoever moves first captures and wins (Black's wall on row 5
        // and White's on row 2 split the rest), so Black must take at (0, 8).
        let row = |row: usize, columns: usize| -> u128 { ((1 << columns) - 1) << (row * SIZE) };
        let game = Go {
            stones: [row(1, 8) | row(5, 9), row(0, 8) | row(2, 9)],
            ..Go::new()
        };
        let mut rng = StdRng::seed_from_u64(2);

        assert_eq!(game.choose_move(8, 0.0, &mut rng), Some(at(0, 8)));

        let mut ahead = play_all(&[at(4, 4)]);
        ahead.place(PASS).expect("white passes");
        assert_eq!(ahead.choose_move(1, 0.0, &mut rng), Some(PASS));
    }

    #[test]
    fn sgf_records_moves_passes_names_and_the_result() {
        // Black takes the centre, then both pass and the game ends.
        let text = sgf(&[40, PASS, PASS], "A]B", "White");

        assert!(text.starts_with("(;FF[4]GM[1]"));
        assert!(text.contains("SZ[9]KM[7.5]"));
        assert!(text.contains("PB[A\\]B]PW[White]"), "{text}");
        // Black's lone stone owns the whole board: 81 - 7.5.
        assert!(text.contains("RE[B+73.5]"), "{text}");
        assert!(text.ends_with(";B[ee];W[];B[])"), "{text}");
    }
}
