//! Game timer shared by timed games (Minesweeper, Memory Match, ...).

use std::time::Duration;

use eframe::egui::Ui;
use serde::{Deserialize, Serialize};

/// Elapsed play time, measured with egui's frame clock.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Stopwatch {
    /// The frame-clock time play would have started at, counting `elapsed` already played.
    /// Not saved: the frame clock starts again from zero each time the app opens, so a
    /// resumed game picks a new start from the time it already has.
    #[serde(skip)]
    started_at: Option<f64>,
    elapsed: f64,
}

impl Stopwatch {
    /// Call once per frame. While `running`, time counts on from the first running frame
    /// (on top of any time from a saved game) and the screen keeps repainting so the shown
    /// seconds stay current; otherwise the time holds still.
    pub fn update(&mut self, ui: &Ui, running: bool) {
        if !running {
            return;
        }
        let now = ui.input(|input| input.time);
        let started = *self.started_at.get_or_insert(now - self.elapsed);
        self.elapsed = now - started;
        ui.ctx().request_repaint_after(Duration::from_millis(250));
    }

    /// A stopwatch that has run for `elapsed` seconds, for tests.
    #[cfg(test)]
    pub(crate) fn stopped_at(elapsed: f64) -> Self {
        Self {
            started_at: Some(0.0),
            elapsed,
        }
    }

    /// Whole seconds elapsed.
    #[must_use]
    pub fn seconds(&self) -> u64 {
        // Non-negative and far below u64::MAX, so truncating gives the whole seconds.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let seconds = self.elapsed.max(0.0) as u64;
        seconds
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    fn run_frames(running: bool, frames: usize) -> Stopwatch {
        let mut harness = Harness::builder().build_ui_state(
            |ui, watch: &mut (Stopwatch, bool)| watch.0.update(ui, watch.1),
            (Stopwatch::default(), running),
        );
        for _ in 0..frames {
            // Each step advances egui's clock by the harness's frame time.
            harness.step();
        }
        harness.state().0
    }

    #[test]
    fn counts_only_while_running() {
        assert_eq!(run_frames(false, 5), Stopwatch::default());
        let running = run_frames(true, 5);
        assert!(running.started_at.is_some());
        assert!(running.elapsed > 0.0);
    }

    #[test]
    fn a_resumed_stopwatch_counts_on_from_its_saved_time() {
        let saved = ron::to_string(&Stopwatch::stopped_at(30.0)).expect("a stopwatch saves");
        let resumed: Stopwatch = ron::from_str(&saved).expect("and loads back");
        assert_eq!(resumed.started_at, None);

        let mut harness = Harness::builder()
            .build_ui_state(|ui, watch: &mut Stopwatch| watch.update(ui, true), resumed);
        harness.run_steps(3);

        assert!(harness.state().elapsed > 30.0);
    }

    #[test]
    fn seconds_are_whole_and_never_negative() {
        assert_eq!(Stopwatch::stopped_at(12.9).seconds(), 12);
        assert_eq!(Stopwatch::default().seconds(), 0);
    }
}
