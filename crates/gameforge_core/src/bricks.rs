//! Brick Breaker: bounce a ball off a paddle to knock out a wall of bricks, without letting
//! the ball drop past the paddle.
//!
//! The engine advances in fixed steps of [`STEP_SECONDS`], so the same steering always gives
//! the same game. Positions are in field units: the field is [`FIELD_WIDTH`] by
//! [`FIELD_HEIGHT`] with y growing downward, as on screen.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;

/// Width of the field.
pub const FIELD_WIDTH: f32 = 480.0;
/// Height of the field.
pub const FIELD_HEIGHT: f32 = 360.0;
/// Width and height of the paddle.
pub const PADDLE_WIDTH: f32 = 64.0;
/// Height of the paddle.
pub const PADDLE_HEIGHT: f32 = 10.0;
/// The top edge of the paddle.
pub const PADDLE_TOP: f32 = 330.0;
/// Radius of the ball.
pub const BALL_RADIUS: f32 = 5.0;
/// Columns of bricks.
pub const COLUMNS: usize = 10;
/// Rows of bricks.
pub const ROWS: usize = 6;
/// Width of one brick.
pub const BRICK_WIDTH: f32 = 44.0;
/// Height of one brick.
pub const BRICK_HEIGHT: f32 = 14.0;
/// The space between neighboring bricks.
pub const BRICK_GAP: f32 = 4.0;
/// Balls in a game.
pub const LIVES: u8 = 3;
/// Seconds of play in one [`Bricks::step`].
pub const STEP_SECONDS: f32 = 1.0 / 120.0;

/// The left edge of the first column, centering the wall. Ten columns are exact in `f32`.
#[allow(clippy::cast_precision_loss)]
const WALL_LEFT: f32 =
    (FIELD_WIDTH - COLUMNS as f32 * BRICK_WIDTH - (COLUMNS - 1) as f32 * BRICK_GAP) / 2.0;
/// The top edge of the first row.
const WALL_TOP: f32 = 40.0;
/// Distance from one column (or row) to the next.
const COLUMN_PITCH: f32 = BRICK_WIDTH + BRICK_GAP;
const ROW_PITCH: f32 = BRICK_HEIGHT + BRICK_GAP;
/// Paddle speed under the keys, in field units per second.
const PADDLE_SPEED: f32 = 420.0;
/// Ball speed at launch, its gain per brick, and its limit (a step moves the ball less
/// than its radius even at the limit, so it cannot pass through a brick).
const START_SPEED: f32 = 240.0;
const SPEED_GAIN: f32 = 3.0;
const MAX_SPEED: f32 = 480.0;
/// The steepest bounce off the paddle's ends, from straight up, in radians (60 degrees).
const MAX_BOUNCE: f32 = std::f32::consts::FRAC_PI_3;
/// The widest launch, from straight up, in radians.
const MAX_LAUNCH: f32 = 0.35;

/// How the player steers the paddle during one step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Steer {
    /// Leave it where it is.
    Hold,
    /// Move left at full speed.
    Left,
    /// Move right at full speed.
    Right,
    /// Move toward this x position (such as the mouse pointer) at full speed.
    Toward(f32),
}

/// How a game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finish {
    /// Every brick is gone.
    Won,
    /// The last ball dropped past the paddle.
    Lost,
}

/// What one step did, when it did more than move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The ball bounced off the paddle.
    Bounced,
    /// The ball hit a brick (that may have more hits left).
    Hit,
    /// A ball dropped past the paddle; another waits on it.
    Dropped,
    /// The last brick went.
    Won,
    /// The last ball dropped.
    Lost,
}

/// The ball's position and velocity (field units per second).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Ball {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
}

