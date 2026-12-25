//! Snake screen: the walled field, the snake and its apple, steered with the arrow keys.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Key, Role, Sense, Ui, WidgetInfo};
use gameforge_core::random_seed;
use gameforge_core::snake::{Direction, Finish, HEIGHT, Snake, Step, TARGET, WIDTH};
use serde::{Deserialize, Serialize};

use super::arcade::{self, ArcadeClock};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::label_region;
use crate::sound::{self, Cue};
use crate::stats::Outcome;

/// Largest square size, in points.
const MAX_CELL: f32 = 36.0;
/// Colors of the snake's body and head, and of the apple.
const BODY: Color32 = Color32::from_rgb(76, 175, 80);
const HEAD: Color32 = Color32::from_rgb(46, 125, 50);
const APPLE: Color32 = Color32::from_rgb(229, 57, 53);

/// The keys that turn the snake: arrows, and W A S D.
const KEYS: [(Key, Direction); 8] = [
    (Key::ArrowUp, Direction::Up),
    (Key::ArrowDown, Direction::Down),
    (Key::ArrowLeft, Direction::Left),
    (Key::ArrowRight, Direction::Right),
    (Key::W, Direction::Up),
    (Key::S, Direction::Down),
    (Key::A, Direction::Left),
    (Key::D, Direction::Right),
];

/// Snake as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct SnakeGame {
    snake: Snake,
    clock: ArcadeClock,
}

impl SnakeGame {
    /// Start a game with apples placed by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            snake: Snake::new(seed),
            clock: ArcadeClock::default(),
        }
    }

    /// Turn the snake for each key pressed; a turn also starts or resumes play.
    fn handle_keys(&mut self, ui: &Ui) {
        for (key, direction) in KEYS {
            if arcade::pressed(ui, &[key]) && self.snake.finish().is_none() {
                self.snake.turn(direction);
                self.clock.run();
            }
        }
    }

    /// Run the steps due this frame, stopping the clock when the game ends.
    fn advance(&mut self, ui: &Ui) {
        for _ in 0..self.clock.steps(ui, self.snake.step_seconds()) {
            match self.snake.step() {
                Some(Step::Ate) => sound::cue(Cue::Piece),
                Some(Step::Won | Step::Crashed) => {
                    self.clock.pause();
                    return;
                }
                Some(Step::Moved) | None => {}
            }
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        painter.rect_filled(layout.rect(), 4, ui.visuals().extreme_bg_color);
        let square = |index: usize| layout.cell_rect(index % WIDTH, index / WIDTH);
        let apple = square(self.snake.apple());
        painter.circle_filled(apple.center(), apple.width() * 0.4, APPLE);
        let round = CornerRadius::same(4);
        for (place, index) in self.snake.body().enumerate() {
            let fill = if place == 0 { HEAD } else { BODY };
            painter.rect_filled(square(index).shrink(1.0), round, fill);
        }
    }

    /// What a screen reader hears for the field.
    fn describe(&self, layout: &GridLayout) -> String {
        format!(
            "Snake {} squares long, head at {}, heading {:?}; apple at {}",
            self.snake.body().len(),
            layout.place_name(self.snake.head()),
            self.snake.heading(),
            layout.place_name(self.snake.apple()),
        )
    }
}

impl Game for SnakeGame {
    fn outcome(&self) -> Option<Outcome> {
        self.snake.finish().map(|finish| match finish {
            Finish::Won => Outcome::Won,
            Finish::Crashed => Outcome::Lost,
        })
    }

    fn new_game(&mut self) {
        self.snake.restart(random_seed());
        self.clock.pause();
    }

    fn status(&self) -> Cow<'_, str> {
        let eaten = self.snake.eaten();
        let best = self.snake.best();
        Cow::Owned(match self.snake.finish() {
            Some(Finish::Won) => format!("You ate all {TARGET} apples! You win"),
            Some(Finish::Crashed) => format!("Crashed after {eaten} apples   Best: {best}"),
            None if !self.snake.started() => "Press an arrow key to start".to_owned(),
            None if !self.clock.is_running() => {
                format!("Paused: press P or an arrow key   Apples: {eaten} of {TARGET}")
            }
            None => format!("Apples: {eaten} of {TARGET}   Best: {best}"),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.clock
                .pause_button(ui, self.snake.started() && self.snake.finish().is_none());
        });
        ui.separator();
        self.handle_keys(ui);
        self.advance(ui);
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), WIDTH, HEIGHT, MAX_CELL);
        ui.allocate_rect(layout.rect(), Sense::hover());
        label_region(ui, layout.rect(), "snake_field", || {
            WidgetInfo::labeled(Role::Image, true, self.describe(&layout))
        });
        self.paint(ui, &layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    fn harness() -> Harness<'static, SnakeGame> {
        Harness::builder()
            .with_size([800.0, 640.0])
            .build_ui_state(|ui, game: &mut SnakeGame| game.ui(ui), SnakeGame::new(1))
    }

    #[test]
    fn an_arrow_starts_the_snake_and_time_moves_it() {
        let mut harness = harness();
        harness.run();
        let head = harness.state().snake.head();
        assert_eq!(harness.state().status(), "Press an arrow key to start");

        harness.key_press(Key::ArrowDown);
        harness.run_steps(20);

        let snake = &harness.state().snake;
        assert_eq!(snake.heading(), Direction::Down);
        assert!(
            snake.head() > head + WIDTH,
            "a third of a second moves it two squares"
        );
    }

    #[test]
    fn p_pauses_and_the_snake_stays_put() {
        let mut harness = harness();
        harness.key_press(Key::D);
        harness.run_steps(5);
        harness.key_press(Key::P);
        harness.run();
        let head = harness.state().snake.head();

        harness.run_steps(30);

        assert_eq!(harness.state().snake.head(), head);
        assert!(harness.state().status().starts_with("Paused"));
    }

    #[test]
    fn crashing_loses_and_new_game_starts_over_paused() {
        let mut harness = harness();
        harness.key_press(Key::ArrowUp);
        // Straight up from the middle row reaches the wall in eight steps.
        harness.run_steps(120);
        assert_eq!(harness.state().outcome(), Some(Outcome::Lost));
        assert!(harness.state().status().starts_with("Crashed"));

        harness.state_mut().new_game();
        harness.run();

        assert_eq!(harness.state().outcome(), None);
        assert!(!harness.state().clock.is_running());
    }

    #[test]
    fn a_saved_game_resumes_paused() -> anyhow::Result<()> {
        let mut game = SnakeGame::new(2);
        game.snake.turn(Direction::Up);
        game.clock.run();

        let saved = ron::to_string(&game)?;
        let resumed: SnakeGame = ron::from_str(&saved)?;

        assert!(!resumed.clock.is_running());
        assert!(resumed.snake.started());
        assert_eq!(resumed.snake.head(), game.snake.head());
        Ok(())
    }
}
