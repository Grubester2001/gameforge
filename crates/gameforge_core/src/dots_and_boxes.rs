//! Dots and Boxes on boards of 3x3 to 8x8 boxes, with a chain-aware computer player.
//!
//! Lines are numbered: first the horizontal lines row by row (`width` per row, `height + 1`
//! rows), then the vertical lines row by row (`width + 1` per row, `height` rows). The
//! drawn lines are one bit each in a 192-bit set, so a position is a small `Copy` value.
//!
//! The computer cannot search every line (an 8x8 board has 144), so it plays a strategy
//! instead: take free boxes, otherwise draw a line that gives nothing away. Once every line
//! gives boxes away, the board falls apart into chains and loops, and the hard level solves
//! that endgame exactly, including declining the last boxes of a chain to keep control.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use rand::seq::IndexedRandom;
use rand::{Rng, RngExt};
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Fewest boxes along a side.
pub const MIN_SIZE: u8 = 3;
/// Most boxes along a side.
pub const MAX_SIZE: u8 = 8;
/// Strength levels read from the `depth` of [`DotsAndBoxes::ai_settings`].
const MEDIUM: u32 = 2;
const HARD: u32 = 3;
/// The hard level searches every order of the remaining safe lines once this few are left.
const SAFE_SEARCH_LIMIT: usize = 7;
/// The endgame solver gives up (and opens the smallest part) past this many parts.
const SOLVER_PART_LIMIT: usize = 16;

/// Why a board or a line was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The board size is outside 3 to 8 boxes.
    #[error("boards are {MIN_SIZE} to {MAX_SIZE} boxes a side, not {0}x{1}")]
    BadSize(u8, u8),
    /// The line number is past the last line.
    #[error("line {0} does not exist")]
    NoSuchLine(usize),
    /// The line is already drawn.
    #[error("line {0} is already drawn")]
    AlreadyDrawn(usize),
    /// Every box is claimed.
    #[error("the game is over")]
    GameOver,
}

/// A connected group of unclaimed boxes in the endgame, where every line gives boxes away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Part {
    boxes: u8,
    /// A loop has no open end: whoever takes it can decline its last four boxes.
    is_loop: bool,
    /// The line to draw to hand this part over.
    opening: usize,
}

/// A Dots and Boxes position. Player 0 moves first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DotsAndBoxes {
    width: u8,
    height: u8,
    lines: [u64; 3],
    owners: [u64; 2],
    to_move: u8,
}

impl DotsAndBoxes {
    /// An empty board `width` boxes wide and `height` boxes tall.
    ///
    /// # Errors
    ///
    /// [`MoveError::BadSize`] unless both sides are 3 to 8 boxes.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::dots_and_boxes::DotsAndBoxes;
    ///
    /// let game = DotsAndBoxes::new(3, 3)?;
    /// assert_eq!(game.line_count(), 24);
    /// # Ok::<(), gameforge_core::dots_and_boxes::MoveError>(())
    /// ```
    pub fn new(width: u8, height: u8) -> Result<Self, MoveError> {
        let sizes = MIN_SIZE..=MAX_SIZE;
        if !sizes.contains(&width) || !sizes.contains(&height) {
            return Err(MoveError::BadSize(width, height));
        }
        Ok(Self {
            width,
            height,
            lines: [0; 3],
            owners: [0; 2],
            to_move: 0,
        })
    }

    /// An empty square board of `size` x `size` boxes, with `size` clamped to 3 to 8.
    #[must_use]
    pub fn square(size: u8) -> Self {
        let size = size.clamp(MIN_SIZE, MAX_SIZE);
        Self {
            width: size,
            height: size,
            lines: [0; 3],
            owners: [0; 2],
            to_move: 0,
        }
    }

