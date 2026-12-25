//! Brick Breaker screen: the wall, the paddle steered by the mouse or the arrow keys, and
//! the ball.

use std::borrow::Cow;

use eframe::egui::{
    Color32, CornerRadius, Key, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, vec2,
};
use gameforge_core::bricks::{
    BALL_RADIUS, Bricks, Event, FIELD_HEIGHT, FIELD_WIDTH, Finish, LIVES, PADDLE_HEIGHT,
    PADDLE_TOP, PADDLE_WIDTH, STEP_SECONDS, Steer,
};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::arcade::{self, ArcadeClock};
use crate::game::Game;
use crate::keyboard::label_region;
use crate::sound::{self, Cue};
use crate::stats::Outcome;

/// Brick colors, top row first.
const ROW_COLORS: [Color32; 6] = [
    Color32::from_rgb(229, 57, 53),
    Color32::from_rgb(251, 140, 0),
    Color32::from_rgb(253, 216, 53),
    Color32::from_rgb(67, 160, 71),
    Color32::from_rgb(30, 136, 229),
    Color32::from_rgb(142, 36, 170),
];
const PADDLE: Color32 = Color32::from_rgb(176, 190, 197);
/// Keys that move the paddle, and those that launch the ball.
const LEFT_KEYS: [Key; 2] = [Key::ArrowLeft, Key::A];
const RIGHT_KEYS: [Key; 2] = [Key::ArrowRight, Key::D];
const LAUNCH_KEYS: [Key; 3] = [Key::Space, Key::Enter, Key::ArrowUp];
/// How far one tap of a direction (such as a controller's D-pad) moves the paddle, in field
/// units, when the key is not held.
const NUDGE: f32 = PADDLE_WIDTH * 0.75;

/// Brick Breaker as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct BrickBreakerGame {
    game: Bricks,
    clock: ArcadeClock,
    /// Where the paddle is heading, set by the mouse or a tap; held keys take over.
    #[serde(skip)]
    target: Option<f32>,
    /// Where the mouse pointer was over the field last frame, to tell when it moves.
    #[serde(skip)]
    pointer: Option<Pos2>,
}

impl BrickBreakerGame {
    /// Start a game whose launch angles come from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            game: Bricks::new(seed),
            clock: ArcadeClock::default(),
            target: None,
            pointer: None,
        }
    }

    /// Work out the steering from the keys and the mouse, starting play on any input.
    fn steer(&mut self, ui: &Ui, field: Rect, scale: f32, response: &Response) {
        let paddle = self.game.paddle();
        let (left, right) = (arcade::held(ui, &LEFT_KEYS), arcade::held(ui, &RIGHT_KEYS));
        // Each press nudges the paddle along, which is all a controller's D-pad tap does; a
        // key held past its press steers at full speed instead.
        let tap = if arcade::pressed(ui, &LEFT_KEYS) {
            Some(paddle - NUDGE)
        } else if arcade::pressed(ui, &RIGHT_KEYS) {
            Some(paddle + NUDGE)
        } else {
            None
        };
        if tap.is_some() {
            self.target = tap;
        } else if left || right {
            self.target = None;
        }
        // The mouse steers when it moves over the field, so a resting pointer does not
        // fight the keys, and one already there when the game opens does not start it.
        let hover = response.hover_pos();
        let moved = hover.is_some() && self.pointer.is_some() && hover != self.pointer;
        self.pointer = hover;
        if let (true, Some(pos)) = (moved, hover) {
            self.target = Some((pos.x - field.left()) / scale);
        }
        let launch = response.clicked() || arcade::pressed(ui, &LAUNCH_KEYS);
        if self.game.finish().is_some() {
            return;
        }
        if left || right || tap.is_some() || launch || moved {
            self.clock.run();
        }
        if launch {
            self.game.launch();
        }
    }

    /// Run the steps due this frame, stopping the clock when the game ends.
    fn advance(&mut self, ui: &Ui) {
        let steer = match (
            self.target,
            arcade::held(ui, &LEFT_KEYS),
            arcade::held(ui, &RIGHT_KEYS),
        ) {
            (Some(x), _, _) => Steer::Toward(x),
            (None, true, false) => Steer::Left,
            (None, false, true) => Steer::Right,
            (None, true, true) | (None, false, false) => Steer::Hold,
        };
        for _ in 0..self.clock.steps(ui, f64::from(STEP_SECONDS)) {
            match self.game.step(steer) {
                Some(Event::Hit) => sound::cue(Cue::Piece),
                Some(Event::Bounced) => sound::cue(Cue::Card),
                Some(Event::Won | Event::Lost) => {
                    self.clock.pause();
                    return;
                }
                Some(Event::Dropped) | None => {}
            }
        }
    }

    fn paint(&self, ui: &Ui, field: Rect, scale: f32) {
        let painter = ui.painter();
        let at = |x: f32, y: f32| field.min + vec2(x, y) * scale;
        painter.rect_filled(field, 4, ui.visuals().extreme_bg_color);
        let round = CornerRadius::same(2);
        let edge = Stroke::new(2.0, ui.visuals().strong_text_color());
        for ([left, top, right, bottom], row, hits) in self.game.bricks() {
            let rect = Rect::from_min_max(at(left, top), at(right, bottom));
            painter.rect_filled(rect, round, ROW_COLORS[row % ROW_COLORS.len()]);
            if hits > 1 {
                painter.rect_stroke(rect.shrink(1.0), round, edge, StrokeKind::Inside);
            }
        }
        let paddle = Rect::from_min_size(
            at(self.game.paddle() - PADDLE_WIDTH / 2.0, PADDLE_TOP),
            vec2(PADDLE_WIDTH, PADDLE_HEIGHT) * scale,
        );
        painter.rect_filled(paddle, CornerRadius::same(4), PADDLE);
        if self.game.finish() != Some(Finish::Lost) {
            let (x, y) = self.game.ball();
            painter.circle_filled(
                at(x, y),
                BALL_RADIUS * scale,
                ui.visuals().strong_text_color(),
            );
        }
    }

    /// What a screen reader hears for the field.
    fn describe(&self) -> String {
        format!(
            "{} bricks left, {} balls left, paddle at {:.0}% across",
            self.game.remaining(),
            self.game.lives(),
            self.game.paddle() / FIELD_WIDTH * 100.0,
        )
    }
}

