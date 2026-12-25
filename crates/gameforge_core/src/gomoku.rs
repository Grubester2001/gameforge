//! Gomoku (free-style five in a row) on a 15 x 15 board, with incremental line scoring for
//! the alpha-beta search.
//!
//! Every run of five points along a row, column or diagonal is a *window*. The position
//! keeps how many stones each player has in every window, so placing a stone updates only
//! the (at most 20) windows through its point. A window holding stones of one player only
//! is worth more the fuller it is; the position's score is the sum over all windows.

use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Points along each side of the board.
pub const SIZE: usize = 15;

/// Points on the board.
pub const POINTS: usize = SIZE * SIZE;

/// Stones in a row that win.
pub const RUN: usize = 5;

/// Five-point windows: 11 per line along each of the 15 rows and 15 columns, and 121 in
/// each diagonal direction.
const WINDOW_COUNT: usize = 2 * SIZE * (SIZE - RUN + 1) + 2 * (SIZE - RUN + 1).pow(2);

/// Most windows through one point: five in each of the four directions.
const WINDOWS_PER_POINT: usize = 4 * RUN;

/// How many points the search looks at from each position.
const SEARCH_WIDTH: usize = 12;

/// A window's worth by how many stones it holds, when they all belong to one player.
const WINDOW_VALUE: [i32; RUN + 1] = [0, 1, 12, 150, 2_500, 100_000];

/// Every window's points, and the windows through each point.
struct Windows {
    points: [[u8; RUN]; WINDOW_COUNT],
    /// The windows through each point; only the first `through_count` entries are used.
    through: [[u16; WINDOWS_PER_POINT]; POINTS],
    through_count: [u8; POINTS],
}

/// Built at compile time. `const` code may only use `while` loops, and `as` casts are
/// exact here: points fit in a `u8` (225), windows in a `u16` (572), and coordinates
/// stay on the board, between 0 and 14.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
const WINDOWS: Windows = {
    let mut windows = Windows {
        points: [[0; RUN]; WINDOW_COUNT],
        through: [[0; WINDOWS_PER_POINT]; POINTS],
        through_count: [0; POINTS],
    };
    // (column step, row step): right, down, down-right and down-left.
    let directions: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (-1, 1)];
    let last = (SIZE - 1) as isize;
    let mut count = 0;
    let mut direction = 0;
    while direction < 4 {
        let (step_x, step_y) = directions[direction];
        let mut start = 0;
        while start < POINTS {
            let (x, y) = ((start % SIZE) as isize, (start / SIZE) as isize);
            let (end_x, end_y) = (x + step_x * 4, y + step_y * 4);
            if end_x >= 0 && end_x <= last && end_y <= last {
                let mut offset = 0;
                while offset < RUN {
                    let point = (y + step_y * offset as isize) as usize * SIZE
                        + (x + step_x * offset as isize) as usize;
                    windows.points[count][offset] = point as u8;
                    let used = windows.through_count[point] as usize;
                    windows.through[point][used] = count as u16;
                    windows.through_count[point] += 1;
                    offset += 1;
                }
                count += 1;
            }
            start += 1;
        }
        direction += 1;
    }
    windows
};

/// What a window adds to player 0's score, given each player's stones in it.
const fn window_value(stones: [u8; 2]) -> i32 {
    match stones {
        [0, theirs] => -WINDOW_VALUE[theirs as usize],
        [ours, 0] => WINDOW_VALUE[ours as usize],
        [_, _] => 0,
    }
}

/// A position of Gomoku. Black (player 0) moves first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gomoku {
    /// The player whose stone is on each point (`row * SIZE + column`).
    #[serde(with = "BigArray")]
    stones: [Option<u8>; POINTS],
    /// Each player's stones in every window.
    #[serde(with = "BigArray")]
    windows: [[u8; 2]; WINDOW_COUNT],
    /// The sum of every window's value: player 0's lines minus player 1's.
    score: i32,
    /// How many windows each player has four stones in, with the fifth point empty.
    fours: [u16; 2],
    placed: u8,
    to_move: u8,
    winner: Option<u8>,
}

impl Default for Gomoku {
    fn default() -> Self {
        Self::new()
    }
}

impl Gomoku {
    /// The empty board, Black to move.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::ai::SearchGame;
    /// use gameforge_core::gomoku::{Gomoku, POINTS};
    ///
    /// let game = Gomoku::new();
    /// assert_eq!(game.legal_moves().len(), POINTS);
    /// ```
    #[must_use]
    pub const fn new() -> Self {
        Self {
            stones: [None; POINTS],
            windows: [[0; 2]; WINDOW_COUNT],
            score: 0,
            fours: [0; 2],
            placed: 0,
            to_move: 0,
            winner: None,
        }
    }

    /// The player whose stone is on `point`.
    #[must_use]
    pub const fn stone(&self, point: usize) -> Option<u8> {
        self.stones[point]
    }