    /// Boxes along the top edge.
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width as usize
    }

    /// Boxes down the left edge.
    #[must_use]
    pub const fn height(&self) -> usize {
        self.height as usize
    }

    /// Number of horizontal lines; vertical lines are numbered after them.
    const fn horizontal_count(&self) -> usize {
        self.width() * (self.height() + 1)
    }

    /// Lines on the board.
    #[must_use]
    pub const fn line_count(&self) -> usize {
        self.horizontal_count() + (self.width() + 1) * self.height()
    }

    /// The horizontal line from dot (`x`, `y`) to dot (`x + 1`, `y`).
    #[must_use]
    pub const fn horizontal_line(&self, x: usize, y: usize) -> usize {
        y * self.width() + x
    }

    /// The vertical line from dot (`x`, `y`) to dot (`x`, `y + 1`).
    #[must_use]
    pub const fn vertical_line(&self, x: usize, y: usize) -> usize {
        self.horizontal_count() + y * (self.width() + 1) + x
    }

    /// The two dots a line joins, as `(x, y)` dot coordinates.
    #[must_use]
    pub const fn line_ends(&self, line: usize) -> [(usize, usize); 2] {
        if line < self.horizontal_count() {
            let (x, y) = (line % self.width(), line / self.width());
            [(x, y), (x + 1, y)]
        } else {
            let index = line - self.horizontal_count();
            let (x, y) = (index % (self.width() + 1), index / (self.width() + 1));
            [(x, y), (x, y + 1)]
        }
    }

    /// Whether `line` is drawn.
    #[must_use]
    pub const fn is_drawn(&self, line: usize) -> bool {
        self.lines[line / 64] & (1 << (line % 64)) != 0
    }

    /// The player who claimed box (`x`, `y`), if anyone.
    #[must_use]
    pub fn owner(&self, x: usize, y: usize) -> Option<u8> {
        let mask = 1u64 << (y * self.width() + x);
        (0..2).find(|&player| self.owners[usize::from(player)] & mask != 0)
    }

    /// Boxes claimed by each player.
    #[must_use]
    pub fn scores(&self) -> [u32; 2] {
        self.owners.map(u64::count_ones)
    }

    /// The player (0 or 1) whose turn it is.
    #[must_use]
    pub const fn to_move(&self) -> u8 {
        self.to_move
    }

    /// Whether every box is claimed.
    #[must_use]
    pub fn is_over(&self) -> bool {
        let [first, second] = self.scores();
        (first + second) as usize == self.width() * self.height()
    }

    /// The player with more boxes once the game is over; `None` before then or on a tie.
    #[must_use]
    pub fn winner(&self) -> Option<u8> {
        let [first, second] = self.scores();
        if !self.is_over() || first == second {
            None
        } else {
            Some(u8::from(second > first))
        }
    }

    /// Draw `line` for the player to move. Completing a box claims it and the player
    /// moves again; otherwise the turn passes.
    ///
    /// # Returns
    ///
    /// How many boxes the line completed (0, 1 or 2).
    ///
    /// # Errors
    ///
    /// [`MoveError`] if the game is over, the line does not exist or it is drawn.
    pub fn draw(&mut self, line: usize) -> Result<u8, MoveError> {
        if self.is_over() {
            return Err(MoveError::GameOver);
        }
        if line >= self.line_count() {
            return Err(MoveError::NoSuchLine(line));
        }
        if self.is_drawn(line) {
            return Err(MoveError::AlreadyDrawn(line));
        }
        self.lines[line / 64] |= 1 << (line % 64);
        let mut completed = 0;
        for square in self.line_boxes(line).into_iter().flatten() {
            if self.sides(square) == 4 {
                self.owners[usize::from(self.to_move)] |= 1 << square;
                completed += 1;
            }
        }
        if completed == 0 {
            self.to_move = 1 - self.to_move;
        }
        Ok(completed)
    }

    /// The four lines around box number `square` (`y * width + x`): top, bottom, left,
    /// right.
    const fn box_lines(&self, square: usize) -> [usize; 4] {
        let (x, y) = (square % self.width(), square / self.width());
        [
            self.horizontal_line(x, y),
            self.horizontal_line(x, y + 1),
            self.vertical_line(x, y),
            self.vertical_line(x + 1, y),
        ]
    }

    /// The boxes on either side of `line`; edge lines have only one.
    const fn line_boxes(&self, line: usize) -> [Option<usize>; 2] {
        let width = self.width();
        if line < self.horizontal_count() {
            let (x, y) = (line % width, line / width);
            let above = if y > 0 {
                Some((y - 1) * width + x)
            } else {
                None
            };
            let below = if y < self.height() {
                Some(y * width + x)
            } else {
                None
            };
            [above, below]
        } else {
            let index = line - self.horizontal_count();
            let (x, y) = (index % (width + 1), index / (width + 1));
            let left = if x > 0 { Some(y * width + x - 1) } else { None };
            let right = if x < width { Some(y * width + x) } else { None };
            [left, right]
        }
    }

    /// Drawn sides of box number `square`.
    fn sides(&self, square: usize) -> usize {
        self.box_lines(square)
            .into_iter()
            .filter(|&line| self.is_drawn(line))
            .count()
    }

    /// Undrawn lines, in order.
    fn open_lines(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.line_count()).filter(|&line| !self.is_drawn(line))
    }

    /// Whether drawing `line` completes a box.
    fn completes_box(&self, line: usize) -> bool {
        self.line_boxes(line)
            .into_iter()
            .flatten()
            .any(|square| self.sides(square) == 3)
    }

    /// Whether drawing `line` gives nothing away: neither neighboring box gets a third side.
    fn is_safe(&self, line: usize) -> bool {
        self.line_boxes(line)
            .into_iter()
            .flatten()
            .all(|square| self.sides(square) < 2)
    }

    fn safe_lines(&self) -> Vec<usize> {
        self.open_lines()
            .filter(|&line| self.is_safe(line))
            .collect()
    }

    fn capture_line(&self) -> Option<usize> {
        self.open_lines().find(|&line| self.completes_box(line))
    }

    /// The position after drawing every line that completes a box, as the player taking
    /// them would; the second value is how many boxes that took.
    fn after_captures(mut self) -> (Self, u32) {
        let mut taken = 0;
        while let Some(line) = self.capture_line() {
            // `capture_line` only returns open lines, so the draw succeeds.
            taken += self.draw(line).map_or(0, u32::from);
        }
        (self, taken)
    }

    /// The unclaimed boxes split into connected parts, joined through undrawn lines.
    /// Meant for the endgame, when no line is safe and nothing can be captured.
    fn parts(&self) -> Vec<Part> {
        let box_count = self.width() * self.height();
        let claimed = self.owners[0] | self.owners[1];
        let mut seen = claimed;
        let mut parts = Vec::new();
        let mut stack = Vec::with_capacity(box_count);
        for first in 0..box_count {
            if seen & (1 << first) != 0 {
                continue;
            }
            seen |= 1 << first;
            stack.push(first);
            let mut size = 0usize;
            // An undrawn line on the board's edge is an open end. Chains are opened from
            // an end, so the taker cannot split them; loops (no end) from any inner line.
            let mut edge_line = None;
            let mut inner_line = None;
            while let Some(square) = stack.pop() {
                size += 1;
                for line in self.box_lines(square) {
                    if self.is_drawn(line) {
                        continue;
                    }
                    if let [Some(a), Some(b)] = self.line_boxes(line) {
                        let other = if a == square { b } else { a };
                        if seen & (1 << other) == 0 {
                            seen |= 1 << other;
                            stack.push(other);
                        }
                        inner_line.get_or_insert(line);
                    } else {
                        edge_line = Some(line);
                    }
                }
            }
            let Some(opening) = edge_line.or(inner_line) else {
                // A box with every side drawn is claimed, so this cannot happen.
                continue;
            };
            let mut part = Part {
                boxes: u8::try_from(size).unwrap_or(u8::MAX),
                is_loop: edge_line.is_none(),
                opening,
            };
            if part.boxes == 2 {
                // A two-box chain is opened in the middle, so it cannot be declined.
                part.opening = self.middle_line(first).unwrap_or(part.opening);
            }
            parts.push(part);
        }
        parts
    }

    /// The undrawn line between box `square` and an unclaimed neighbor, if any.
    fn middle_line(&self, square: usize) -> Option<usize> {
        self.box_lines(square)
            .into_iter()
            .find(|&line| !self.is_drawn(line) && self.line_boxes(line).iter().all(Option::is_some))
    }

    /// The line that declines the last two boxes of a chain: drawn instead of taking
    /// them, it hands both over and leaves the opponent to open the next part.
    ///
    /// Exists when exactly one box `a` can be taken, its open side leads to box `b` with
    /// two open sides, and `b`'s other open side ends the chain.
    fn double_deal_line(&self) -> Option<usize> {
        let mut takeable = self.open_lines().filter(|&line| self.completes_box(line));
        let shared = takeable.next()?;
        if takeable.next().is_some() {
            return None;
        }
        let [first, second] = self.line_boxes(shared);
        let (a, b) = (first?, second?);
        let b = if self.sides(a) == 3 && self.sides(b) == 2 {
            b
        } else if self.sides(b) == 3 && self.sides(a) == 2 {
            a
        } else {
            return None;
        };
        let other = self
            .box_lines(b)
            .into_iter()
            .find(|&line| line != shared && !self.is_drawn(line))?;
        let ends_chain = self
            .line_boxes(other)
            .into_iter()
            .flatten()
            .all(|square| square == b || self.sides(square) < 2);
        ends_chain.then_some(other)
    }

    /// Net boxes for the player who must open a part, with every part played perfectly.
    ///
    /// The taker of a chain of three or more may decline its last two boxes (four for a
    /// loop) to make the opener open the next part as well. `parts` is sorted.
    fn opener_value(parts: &[(u8, bool)], memo: &mut HashMap<Vec<(u8, bool)>, i32>) -> i32 {
        if parts.is_empty() {
            return 0;
        }
        if let Some(&value) = memo.get(parts) {
            return value;
        }
        let mut best = i32::MIN;
        for (index, &(boxes, is_loop)) in parts.iter().enumerate() {
            if index > 0 && parts[index - 1] == parts[index] {
                continue;
            }
            let mut rest = parts.to_vec();
            rest.remove(index);
            best = best.max(-Self::taker_value(boxes, is_loop, &rest, memo));
        }
        memo.insert(parts.to_vec(), best);
        best
    }

    /// Net boxes for the player handed a part of `boxes`, with `rest` still to come.
    fn taker_value(
        boxes: u8,
        is_loop: bool,
        rest: &[(u8, bool)],
        memo: &mut HashMap<Vec<(u8, bool)>, i32>,
    ) -> i32 {
        let rest_value = Self::opener_value(rest, memo);
        let boxes = i32::from(boxes);
        let take_all = boxes + rest_value;
        let declined = match (is_loop, boxes) {
            (true, _) => boxes - 8 - rest_value,
            (false, 3..) => boxes - 4 - rest_value,
            (false, _) => i32::MIN,
        };
        take_all.max(declined)
    }

    /// Sorted (size, loop) pairs for the solver; `None` when there are too many to solve.
    fn solver_key(parts: &[Part]) -> Option<Vec<(u8, bool)>> {
        (parts.len() <= SOLVER_PART_LIMIT).then(|| {
            let mut key: Vec<(u8, bool)> = parts.iter().map(|p| (p.boxes, p.is_loop)).collect();
            key.sort_unstable();
            key
        })
    }

    /// The endgame value for the side to move in a position with no safe line and no
    /// capture; `None` if the solver would take too long.
    fn endgame_value(&self, memo: &mut HashMap<Vec<(u8, bool)>, i32>) -> Option<i32> {
        Self::solver_key(&self.parts()).map(|key| Self::opener_value(&key, memo))
    }

    /// The part to hand over in the endgame: the best one for the hard level, the
    /// smallest otherwise.
    fn opening_line(&self, level: u32, memo: &mut HashMap<Vec<(u8, bool)>, i32>) -> Option<usize> {
        let parts = self.parts();
        let smallest = parts
            .iter()
            .min_by_key(|part| (part.boxes, part.is_loop))
            .map(|part| part.opening);
        if level < HARD {
            return smallest;
        }
        let Some(key) = Self::solver_key(&parts) else {
            return smallest;
        };
        parts
            .iter()
            .max_by_key(|part| {
                let mut rest = key.clone();
                if let Some(index) = rest.iter().position(|&p| p == (part.boxes, part.is_loop)) {
                    rest.remove(index);
                }
                -Self::taker_value(part.boxes, part.is_loop, &rest, memo)
            })
            .map(|part| part.opening)
    }

    /// Value of the position for the side to move, playing only safe lines until none
    /// are left and then solving the endgame. Only called with no capture available.
    fn safe_phase_value(&self, memo: &mut HashMap<Vec<(u8, bool)>, i32>) -> Option<i32> {
        let safe = self.safe_lines();
        if safe.is_empty() {
            return self.endgame_value(memo);
        }
        safe.into_iter()
            .map(|line| self.play(line).safe_phase_value(memo).map(|value| -value))
            .try_fold(i32::MIN, |best, value| value.map(|value| best.max(value)))
    }

    /// The hard level's choice when something can be captured: take it, unless declining
    /// the last two boxes of a chain keeps control of a more valuable endgame.
    fn capture_or_decline(
        &self,
        capture: usize,
        memo: &mut HashMap<Vec<(u8, bool)>, i32>,
    ) -> usize {
        let Some(decline) = self.double_deal_line() else {
            return capture;
        };
        let (after, _) = self.after_captures();
        if after.is_over() || after.capture_line().is_some() || !after.safe_lines().is_empty() {
            return capture;
        }
        // Taking both boxes: +2, then we open (value V). Declining: we give 2 and the
        // opponent opens (value -V). Decline when -2 - V beats 2 + V.
        match after.endgame_value(memo) {
            Some(value) if value < -2 => decline,
            _ => capture,
        }
    }

    /// The strategy behind [`SearchGame::choose_move`].
    fn strategy<R: Rng + ?Sized>(&self, level: u32, rng: &mut R) -> Option<usize> {
        let mut memo = HashMap::new();
        if let Some(capture) = self.capture_line() {
            return Some(if level >= HARD {
                self.capture_or_decline(capture, &mut memo)
            } else {
                capture
            });
        }
        let safe = self.safe_lines();
        if level >= HARD && !safe.is_empty() && safe.len() <= SAFE_SEARCH_LIMIT {
            let scored: Option<Vec<(usize, i32)>> = safe
                .iter()
                .map(|&line| {
                    let value = self.play(line).safe_phase_value(&mut memo)?;
                    Some((line, -value))
                })
                .collect();
            if let Some(scored) = scored {
                let best = scored.iter().map(|&(_, value)| value).max()?;
                let tied: Vec<usize> = scored
                    .into_iter()
                    .filter(|&(_, value)| value == best)
                    .map(|(line, _)| line)
                    .collect();
                return tied.choose(rng).copied();
            }
        }
        if let Some(&line) = safe.choose(rng) {
            return Some(line);
        }
        if level >= MEDIUM {
            return self.opening_line(level, &mut memo);
        }
        let open: Vec<usize> = self.open_lines().collect();
        open.choose(rng).copied()
    }
}