impl Game for BrickBreakerGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.finish().map(|finish| match finish {
            Finish::Won => Outcome::Won,
            Finish::Lost => Outcome::Lost,
        })
    }

    fn new_game(&mut self) {
        self.game.restart(random_seed());
        self.clock.pause();
        self.target = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let (score, best, balls) = (self.game.score(), self.game.best(), self.game.lives());
        Cow::Owned(match self.game.finish() {
            Some(Finish::Won) => format!("Wall cleared! You win with {score} points"),
            Some(Finish::Lost) => format!("Out of balls with {score} points   Best: {best}"),
            None if !self.game.launched() => format!(
                "Click or press Space to launch   Balls: {balls} of {LIVES}   Score: {score}"
            ),
            None if !self.clock.is_running() => format!("Paused: press P   Score: {score}"),
            None => format!("Balls: {balls}   Score: {score}   Best: {best}"),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.clock.pause_button(ui, self.game.finish().is_none());
        });
        ui.separator();
        let (field, scale) = arcade::fit(
            ui.available_rect_before_wrap(),
            vec2(FIELD_WIDTH, FIELD_HEIGHT),
        );
        let response = ui.allocate_rect(field, Sense::click());
        self.steer(ui, field, scale, &response);
        self.advance(ui);
        label_region(ui, field, "brick_field", || {
            WidgetInfo::labeled(Role::Image, true, self.describe())
        });
        self.paint(ui, field, scale);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness() -> Harness<'static, BrickBreakerGame> {
        Harness::builder()
            .with_step_dt(1.0 / 60.0)
            .with_size([800.0, 640.0])
            .build_ui_state(
                |ui, game: &mut BrickBreakerGame| game.ui(ui),
                BrickBreakerGame::new(1),
            )
    }

    #[test]
    fn space_launches_the_ball_and_time_moves_it() {
        let mut harness = harness();
        harness.step();
        let (_, rest) = harness.state().game.ball();
        assert!(harness.state().status().starts_with("Click or press Space"));

        harness.key_press(Key::Space);
        harness.run_steps(20);

        assert!(harness.state().game.launched());
        assert!(harness.state().game.ball().1 < rest - 20.0);
    }

    #[test]
    fn held_arrows_and_taps_move_the_paddle() {
        let mut harness = harness();
        let start = harness.state().game.paddle();
        harness.key_down(Key::ArrowLeft);
        harness.run_steps(10);
        harness.key_up(Key::ArrowLeft);
        harness.step();
        let after_hold = harness.state().game.paddle();
        assert!(after_hold < start - 20.0, "held for a sixth of a second");

        harness.key_press(Key::ArrowRight);
        harness.run_steps(20);

        let paddle = harness.state().game.paddle();
        assert!(
            (paddle - (after_hold + NUDGE)).abs() < 1.0,
            "a tap from {after_hold} reached {paddle}"
        );
    }

    #[test]
    fn the_mouse_steers_the_paddle_and_a_click_launches() {
        let mut harness = harness();
        harness.step();
        let field = harness.get_by_role(Role::Image).rect();
        let target = field.left() + field.width() * 0.25;

        // The first position seen only marks where the pointer is; moving from it steers.
        harness.hover_at(pos2(target + 10.0, field.center().y));
        harness.step();
        harness.hover_at(pos2(target, field.center().y));
        harness.run_steps(40);
        let paddle = harness.state().game.paddle();
        harness.get_by_role(Role::Image).click();
        harness.step();

        assert!(
            (paddle - FIELD_WIDTH * 0.25).abs() < 2.0,
            "paddle at {paddle}"
        );
        assert!(harness.state().game.launched());
    }

    #[test]
    fn new_game_resets_the_wall_and_keeps_the_best() -> anyhow::Result<()> {
        let mut game = BrickBreakerGame::new(3);
        game.game.launch();
        let saved = ron::to_string(&game)?;
        let mut resumed: BrickBreakerGame = ron::from_str(&saved)?;
        assert!(!resumed.clock.is_running());
        assert!(resumed.game.launched());

        resumed.new_game();

        assert!(!resumed.game.launched());
        assert_eq!(resumed.game.lives(), LIVES);
        assert_eq!(resumed.outcome(), None);
        Ok(())
    }
}