    /// The player to move.
    #[must_use]
    pub const fn to_move(&self) -> u8 {
        self.to_move
    }

    /// The player who made five in a row.
    #[must_use]
    pub const fn winner(&self) -> Option<u8> {
        self.winner
    }

    /// Whether the game is over: someone has five, or the board is full.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        self.winner.is_some() || self.placed as usize == POINTS
    }

    /// The points of every complete run of five, for highlighting; empty without a winner.
    #[must_use]
    pub fn winning_points(&self) -> Vec<u8> {
        let mut points: Vec<u8> = WINDOWS
            .points
            .iter()
            .zip(&self.windows)
            .filter(|(_, stones)| stones.contains(&5))
            .flat_map(|(points, _)| points.iter().copied())
            .collect();
        points.sort_unstable();
        points.dedup();
        points
    }

    /// How many different empty points would complete one of `player`'s fours.
    fn completion_points(&self, player: usize) -> u32 {
        let mut points = [0u128; 2];
        let fours = WINDOWS
            .points
            .iter()
            .zip(&self.windows)
            .filter(|(_, stones)| stones[player] == 4 && stones[1 - player] == 0);
        for (window, _) in fours {
            if let Some(&empty) = window
                .iter()
                .find(|&&point| self.stones[usize::from(point)].is_none())
            {
                points[usize::from(empty / 128)] |= 1 << (empty % 128);
            }
        }
        points.iter().map(|half| half.count_ones()).sum()
    }

    /// The windows through `point`.
    fn windows_through(point: usize) -> &'static [u16] {
        &WINDOWS.through[point][..usize::from(WINDOWS.through_count[point])]
    }

    /// How much a stone of the side to move on `point` raises its lines and breaks the
    /// opponent's.
    fn gain(&self, point: usize) -> i32 {
        let me = usize::from(self.to_move);
        let total: i32 = Self::windows_through(point)
            .iter()
            .map(|&window| {
                let before = self.windows[usize::from(window)];
                let mut after = before;
                after[me] += 1;
                window_value(after) - window_value(before)
            })
            .sum();
        if me == 0 { total } else { -total }
    }

    /// Empty points within two steps of a stone, where play is worth searching.
    fn neighborhood(&self) -> Vec<u8> {
        let mut near = [false; POINTS];
        for point in (0..POINTS).filter(|&point| self.stones[point].is_some()) {
            let (x, y) = (point % SIZE, point / SIZE);
            for ny in y.saturating_sub(2)..=(y + 2).min(SIZE - 1) {
                for nx in x.saturating_sub(2)..=(x + 2).min(SIZE - 1) {
                    near[ny * SIZE + nx] = true;
                }
            }
        }
        (0..POINTS)
            .filter(|&point| near[point] && self.stones[point].is_none())
            // Points fit in a `u8` (there are 225).
            .filter_map(|point| u8::try_from(point).ok())
            .collect()
    }
}

impl SearchGame for Gomoku {
    type Move = u8;