impl SearchGame for DotsAndBoxes {
    type Move = usize;

    /// Strength level (read as `depth`) and random-move chance for `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (1, 0.25),
            Difficulty::Medium => (MEDIUM, 0.0),
            Difficulty::Hard => (HARD, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<usize> {
        if self.is_over() {
            return Vec::new();
        }
        self.open_lines().collect()
    }

    fn play(&self, line: usize) -> Self {
        let mut next = *self;
        // Only legal lines are played.
        let _ = next.draw(line);
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move
    }

    fn terminal_score(&self) -> Option<i32> {
        self.is_over().then(|| match self.winner() {
            Some(player) if player == self.to_move => WIN_SCORE,
            Some(_) => -WIN_SCORE,
            None => 0,
        })
    }

    fn evaluate(&self) -> i32 {
        let scores = self.scores().map(|score| i32::try_from(score).unwrap_or(0));
        let mover = usize::from(self.to_move);
        scores[mover] - scores[1 - mover]
    }

    /// Plays the strategy described in the module docs; `depth` is the strength level
    /// from [`DotsAndBoxes::ai_settings`].
    fn choose_move<R: Rng + ?Sized>(
        &self,
        depth: u32,
        random_chance: f64,
        rng: &mut R,
    ) -> Option<usize> {
        if self.is_over() {
            return None;
        }
        if random_chance > 0.0 && rng.random_bool(random_chance.clamp(0.0, 1.0)) {
            let open: Vec<usize> = self.open_lines().collect();
            return open.choose(rng).copied();
        }
        self.strategy(depth, rng)
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn board(width: u8, height: u8, lines: &[usize]) -> DotsAndBoxes {
        let mut game = DotsAndBoxes::new(width, height).expect("valid size");
        for &line in lines {
            game.draw(line).expect("legal line");
        }
        game
    }

    /// Draw every line of `game` except `keep`, ignoring whose turn it is.
    fn all_but(mut game: DotsAndBoxes, keep: &[usize]) -> DotsAndBoxes {
        for line in 0..game.line_count() {
            if !keep.contains(&line) {
                game.lines[line / 64] |= 1 << (line % 64);
            }
        }
        game
    }

    #[test]
    fn sizes_and_line_numbers() {
        assert_eq!(DotsAndBoxes::new(2, 3), Err(MoveError::BadSize(2, 3)));
        assert_eq!(DotsAndBoxes::new(3, 9), Err(MoveError::BadSize(3, 9)));
        let game = DotsAndBoxes::new(8, 8).expect("valid");
        assert_eq!(game.line_count(), 144);
        let game = DotsAndBoxes::new(4, 3).expect("valid");
        assert_eq!(game.line_count(), 4 * 4 + 5 * 3);
        assert_eq!(
            DotsAndBoxes::square(1),
            DotsAndBoxes::new(3, 3).expect("valid")
        );
        assert_eq!(DotsAndBoxes::square(9).width(), 8);
        assert_eq!(game.line_ends(game.horizontal_line(1, 2)), [(1, 2), (2, 2)]);
        assert_eq!(game.line_ends(game.vertical_line(4, 2)), [(4, 2), (4, 3)]);
        assert_eq!(game.line_boxes(game.vertical_line(4, 2)), [Some(11), None]);
    }

    #[test]
    fn completing_a_box_claims_it_and_moves_again() {
        let probe = DotsAndBoxes::new(3, 3).expect("valid");
        let top = probe.horizontal_line(0, 0);
        let bottom = probe.horizontal_line(0, 1);
        let left = probe.vertical_line(0, 0);
        let right = probe.vertical_line(1, 0);
        let mut game = board(3, 3, &[top, bottom, left]);
        assert_eq!(game.to_move(), 1);

        assert_eq!(game.draw(right), Ok(1));

        assert_eq!(game.owner(0, 0), Some(1));
        assert_eq!(game.to_move(), 1, "a completed box earns another line");
        assert_eq!(game.scores(), [0, 1]);
        assert_eq!(game.draw(right), Err(MoveError::AlreadyDrawn(right)));
        assert_eq!(game.draw(99), Err(MoveError::NoSuchLine(99)));
    }

    #[test]
    fn one_line_can_complete_two_boxes() {
        let probe = DotsAndBoxes::new(3, 3).expect("valid");
        let shared = probe.vertical_line(1, 0);
        let mut game = all_but(probe, &[shared]);

        assert_eq!(game.draw(shared), Ok(2));
        assert_eq!(game.scores(), [2, 0]);
    }

    #[test]
    fn a_full_game_ends_with_every_box_claimed() {
        let mut rng = StdRng::seed_from_u64(5);
        let mut game = DotsAndBoxes::new(4, 4).expect("valid");
        while let Some(line) = game.choose_move(MEDIUM, 0.2, &mut rng) {
            game.draw(line).expect("strategy picks open lines");
        }
        assert!(game.is_over());
        assert_eq!(game.scores().iter().sum::<u32>(), 16);
        assert_eq!(game.draw(0), Err(MoveError::GameOver));
    }

    #[test]
    fn takes_a_free_box_and_avoids_giving_one() {
        let probe = DotsAndBoxes::new(3, 3).expect("valid");
        let top = probe.horizontal_line(1, 1);
        let bottom = probe.horizontal_line(1, 2);
        let left = probe.vertical_line(1, 1);
        let right = probe.vertical_line(2, 1);
        let mut rng = StdRng::seed_from_u64(1);

        let three_sides = board(3, 3, &[top, bottom, left]);
        let two_sides = board(3, 3, &[top, bottom]);

        for level in [1, MEDIUM, HARD] {
            assert_eq!(three_sides.choose_move(level, 0.0, &mut rng), Some(right));
            let line = two_sides.choose_move(level, 0.0, &mut rng).expect("a line");
            assert!(line != left && line != right, "gave the center box away");
        }
    }

    #[test]
    fn hands_over_the_smallest_part_in_the_endgame() {
        // 3x3: the top row is a 3-box chain open at both ends, the middle row a 3-box
        // chain, and the bottom-left box a single box (the rest are taken).
        let probe = DotsAndBoxes::new(3, 3).expect("valid");
        let mut keep = vec![
            probe.vertical_line(0, 0),
            probe.vertical_line(1, 0),
            probe.vertical_line(2, 0),
            probe.vertical_line(3, 0),
            probe.vertical_line(0, 1),
            probe.vertical_line(1, 1),
            probe.vertical_line(2, 1),
            probe.vertical_line(3, 1),
            probe.vertical_line(0, 2),
            probe.horizontal_line(0, 3),
        ];
        keep.sort_unstable();
        let mut game = all_but(probe, &keep);
        game.owners[0] = 0b110 << 6; // boxes 7 and 8 claimed
        let mut rng = StdRng::seed_from_u64(1);
        assert_eq!(game.safe_lines(), Vec::<usize>::new());
        assert_eq!(game.capture_line(), None);

        let mut parts: Vec<(u8, bool)> =
            game.parts().iter().map(|p| (p.boxes, p.is_loop)).collect();
        parts.sort_unstable();
        assert_eq!(parts, [(1, false), (3, false), (3, false)]);

        let line = game.choose_move(MEDIUM, 0.0, &mut rng).expect("a line");
        assert!(
            game.line_boxes(line).contains(&Some(6)),
            "opened the single box"
        );
        // The solver agrees: opening the single box nets +1, opening a 3-chain -5.
        let line = game.choose_move(HARD, 0.0, &mut rng).expect("a line");
        assert!(game.line_boxes(line).contains(&Some(6)));
    }

    #[test]
    fn solver_values_simple_endgames() {
        let mut memo = HashMap::new();
        // One chain: the opener gives it all away.
        assert_eq!(DotsAndBoxes::opener_value(&[(3, false)], &mut memo), -3);
        // Two 3-chains: the taker of the first declines 2, keeping control:
        // taker nets 3 - 4 + 3 = 2, or takes all and opens the other: 3 - 3 = 0.
        assert_eq!(
            DotsAndBoxes::opener_value(&[(3, false), (3, false)], &mut memo),
            -2
        );
        // Two single boxes: each player gets one.
        assert_eq!(
            DotsAndBoxes::opener_value(&[(1, false), (1, false)], &mut memo),
            0
        );
    }

    #[test]
    fn declines_the_last_two_boxes_to_keep_control() {
        // 3x3: the left column was a 3-chain handed over, and its first box is taken. The
        // other six boxes form one chain, so the taker should decline the last two boxes.
        let probe = DotsAndBoxes::new(3, 3).expect("valid");
        // Left column boxes 0, 3, 6; box 0 taken. Box 3 has three sides, box 6 two.
        // The other six boxes form a chain through the right two columns.
        let keep = [
            probe.horizontal_line(0, 2), // between boxes 3 and 6
            probe.horizontal_line(0, 3), // bottom edge of box 6
            probe.horizontal_line(1, 0), // top edge of box 1 (chain end)
            probe.vertical_line(2, 0),   // box 1 - box 2
            probe.horizontal_line(2, 1), // box 2 - box 5
            probe.vertical_line(2, 1),   // box 5 - box 4
            probe.horizontal_line(1, 2), // box 4 - box 7
            probe.vertical_line(2, 2),   // box 7 - box 8
            probe.vertical_line(3, 2),   // right edge of box 8 (chain end)
        ];
        let mut game = all_but(probe, &keep);
        game.owners[0] = 1; // box 0
        let mut rng = StdRng::seed_from_u64(1);

        assert_eq!(game.capture_line(), Some(probe.horizontal_line(0, 2)));
        assert_eq!(game.double_deal_line(), Some(probe.horizontal_line(0, 3)));
        assert_eq!(
            game.choose_move(HARD, 0.0, &mut rng),
            Some(probe.horizontal_line(0, 3)),
            "declining 2 boxes wins the 6-chain"
        );
        assert_eq!(
            game.choose_move(MEDIUM, 0.0, &mut rng),
            Some(probe.horizontal_line(0, 2))
        );
    }
}
