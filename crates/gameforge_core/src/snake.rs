//! Snake: steer a growing snake around a walled field, eating apples without running into
//! a wall or into itself.
//!
//! The game moves in whole steps: the interface calls [`Snake::step`] every
//! [`Snake::step_seconds`], and [`Snake::turn`] between steps. Keeping time out of the
//! engine makes every game replayable from its seed and its turns.

use std::collections::VecDeque;

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

pub use crate::sliding::Direction;

/// Columns of the field.
pub const WIDTH: usize = 20;
/// Rows of the field.
pub const HEIGHT: usize = 15;
/// Apples to eat to win.
pub const TARGET: u32 = 30;

/// Squares of the field.
const CELLS: usize = WIDTH * HEIGHT;
/// Length of a new snake.
const START_LENGTH: usize = 3;
/// Turns remembered ahead of the snake, so two quick presses between steps both count.
const QUEUED_TURNS: usize = 2;
/// Seconds per step for a new snake, and the fastest it gets.
const SLOWEST_STEP: f64 = 0.16;
const FASTEST_STEP: f64 = 0.08;

impl Direction {
    /// The direction straight back.
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }
}

/// How a game of Snake ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    /// The snake ate [`TARGET`] apples.
    Won,
    /// The snake ran into a wall or into itself.
    Crashed,
}

/// What one step did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The snake moved on.
    Moved,
    /// The snake ate an apple and grew.
    Ate,
    /// The snake ate its last apple.
    Won,
    /// The snake ran into a wall or into itself.
    Crashed,
}

/// A game of Snake.
#[derive(Debug, Serialize, Deserialize)]
pub struct Snake {
    /// Squares of the snake as indices (`row * WIDTH + column`), head first.
    body: VecDeque<usize>,
    /// Whether each square holds part of the snake, so a collision is one lookup.
    occupied: Vec<bool>,
    /// The way the head moves.
    heading: Direction,
    /// Turns pressed but not yet taken, oldest first.
    turns: VecDeque<Direction>,
    /// Whether the first turn has set the snake moving.
    started: bool,
    apple: usize,
    eaten: u32,
    /// The most apples eaten in one game, kept across new games.
    best: u32,
    finish: Option<Finish>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Snake {
    /// Start a game with apples placed by `seed`.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::snake::{Direction, Snake, Step};
    ///
    /// let mut snake = Snake::new(7);
    /// assert_eq!(snake.step(), None, "the snake waits for the first turn");
    /// assert!(snake.turn(Direction::Up));
    /// assert!(matches!(snake.step(), Some(Step::Moved | Step::Ate)));
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let row = HEIGHT / 2;
        let head = row * WIDTH + WIDTH / 3;
        let body: VecDeque<usize> = (0..START_LENGTH).map(|back| head - back).collect();
        let mut occupied = vec![false; CELLS];
        for &square in &body {
            occupied[square] = true;
        }
        let mut snake = Self {
            body,
            occupied,
            heading: Direction::Right,
            turns: VecDeque::with_capacity(QUEUED_TURNS),
            started: false,
            apple: 0,
            eaten: 0,
            best: 0,
            finish: None,
            rng: StdRng::seed_from_u64(seed),
        };
        snake.place_apple();
        snake
    }

    /// Start a new game with apples placed by `seed`, keeping the best score.
    pub fn restart(&mut self, seed: u64) {
        let best = self.best;
        *self = Self::new(seed);
        self.best = best;
    }

    /// Put the apple on a random empty square.
    fn place_apple(&mut self) {
        let free = CELLS - self.body.len();
        if free == 0 {
            return;
        }
        let pick = self.rng.random_range(0..free);
        // The `pick`-th empty square, counting from the top left.
        if let Some(square) = (0..CELLS).filter(|&s| !self.occupied[s]).nth(pick) {
            self.apple = square;
        }
    }