/// A game of Brick Breaker.
#[derive(Debug, Serialize, Deserialize)]
pub struct Bricks {
    /// Hits each brick still needs, row by row from the top; 0 once broken. serde only
    /// handles arrays of up to 32 items itself, so `BigArray` writes this one.
    #[serde(with = "BigArray")]
    wall: [u8; COLUMNS * ROWS],
    remaining: usize,
    /// The paddle's center.
    paddle: f32,
    ball: Ball,
    /// Whether the ball is in play; before launch it rides on the paddle.
    launched: bool,
    lives: u8,
    score: u32,
    /// The highest score of any game, kept across new games.
    best: u32,
    finish: Option<Finish>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Bricks {
    /// Start a game whose launch angles come from `seed`.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::bricks::{Bricks, Steer};
    ///
    /// let mut game = Bricks::new(3);
    /// game.launch();
    /// for _ in 0..120 {
    ///     game.step(Steer::Hold);
    /// }
    /// assert_eq!(game.lives(), 3);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        // The top row is tougher: it takes two hits.
        let wall = std::array::from_fn(|index| if index < COLUMNS { 2 } else { 1 });
        let mut game = Self {
            wall,
            remaining: COLUMNS * ROWS,
            paddle: FIELD_WIDTH / 2.0,
            ball: Ball {
                x: 0.0,
                y: 0.0,
                dx: 0.0,
                dy: 0.0,
            },
            launched: false,
            lives: LIVES,
            score: 0,
            best: 0,
            finish: None,
            rng: StdRng::seed_from_u64(seed),
        };
        game.rest_ball();
        game
    }

    /// Start a new game whose launch angles come from `seed`, keeping the best score.
    pub fn restart(&mut self, seed: u64) {
        let best = self.best;
        *self = Self::new(seed);
        self.best = best;
    }

    /// Set the ball on the middle of the paddle.
    fn rest_ball(&mut self) {
        self.ball.x = self.paddle;
        self.ball.y = PADDLE_TOP - BALL_RADIUS;
    }

    /// Send the ball up from the paddle, slightly to one side. Does nothing while the ball
    /// is in play or once the game is over.
    pub fn launch(&mut self) {
        if self.launched || self.finish.is_some() {
            return;
        }
        let angle = self.rng.random_range(-MAX_LAUNCH..MAX_LAUNCH);
        self.ball.dx = START_SPEED * angle.sin();
        self.ball.dy = -START_SPEED * angle.cos();
        self.launched = true;
    }

    /// Play [`STEP_SECONDS`] with the paddle steered by `steer`.
    ///
    /// # Returns
    ///
    /// What happened beyond moving, if anything.
    pub fn step(&mut self, steer: Steer) -> Option<Event> {
        if self.finish.is_some() {
            return None;
        }
        self.move_paddle(steer);
        if !self.launched {
            self.rest_ball();
            return None;
        }
        self.ball.x += self.ball.dx * STEP_SECONDS;
        self.ball.y += self.ball.dy * STEP_SECONDS;
        self.bounce_off_walls();
        if self.ball.y - BALL_RADIUS > FIELD_HEIGHT {
            return Some(self.drop_ball());
        }
        if self.bounce_off_paddle() {
            return Some(Event::Bounced);
        }
        self.hit_brick()
    }

    fn move_paddle(&mut self, steer: Steer) {
        let reach = PADDLE_SPEED * STEP_SECONDS;
        let target = match steer {
            Steer::Hold => return,
            Steer::Left => self.paddle - reach,
            Steer::Right => self.paddle + reach,
            Steer::Toward(x) => x.clamp(self.paddle - reach, self.paddle + reach),
        };
        let half = PADDLE_WIDTH / 2.0;
        self.paddle = target.clamp(half, FIELD_WIDTH - half);
    }

    fn bounce_off_walls(&mut self) {
        let ball = &mut self.ball;
        if ball.x < BALL_RADIUS {
            ball.x = BALL_RADIUS;
            ball.dx = ball.dx.abs();
        } else if ball.x > FIELD_WIDTH - BALL_RADIUS {
            ball.x = FIELD_WIDTH - BALL_RADIUS;
            ball.dx = -ball.dx.abs();
        }
        if ball.y < BALL_RADIUS {
            ball.y = BALL_RADIUS;
            ball.dy = ball.dy.abs();
        }
    }

