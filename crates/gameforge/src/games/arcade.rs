//! The real-time loop shared by the arcade games: a clock that turns the time between frames
//! into whole game steps, the Pause button and the P key.

use eframe::egui::{Key, Modifiers, Rect, Ui, Vec2};
use serde::{Deserialize, Serialize};

/// The most steps one frame may run, so a long stall (such as dragging the window) does not
/// fast-forward the game.
const MAX_STEPS_PER_FRAME: u32 = 12;
/// The longest gap between frames that counts as playing time, in seconds.
const MAX_FRAME_SECONDS: f64 = 0.1;

/// Runs an arcade game in fixed steps while it is playing.
///
/// Nothing is saved: UI time starts from zero each session, and a saved game opens paused.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ArcadeClock {
    #[serde(skip)]
    running: bool,
    /// UI time at the last frame while running, in seconds.
    #[serde(skip)]
    last: Option<f64>,
    /// Time since the last step that has not yet made up a whole step, in seconds.
    #[serde(skip)]
    carry: f64,
}

impl ArcadeClock {
    /// Whether the game is playing rather than paused.
    #[must_use]
    pub const fn is_running(&self) -> bool {
        self.running
    }

    /// Start or resume play, counting time from the next frame. Does nothing while already
    /// running, so calling it on every key press keeps the timing steady.
    pub fn run(&mut self) {
        if self.running {
            return;
        }
        self.running = true;
        self.last = None;
        self.carry = 0.0;
    }

    /// Pause play.
    pub fn pause(&mut self) {
        self.running = false;
    }

    /// How many steps of `interval` seconds are due this frame. While running the screen
    /// keeps repainting; losing window focus pauses.
    ///
    /// # Arguments
    ///
    /// * `ui` - Supplies the clock and the window focus, and schedules the repaint.
    /// * `interval` - Seconds per step; it may change from frame to frame.
    ///
    /// # Returns
    ///
    /// The steps to run now, 0 while paused.
    pub fn steps(&mut self, ui: &Ui, interval: f64) -> u32 {
        let (now, focused) = ui.input(|input| (input.time, input.focused));
        if !focused {
            self.pause();
        }
        if !self.running {
            return 0;
        }
        ui.ctx().request_repaint();
        let elapsed = self
            .last
            .map_or(0.0, |last| (now - last).clamp(0.0, MAX_FRAME_SECONDS));
        self.last = Some(now);
        self.carry += elapsed;
        let steps = (self.carry / interval).floor();
        self.carry -= steps * interval;
        // `steps` is a small whole number: the carry is at most a frame and a step long.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = steps as u32;
        steps.min(MAX_STEPS_PER_FRAME)
    }

    /// The Pause (or Play) button, with P doing the same from the keyboard.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to put the button.
    /// * `playable` - Whether the game can still be played; once it is over the button is
    ///   disabled and P does nothing.
    pub fn pause_button(&mut self, ui: &mut Ui, playable: bool) {
        let label = if self.running { "Pause" } else { "Play" };
        let clicked = ui
            .add_enabled(playable, eframe::egui::Button::new(label))
            .on_hover_text("P pauses and resumes")
            .clicked();
        let key = ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::P));
        if playable && (clicked || key) {
            if self.running {
                self.pause();
            } else {
                self.run();
            }
        }
    }
}

/// Whether any of `keys` was pressed this frame (key repeats included). Keys are ignored
/// while a widget such as a button has keyboard focus, so Tab and Enter keep working there.
pub fn pressed(ui: &Ui, keys: &[Key]) -> bool {
    !ui.memory(|memory| memory.focused().is_some())
        && ui.input(|input| keys.iter().any(|&key| input.key_pressed(key)))
}

/// Whether any of `keys` is held down, ignored while a widget has keyboard focus.
pub fn held(ui: &Ui, keys: &[Key]) -> bool {
    !ui.memory(|memory| memory.focused().is_some())
        && ui.input(|input| keys.iter().any(|&key| input.key_down(key)))
}

/// The largest rectangle with the proportions of `size` that fits in `area`, centered, and
/// the scale from `size` units to screen points.
#[must_use]
pub fn fit(area: Rect, size: Vec2) -> (Rect, f32) {
    let scale = (area.width() / size.x).min(area.height() / size.y);
    (Rect::from_center_size(area.center(), size * scale), scale)
}

#[cfg(test)]
mod tests {
    use eframe::egui::{pos2, vec2};
    use egui_kittest::Harness;

    use super::*;

    /// Seconds per test frame: 60 frames a second, like a typical display.
    const FRAME: f32 = 1.0 / 60.0;

    /// A harness counting the steps of `interval` seconds the clock gives each frame.
    fn clock_harness(interval: f64) -> Harness<'static, (ArcadeClock, u32)> {
        Harness::builder().with_step_dt(FRAME).build_ui_state(
            move |ui, (clock, total): &mut (ArcadeClock, u32)| {
                clock.pause_button(ui, true);
                *total += clock.steps(ui, interval);
            },
            (ArcadeClock::default(), 0),
        )
    }

    #[test]
    fn a_paused_clock_gives_no_steps_and_a_running_one_keeps_time() {
        let mut harness = clock_harness(0.05);
        harness.run_steps(20);
        assert_eq!(harness.state().1, 0);

        harness.key_press(Key::P);
        harness.run_steps(30);

        assert!(harness.state().0.is_running());
        // About half a second of frames at 60 a second gives about ten steps.
        let total = harness.state().1;
        assert!((8..=11).contains(&total), "{total} steps");
    }

    #[test]
    fn p_and_the_button_pause_and_losing_focus_pauses_too() {
        let mut harness = clock_harness(0.05);
        harness.key_press(Key::P);
        harness.step();
        assert!(harness.state().0.is_running());
        harness.key_press(Key::P);
        harness.step();
        assert!(!harness.state().0.is_running());

        harness.state_mut().0.run();
        harness.input_mut().focused = false;
        harness.step();

        assert!(!harness.state().0.is_running());
    }

    #[test]
    fn fit_keeps_the_proportions_and_centers() {
        let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 100.0));

        let (rect, scale) = fit(area, vec2(40.0, 20.0));

        assert!((scale - 5.0).abs() < f32::EPSILON);
        assert_eq!(
            rect,
            Rect::from_center_size(pos2(200.0, 50.0), vec2(200.0, 100.0))
        );
    }
}