    /// Ask the snake to turn toward `direction` at its next free step. The first turn
    /// starts the game; turning straight back, or the way it already goes, is ignored.
    ///
    /// # Returns
    ///
    /// Whether the turn was taken (or queued).
    pub fn turn(&mut self, direction: Direction) -> bool {
        if self.finish.is_some() || self.turns.len() == QUEUED_TURNS {
            return false;
        }
        let last = self.turns.back().copied().unwrap_or(self.heading);
        if !self.started && direction == last {
            self.started = true;
            return true;
        }
        if direction == last || direction == last.opposite() {
            return false;
        }
        self.started = true;
        self.turns.push_back(direction);
        true
    }

    /// Move the snake one square.
    ///
    /// # Returns
    ///
    /// What the step did, or `None` before the first turn and once the game is over.
    pub fn step(&mut self) -> Option<Step> {
        if !self.started || self.finish.is_some() {
            return None;
        }
        if let Some(turn) = self.turns.pop_front() {
            self.heading = turn;
        }
        let Some(next) = self.ahead() else {
            self.finish = Some(Finish::Crashed);
            return Some(Step::Crashed);
        };
        let eats = next == self.apple;
        if !eats && let Some(tail) = self.body.pop_back() {
            // The tail moves on in the same step, so the head may take its square.
            self.occupied[tail] = false;
        }
        if self.occupied[next] {
            self.finish = Some(Finish::Crashed);
            return Some(Step::Crashed);
        }
        self.occupied[next] = true;
        self.body.push_front(next);
        if !eats {
            return Some(Step::Moved);
        }
        self.eaten += 1;
        self.best = self.best.max(self.eaten);
        if self.eaten >= TARGET {
            self.finish = Some(Finish::Won);
            return Some(Step::Won);
        }
        self.place_apple();
        Some(Step::Ate)
    }

    /// The square in front of the head, or `None` past a wall.
    fn ahead(&self) -> Option<usize> {
        let head = self.head();
        let (column, row) = (head % WIDTH, head / WIDTH);
        match self.heading {
            Direction::Up => row.checked_sub(1).map(|row| row * WIDTH + column),
            Direction::Down => (row + 1 < HEIGHT).then(|| head + WIDTH),
            Direction::Left => column.checked_sub(1).map(|column| row * WIDTH + column),
            Direction::Right => (column + 1 < WIDTH).then(|| head + 1),
        }
    }

    /// The head's square as an index (`row * WIDTH + column`).
    #[must_use]
    pub fn head(&self) -> usize {
        // The body is never empty: a new snake has START_LENGTH squares and only grows.
        self.body.front().copied().unwrap_or_default()
    }

    /// The snake's squares as indices (`row * WIDTH + column`), head first.
    pub fn body(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.body.iter().copied()
    }

    /// The apple's square as an index (`row * WIDTH + column`).
    #[must_use]
    pub const fn apple(&self) -> usize {
        self.apple
    }

    /// The way the head moves.
    #[must_use]
    pub const fn heading(&self) -> Direction {
        self.heading
    }

    /// Apples eaten this game.
    #[must_use]
    pub const fn eaten(&self) -> u32 {
        self.eaten
    }

    /// The most apples eaten in one game.
    #[must_use]
    pub const fn best(&self) -> u32 {
        self.best
    }

    /// Whether the first turn has set the snake moving.
    #[must_use]
    pub const fn started(&self) -> bool {
        self.started
    }

    /// How the game ended, or `None` while it goes on.
    #[must_use]
    pub const fn finish(&self) -> Option<Finish> {
        self.finish
    }