    /// Search depth and random-move chance for a computer at `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (1, 0.3),
            Difficulty::Medium => (3, 0.05),
            Difficulty::Hard => (7, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<u8> {
        if self.is_over() {
            return Vec::new();
        }
        (0..POINTS)
            .filter(|&point| self.stones[point].is_none())
            .filter_map(|point| u8::try_from(point).ok())
            .collect()
    }

    /// The most promising points near the stones, best first; the center on an empty
    /// board.
    fn search_moves(&self) -> Vec<u8> {
        if self.is_over() {
            return Vec::new();
        }
        if self.placed == 0 {
            // The center point, 112, fits in a `u8`.
            return vec![u8::try_from(POINTS / 2).unwrap_or_default()];
        }
        let mut scored: Vec<(i32, u8)> = self
            .neighborhood()
            .into_iter()
            .map(|point| (self.gain(usize::from(point)), point))
            .collect();
        // `Reverse` sorts the biggest gain first.
        scored.sort_unstable_by_key(|&(gain, point)| (std::cmp::Reverse(gain), point));
        scored
            .into_iter()
            .take(SEARCH_WIDTH)
            .map(|(_, point)| point)
            .collect()
    }

    fn play(&self, point: u8) -> Self {
        let mut next = self.clone();
        let point = usize::from(point);
        let me = usize::from(self.to_move);
        next.stones[point] = Some(self.to_move);
        for &window in Self::windows_through(point) {
            let stones = &mut next.windows[usize::from(window)];
            let before = *stones;
            stones[me] += 1;
            next.score += window_value(*stones) - window_value(before);
            // A four is made by a fourth stone in an open window, or broken by a stone in
            // the empty point of the opponent's.
            match before {
                [3, 0] | [0, 3] => next.fours[me] += 1,
                [4, 0] | [0, 4] if before[me] == 0 => next.fours[1 - me] -= 1,
                // The mover's own four completed: the game is won.
                [_, _] => {}
            }
            if usize::from(stones[me]) == RUN {
                next.winner = Some(self.to_move);
            }
        }
        next.placed += 1;
        next.to_move = 1 - self.to_move;
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move
    }

    fn terminal_score(&self) -> Option<i32> {
        if self.winner.is_some() {
            // Only the player who just moved can have made five.
            Some(-WIN_SCORE)
        } else if usize::from(self.placed) == POINTS {
            Some(0)
        } else {
            None
        }
    }

    /// The lines each side has, with the threats that decide the game at once: the side
    /// to move completes any four, and cannot block two fours that need different points.
    fn evaluate(&self) -> i32 {
        let me = usize::from(self.to_move);
        if self.fours[me] > 0 {
            return WIN_SCORE / 2;
        }
        if self.fours[1 - me] > 1 && self.completion_points(1 - me) > 1 {
            return -WIN_SCORE / 2;
        }
        if me == 0 { self.score } else { -self.score }
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    fn at(column: usize, row: usize) -> u8 {
        u8::try_from(row * SIZE + column).expect("on the board")
    }

    fn play_all(points: &[u8]) -> Gomoku {
        points
            .iter()
            .fold(Gomoku::new(), |game, &point| game.play(point))
    }

    #[test]
    fn every_point_has_the_windows_through_it() {
        assert_eq!(WINDOW_COUNT, 572);
        // A corner is in one window each way except the diagonal running off the board.
        assert_eq!(Gomoku::windows_through(0).len(), 3);
        assert_eq!(Gomoku::windows_through(POINTS / 2).len(), WINDOWS_PER_POINT);
        let total: usize = (0..POINTS).map(|p| Gomoku::windows_through(p).len()).sum();
        assert_eq!(total, WINDOW_COUNT * RUN);
    }

    #[test]
    fn five_in_a_row_wins_on_any_line() {
        // Black plays a diagonal while White plays along the top edge.
        let mut moves = Vec::new();
        for step in 0..5 {
            moves.push(at(3 + step, 3 + step));
            if step < 4 {
                moves.push(at(10 + step % 4, 0));
            }
        }
        let game = play_all(&moves);

        assert_eq!(game.winner(), Some(0));
        assert_eq!(game.terminal_score(), Some(-WIN_SCORE));
        assert_eq!(game.legal_moves(), []);
        assert_eq!(game.winning_points().len(), 5);
    }

    #[test]
    fn the_running_score_matches_a_fresh_count() {
        let mut rng = StdRng::seed_from_u64(9);
        let mut game = Gomoku::new();
        for _ in 0..40 {
            let moves = game.legal_moves();
            if moves.is_empty() {
                break;
            }
            game = game.play(moves[rand::RngExt::random_range(&mut rng, 0..moves.len())]);
        }
        let fresh: i32 = WINDOWS
            .points
            .iter()
            .map(|points| {
                let mut stones = [0; 2];
                for &point in points {
                    if let Some(owner) = game.stone(usize::from(point)) {
                        stones[usize::from(owner)] += 1;
                    }
                }
                window_value(stones)
            })
            .sum();
        assert_eq!(game.score, fresh);
        for player in 0..2 {
            let fours = game
                .windows
                .iter()
                .filter(|stones| stones[player] == 4 && stones[1 - player] == 0)
                .count();
            assert_eq!(usize::from(game.fours[player]), fours);
        }
    }

    #[test]
    fn the_search_completes_five_and_blocks_four() {
        // Black has four in a row open at both ends; it should win at once.
        let black_four = play_all(&[
            at(5, 7),
            at(5, 8),
            at(6, 7),
            at(6, 8),
            at(7, 7),
            at(7, 8),
            at(8, 7),
            at(0, 0),
        ]);
        let mut rng = StdRng::seed_from_u64(1);
        let win = black_four.choose_move(3, 0.0, &mut rng).expect("a move");
        assert!([at(4, 7), at(9, 7)].contains(&win));

        // White to move against Black's closed four must take the open end.
        let closed = play_all(&[at(1, 7), at(0, 7), at(2, 7), at(9, 9), at(3, 7), at(10, 10)])
            .play(at(4, 7));
        let block = closed.choose_move(3, 0.0, &mut rng).expect("a move");
        assert_eq!(block, at(5, 7));
    }

    #[test]
    fn the_first_move_takes_the_center_and_search_stays_near_the_stones() {
        let game = Gomoku::new();
        assert_eq!(game.search_moves(), [at(7, 7)]);

        let after = game.play(at(7, 7));
        let near = after.search_moves();
        assert_eq!(near.len(), SEARCH_WIDTH);
        assert!(near.iter().all(|&point| {
            let (x, y) = (usize::from(point) % SIZE, usize::from(point) / SIZE);
            x.abs_diff(7) <= 2 && y.abs_diff(7) <= 2
        }));
    }
}
