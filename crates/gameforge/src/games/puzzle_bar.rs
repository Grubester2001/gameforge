//! The bar above the numbered puzzles and lessons: Previous, the number, Next, Hint and
//! Show solution.

use eframe::egui::{Button, Ui};

use super::hint_button;

/// A button pressed on the puzzle bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PuzzleAction {
    /// Open the puzzle this many places along, wrapping around: -1 or 1.
    Step(isize),
    /// Show the next move of the solution.
    Hint,
    /// Play out the solution and give up.
    Reveal,
}

/// Show the puzzle bar.
///
/// # Arguments
///
/// * `ui` - Where the buttons go.
/// * `noun` - What is numbered, such as "Puzzle".
/// * `(number, count)` - The puzzle's number, from 1, and how many there are.
/// * `open` - Whether it is still being solved, which enables Show solution.
/// * `hint_ready` - Whether Hint may be pressed now.
///
/// # Returns
///
/// The button pressed this frame, if any.
pub fn puzzle_bar(
    ui: &mut Ui,
    noun: &str,
    (number, count): (usize, usize),
    open: bool,
    hint_ready: bool,
) -> Option<PuzzleAction> {
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button("Previous").clicked() {
            action = Some(PuzzleAction::Step(-1));
        }
        ui.label(format!("{noun} {number} of {count}"));
        if ui.button("Next").clicked() {
            action = Some(PuzzleAction::Step(1));
        }
        ui.separator();
        if hint_button(
            ui,
            open && hint_ready,
            "Frame the next move of the solution",
        ) {
            action = Some(PuzzleAction::Hint);
        }
        if ui
            .add_enabled(open, Button::new("Show solution"))
            .on_hover_text("Play out the solution")
            .clicked()
        {
            action = Some(PuzzleAction::Reveal);
        }
    });
    action
}

/// The number `step` places from `number` in a list numbered 1 to `count`, wrapping around.
#[must_use]
pub fn stepped(number: usize, count: usize, step: isize) -> usize {
    let index = (number.saturating_sub(1)).cast_signed() + step;
    index.rem_euclid(count.max(1).cast_signed()).cast_unsigned() + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stepping_wraps_at_both_ends() {
        assert_eq!(stepped(1, 8, -1), 8);
        assert_eq!(stepped(8, 8, 1), 1);
        assert_eq!(stepped(3, 8, 1), 4);
    }
}