    /// Lose the ball: the game ends with the last one, otherwise the next waits.
    fn drop_ball(&mut self) -> Event {
        self.lives = self.lives.saturating_sub(1);
        self.launched = false;
        if self.lives == 0 {
            self.finish = Some(Finish::Lost);
            return Event::Lost;
        }
        self.rest_ball();
        Event::Dropped
    }

    /// Bounce a falling ball that reaches the paddle: the farther from the middle it
    /// lands, the wider it goes, so the player can aim.
    fn bounce_off_paddle(&mut self) -> bool {
        let ball = &mut self.ball;
        let bottom = ball.y + BALL_RADIUS;
        let offset = (ball.x - self.paddle) / (PADDLE_WIDTH / 2.0 + BALL_RADIUS);
        let reaches = ball.dy > 0.0
            && (PADDLE_TOP..=PADDLE_TOP + PADDLE_HEIGHT).contains(&bottom)
            && offset.abs() <= 1.0;
        if !reaches {
            return false;
        }
        let speed = ball.dx.hypot(ball.dy);
        let angle = offset * MAX_BOUNCE;
        ball.dx = speed * angle.sin();
        ball.dy = -speed * angle.cos();
        ball.y = PADDLE_TOP - BALL_RADIUS;
        true
    }

    /// Bounce off the first brick the ball overlaps, knocking a hit off it.
    fn hit_brick(&mut self) -> Option<Event> {
        let ball = self.ball;
        // Only the bricks under the ball's bounding box can touch it: at most two by two.
        let span = |low: f32, high: f32, start: f32, pitch: f32, count: usize| {
            let first = ((low - start) / pitch).floor().max(0.0);
            // Both ends are clamped into the wall (at most ten wide, exact in `f32`), and an
            // empty range is skipped.
            #[allow(clippy::cast_precision_loss)]
            let last = ((high - start) / pitch).floor().min(count as f32 - 1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            (first as usize..=last.max(-1.0) as usize).filter(move |_| last >= first)
        };
        let rows = span(
            ball.y - BALL_RADIUS,
            ball.y + BALL_RADIUS,
            WALL_TOP,
            ROW_PITCH,
            ROWS,
        );
        let (index, push) = rows
            .flat_map(|row| {
                span(
                    ball.x - BALL_RADIUS,
                    ball.x + BALL_RADIUS,
                    WALL_LEFT,
                    COLUMN_PITCH,
                    COLUMNS,
                )
                .map(move |column| (row, column))
            })
            .find_map(|(row, column)| {
                let index = row * COLUMNS + column;
                if self.wall[index] == 0 {
                    return None;
                }
                Self::touch(ball, column, row).map(|push| (index, push))
            })?;
        let (push_x, push_y) = push;
        // Bounce away along the side that was struck.
        if push_x.abs() > push_y.abs() {
            self.ball.dx = self.ball.dx.abs().copysign(push_x);
        } else {
            self.ball.dy = self.ball.dy.abs().copysign(push_y);
        }
        let speed = self.ball.dx.hypot(self.ball.dy);
        let faster = (speed + SPEED_GAIN).min(MAX_SPEED) / speed;
        self.ball.dx *= faster;
        self.ball.dy *= faster;
        self.wall[index] -= 1;
        if self.wall[index] > 0 {
            return Some(Event::Hit);
        }
        self.remaining -= 1;
        // Higher rows are worth more: 10 points for the bottom row up to 60 for the top.
        let row = u32::try_from(index / COLUMNS).unwrap_or_default();
        self.score += (u32::try_from(ROWS).unwrap_or_default() - row) * 10;
        self.best = self.best.max(self.score);
        if self.remaining == 0 {
            self.finish = Some(Finish::Won);
            self.launched = false;
            return Some(Event::Won);
        }
        Some(Event::Hit)
    }

    /// Whether `ball` overlaps the brick at `column`, `row`: the offset from the brick's
    /// nearest point to the ball's center, or `None` when they do not touch.
    fn touch(ball: Ball, column: usize, row: usize) -> Option<(f32, f32)> {
        let rect = Self::brick_rect_at(column, row);
        let nearest_x = ball.x.clamp(rect[0], rect[2]);
        let nearest_y = ball.y.clamp(rect[1], rect[3]);
        let (push_x, push_y) = (ball.x - nearest_x, ball.y - nearest_y);
        if push_x * push_x + push_y * push_y > BALL_RADIUS * BALL_RADIUS {
            return None;
        }
        // A center inside the brick bounces back the way it came.
        Some(if push_x == 0.0 && push_y == 0.0 {
            (0.0, -ball.dy)
        } else {
            (push_x, push_y)
        })
    }

    /// The brick at `column`, `row` as `[left, top, right, bottom]`.
    fn brick_rect_at(column: usize, row: usize) -> [f32; 4] {
        // Columns and rows are below ten, exact in `f32`.
        #[allow(clippy::cast_precision_loss)]
        let (left, top) = (
            WALL_LEFT + column as f32 * COLUMN_PITCH,
            WALL_TOP + row as f32 * ROW_PITCH,
        );
        [left, top, left + BRICK_WIDTH, top + BRICK_HEIGHT]
    }

    /// Each brick still standing, as `([left, top, right, bottom], row, hits left)`.
    pub fn bricks(&self) -> impl Iterator<Item = ([f32; 4], usize, u8)> + '_ {
        self.wall
            .iter()
            .enumerate()
            .filter(|&(_, &hits)| hits > 0)
            .map(|(index, &hits)| {
                let (row, column) = (index / COLUMNS, index % COLUMNS);
                (Self::brick_rect_at(column, row), row, hits)
            })
    }