    /// Seconds between steps: the snake speeds up as it eats.
    #[must_use]
    pub fn step_seconds(&self) -> f64 {
        let progress = f64::from(self.eaten) / f64::from(TARGET);
        SLOWEST_STEP - (SLOWEST_STEP - FASTEST_STEP) * progress
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A snake started heading right, its apple moved to `apple`.
    fn moving(apple: usize) -> Snake {
        let mut snake = Snake::new(1);
        snake.apple = apple;
        assert!(snake.turn(Direction::Right));
        snake
    }

    #[test]
    fn a_new_snake_waits_then_moves_one_square_per_step() {
        let mut snake = Snake::new(1);
        let head = snake.head();
        assert_eq!(snake.step(), None);
        assert!(!snake.turn(Direction::Left), "it cannot start backward");

        snake.apple = 0;
        assert!(snake.turn(Direction::Right));

        assert_eq!(snake.step(), Some(Step::Moved));
        assert_eq!(snake.head(), head + 1);
        assert_eq!(snake.body().len(), START_LENGTH);
    }

    #[test]
    fn eating_grows_the_snake_and_moves_the_apple_off_it() {
        let mut snake = Snake::new(2);
        snake.apple = snake.head() + 1;
        assert!(snake.turn(Direction::Right));

        assert_eq!(snake.step(), Some(Step::Ate));

        assert_eq!((snake.eaten(), snake.best()), (1, 1));
        assert_eq!(snake.body().len(), START_LENGTH + 1);
        assert!(!snake.body().any(|square| square == snake.apple()));
    }

    #[test]
    fn turning_back_is_ignored_and_two_quick_turns_queue() {
        let mut snake = moving(0);

        assert!(!snake.turn(Direction::Left));
        assert!(!snake.turn(Direction::Right));
        assert!(snake.turn(Direction::Up));
        assert!(snake.turn(Direction::Left));
        assert!(!snake.turn(Direction::Down), "only two turns wait at once");
        let head = snake.head();
        snake.step();
        snake.step();

        assert_eq!(snake.head(), head - WIDTH - 1);
        assert_eq!(snake.heading(), Direction::Left);
    }

    #[test]
    fn running_into_a_wall_ends_the_game() {
        let mut snake = moving(0);

        let steps = std::iter::from_fn(|| snake.step()).count();

        assert_eq!(steps, WIDTH - WIDTH / 3);
        assert_eq!(snake.finish(), Some(Finish::Crashed));
        assert!(!snake.turn(Direction::Up));
    }

    #[test]
    fn running_into_itself_ends_the_game_but_chasing_the_tail_does_not() {
        let mut snake = moving(0);
        // Grow to five squares, then turn a tight square into the body.
        for _ in 0..2 {
            snake.apple = snake.head() + 1;
            snake.step();
        }
        for direction in [Direction::Down, Direction::Left, Direction::Up] {
            snake.turn(direction);
            snake.step();
        }
        assert_eq!(snake.finish(), Some(Finish::Crashed));

        // Four squares in a loop: the head takes the square the tail leaves.
        let mut snake = moving(0);
        snake.apple = snake.head() + 1;
        snake.step();
        for direction in [
            Direction::Down,
            Direction::Left,
            Direction::Up,
            Direction::Right,
        ] {
            snake.turn(direction);
            assert_ne!(snake.step(), Some(Step::Crashed));
        }
        assert_eq!(snake.finish(), None);
    }

    #[test]
    fn the_last_apple_wins_and_a_restart_keeps_the_best() {
        let mut snake = moving(0);
        snake.eaten = TARGET - 1;
        snake.apple = snake.head() + 1;

        assert_eq!(snake.step(), Some(Step::Won));
        assert_eq!(snake.finish(), Some(Finish::Won));
        assert!(snake.step_seconds() <= FASTEST_STEP + f64::EPSILON);

        snake.restart(5);
        assert_eq!(
            (snake.eaten(), snake.best(), snake.finish()),
            (0, TARGET, None)
        );
        assert!((snake.step_seconds() - SLOWEST_STEP).abs() < f64::EPSILON);
    }

    #[test]
    fn apples_never_land_on_the_snake() {
        for seed in 0..50 {
            let snake = Snake::new(seed);
            assert!(!snake.body().any(|square| square == snake.apple()));
        }
    }
}