    /// Bricks left to break.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        self.remaining
    }

    /// The paddle's center.
    #[must_use]
    pub const fn paddle(&self) -> f32 {
        self.paddle
    }

    /// The ball's center.
    #[must_use]
    pub const fn ball(&self) -> (f32, f32) {
        (self.ball.x, self.ball.y)
    }

    /// Whether the ball is in play, rather than waiting on the paddle.
    #[must_use]
    pub const fn launched(&self) -> bool {
        self.launched
    }

    /// Balls left, counting the one in play.
    #[must_use]
    pub const fn lives(&self) -> u8 {
        self.lives
    }

    /// Points this game.
    #[must_use]
    pub const fn score(&self) -> u32 {
        self.score
    }

    /// The highest score of any game.
    #[must_use]
    pub const fn best(&self) -> u32 {
        self.best
    }

    /// How the game ended, or `None` while it goes on.
    #[must_use]
    pub const fn finish(&self) -> Option<Finish> {
        self.finish
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with the ball placed at `x`, `y` moving at `dx`, `dy`.
    fn ball_at(x: f32, y: f32, dx: f32, dy: f32) -> Bricks {
        let mut game = Bricks::new(1);
        game.launched = true;
        game.ball = Ball { x, y, dx, dy };
        game
    }

    #[test]
    fn the_ball_rides_the_paddle_until_launched() {
        let mut game = Bricks::new(1);

        for _ in 0..30 {
            game.step(Steer::Right);
        }

        assert!(!game.launched());
        assert!(game.paddle() > FIELD_WIDTH / 2.0);
        assert_eq!(game.ball(), (game.paddle(), PADDLE_TOP - BALL_RADIUS));
        game.launch();
        game.step(Steer::Hold);
        assert!(game.ball().1 < PADDLE_TOP - BALL_RADIUS);
    }

    #[test]
    fn the_paddle_stays_on_the_field_and_follows_a_pointer() {
        let mut game = Bricks::new(1);
        for _ in 0..500 {
            game.step(Steer::Left);
        }
        assert!((game.paddle() - PADDLE_WIDTH / 2.0).abs() < f32::EPSILON);

        for _ in 0..500 {
            game.step(Steer::Toward(200.0));
        }
        assert!((game.paddle() - 200.0).abs() < f32::EPSILON);
    }

    #[test]
    fn walls_and_the_ceiling_bounce_the_ball() {
        let mut game = ball_at(BALL_RADIUS + 0.5, 200.0, -240.0, -10.0);
        game.step(Steer::Hold);
        assert!(game.ball.dx > 0.0);

        let mut game = ball_at(100.0, BALL_RADIUS + 0.5, 10.0, -240.0);
        game.step(Steer::Hold);
        assert!(game.ball.dy > 0.0);
    }

    #[test]
    fn the_paddle_aims_the_bounce_by_where_the_ball_lands() {
        let center = FIELD_WIDTH / 2.0;
        let mut middle = ball_at(center, PADDLE_TOP - BALL_RADIUS, 0.0, 240.0);
        let mut edge = ball_at(center + 30.0, PADDLE_TOP - BALL_RADIUS, 0.0, 240.0);

        assert_eq!(middle.step(Steer::Hold), Some(Event::Bounced));
        assert_eq!(edge.step(Steer::Hold), Some(Event::Bounced));

        assert!(middle.ball.dy < 0.0 && middle.ball.dx.abs() < 1.0);
        assert!(edge.ball.dy < 0.0 && edge.ball.dx > 100.0);
    }

    #[test]
    fn a_brick_takes_its_hits_then_breaks_for_points() {
        let [left, _, right, bottom] = Bricks::brick_rect_at(2, ROWS - 1);
        let x = f32::midpoint(left, right);
        let mut game = ball_at(x, bottom + BALL_RADIUS + 0.5, 0.0, -240.0);

        assert_eq!(game.step(Steer::Hold), Some(Event::Hit));

        assert!(game.ball.dy > 0.0, "the ball bounces back down");
        assert_eq!(game.remaining(), COLUMNS * ROWS - 1);
        assert_eq!(game.score(), 10);
        assert!(
            game.ball.dx.hypot(game.ball.dy) > 240.0,
            "each hit speeds it up"
        );

        let [left, _, right, bottom] = Bricks::brick_rect_at(0, 0);
        let mut tough = ball_at(f32::midpoint(left, right), bottom + 5.4, 0.0, -240.0);
        tough.wall[COLUMNS..].fill(0);
        assert_eq!(tough.step(Steer::Hold), Some(Event::Hit));
        assert_eq!(
            tough.remaining(),
            COLUMNS * ROWS,
            "the top row takes two hits"
        );
    }

    #[test]
    fn dropping_every_ball_loses_and_breaking_every_brick_wins() {
        let mut game = Bricks::new(1);
        for lives_left in (0..LIVES).rev() {
            game.launch();
            game.ball = Ball {
                x: 10.0,
                y: FIELD_HEIGHT + BALL_RADIUS,
                dx: 0.0,
                dy: 240.0,
            };
            let expected = if lives_left == 0 {
                Event::Lost
            } else {
                Event::Dropped
            };
            assert_eq!(game.step(Steer::Hold), Some(expected));
        }
        assert_eq!(game.finish(), Some(Finish::Lost));

        let [left, _, right, bottom] = Bricks::brick_rect_at(4, 3);
        let mut game = ball_at(f32::midpoint(left, right), bottom + 5.4, 0.0, -240.0);
        game.wall.fill(0);
        game.wall[3 * COLUMNS + 4] = 1;
        game.remaining = 1;
        game.score = 7;
        assert_eq!(game.step(Steer::Hold), Some(Event::Won));
        assert_eq!(game.finish(), Some(Finish::Won));
        assert_eq!(game.bricks().count(), 0);

        game.restart(2);
        assert_eq!((game.score(), game.best(), game.lives()), (0, 37, LIVES));
    }

    #[test]
    fn a_long_rally_keeps_the_ball_on_the_field() {
        // Track the ball with the paddle for a minute of play.
        let mut game = Bricks::new(9);
        game.launch();
        for _ in 0..(60 * 120) {
            let target = game.ball().0;
            game.step(Steer::Toward(target));
            if game.finish().is_some() {
                break;
            }
            let (x, y) = game.ball();
            assert!((0.0..=FIELD_WIDTH).contains(&x) && y >= 0.0);
        }
        assert_eq!(game.lives(), LIVES, "a paddle under the ball never misses");
        assert!(game.score() > 0);
    }
}
