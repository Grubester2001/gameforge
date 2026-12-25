//! Nonogram board: puzzle picker, clues, and click-or-drag filling and marking.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Button, ComboBox, FontId, PointerButton, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2,
};
use gameforge_core::nonogram::{Mark, Nonogram, PICTURES, RANDOM_SIDES};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::hints_used;
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Largest square side in points.
const MAX_CELL: f32 = 36.0;

/// Which puzzle is being played, so New game can start the same kind again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Choice {
    /// Index into [`PICTURES`].
    Picture(usize),
    /// A random puzzle of this side length.
    Random(usize),
}

impl Choice {
    fn label(self) -> String {
        match self {
            Self::Picture(index) => {
                let picture = &PICTURES[index];
                let (width, height) = (picture.rows[0].len(), picture.rows.len());
                format!("{} ({width}x{height})", picture.name)
            }
            Self::Random(side) => format!("Random {side}x{side}"),
        }
    }

    fn start(self) -> Nonogram {
        match self {
            Self::Picture(index) => Nonogram::from_picture(&PICTURES[index]),
            Self::Random(side) => Nonogram::random(side, random_seed()),
        }
    }
}

/// The Nonograms game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct NonogramGame {
    choice: Choice,
    puzzle: Nonogram,
    /// The left button marks empty squares instead of filling them.
    mark_mode: bool,
    /// The mark the current drag paints, while a button is held.
    stroke: Option<Mark>,
    /// The keyboard highlight on the grid.
    cursor: KeyCursor,
    layout: Option<GridLayout>,
    /// Hints used on this puzzle. `default` lets games saved before hints existed load.
    #[serde(default)]
    hints: u32,
}

impl NonogramGame {
    /// Start built-in picture number `index` (clamped to the last picture).
    #[must_use]
    pub fn new(index: usize) -> Self {
        let choice = Choice::Picture(index.min(PICTURES.len() - 1));
        Self {
            choice,
            puzzle: choice.start(),
            mark_mode: false,
            stroke: None,
            cursor: KeyCursor::default(),
            layout: None,
            hints: 0,
        }
    }

    /// Start the chosen puzzle afresh.
    fn restart(&mut self) {
        self.puzzle = self.choice.start();
        self.stroke = None;
        self.hints = 0;
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let mut choice = self.choice;
            ComboBox::from_label("Puzzle")
                .selected_text(choice.label())
                .show_ui(ui, |ui| {
                    let options = (0..PICTURES.len())
                        .map(Choice::Picture)
                        .chain(RANDOM_SIDES.into_iter().map(Choice::Random));
                    for option in options {
                        ui.selectable_value(&mut choice, option, option.label());
                    }
                });
            if choice != self.choice {
                self.choice = choice;
                self.restart();
            }
            ui.separator();
            ui.selectable_value(&mut self.mark_mode, false, "Fill");
            ui.selectable_value(&mut self.mark_mode, true, "Mark empty");
            ui.separator();
            let hint = ui
                .add_enabled(!self.puzzle.is_solved(), Button::new("Hint"))
                .on_hover_text("Put a wrong square right, or fill in one more")
                .clicked();
            if hint && let Some((index, mark)) = self.puzzle.hint() {
                self.puzzle.set(index, mark, false);
                self.hints += 1;
            }
        });
        ui.separator();
    }

    /// Lay out the clue margins and the grid inside `area`.
    fn layout(&self, area: Rect) -> GridLayout {
        let longest = |clues: &[Vec<usize>]| clues.iter().map(Vec::len).max().unwrap_or(0);
        // Margins in squares: room for the longest clue beside and above the grid.
        #[allow(clippy::cast_precision_loss)] // clue counts are at most 10
        let left = longest(self.puzzle.row_clues()) as f32 * 0.75 + 0.5;
        #[allow(clippy::cast_precision_loss)]
        let top = longest(self.puzzle.column_clues()) as f32 * 0.6 + 0.4;
        #[allow(clippy::cast_precision_loss)] // at most 20 squares
        let (width, height) = (self.puzzle.width() as f32, self.puzzle.height() as f32);
        let cell = (area.width() / (width + left))
            .min(area.height() / (height + top))
            .min(MAX_CELL);
        let used = vec2(width + left, height + top) * cell;
        let origin = pos2(area.center().x - used.x / 2.0, area.top()) + vec2(left, top) * cell;
        let grid = Rect::from_min_size(origin, vec2(width, height) * cell);
        GridLayout::fit(grid, self.puzzle.width(), self.puzzle.height(), cell)
    }

    /// Start, continue or end a fill or mark stroke.
    fn handle_pointer(&mut self, ui: &Ui, layout: &GridLayout, hovered: bool) {
        let (pressed, down, pos) = ui.input(|input| {
            let pressed = if input.pointer.button_pressed(PointerButton::Primary) {
                Some(PointerButton::Primary)
            } else if input.pointer.button_pressed(PointerButton::Secondary) {
                Some(PointerButton::Secondary)
            } else {
                None
            };
            (
                pressed,
                input.pointer.any_down(),
                input.pointer.interact_pos(),
            )
        });
        let width = self.puzzle.width();
        let square = pos
            .and_then(|pos| layout.cell_at(pos))
            .map(|(x, y)| y * width + x);
        if let (Some(button), Some(index), true) = (pressed, square, hovered) {
            self.stroke = Some(self.toggle(index, button == PointerButton::Primary));
            return;
        }
        if !down {
            self.stroke = None;
        }
        if let (Some(target), Some(index)) = (self.stroke, square) {
            self.puzzle.set(index, target, true);
        }
    }

    /// Apply the primary action (left button, Enter) or the secondary one (right button, F)
    /// to square `index`, returning the mark it now has.
    ///
    /// The primary action fills (or marks, in mark mode) and the secondary does the other;
    /// acting on a square that already has that mark clears it instead.
    fn toggle(&mut self, index: usize, primary: bool) -> Mark {
        let mark = if primary == self.mark_mode {
            Mark::Crossed
        } else {
            Mark::Filled
        };
        let target = if self.puzzle.mark(index) == mark {
            Mark::Blank
        } else {
            mark
        };
        self.puzzle.set(index, target, false);
        target
    }

    /// Keyboard presses on the highlighted square.
    fn handle_keys(&mut self, ui: &Ui, layout: &GridLayout, targets: &[Pos2]) {
        if let Some(press) = self.cursor.keyboard(ui, targets)
            && let Some((x, y)) = layout.cell_at(press.pos)
        {
            self.toggle(y * self.puzzle.width() + x, !press.secondary);
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let visuals = ui.visuals();
        let (ink, weak) = (visuals.strong_text_color(), visuals.weak_text_color());
        let solved = self.puzzle.is_solved();
        let (width, height) = (self.puzzle.width(), self.puzzle.height());
        let cell = layout.cell_rect(0, 0).width();
        let font = FontId::proportional(cell * 0.5);

        painter.rect_filled(layout.rect(), 0.0, visuals.extreme_bg_color);
        for index in 0..width * height {
            let rect = layout.cell_rect(index % width, index / width);
            match self.puzzle.mark(index) {
                Mark::Filled => {
                    painter.rect_filled(rect.shrink(cell * 0.06), 2.0, ink);
                }
                Mark::Crossed if !solved => {
                    let inner = rect.shrink(cell * 0.3);
                    let stroke = Stroke::new(1.5, weak);
                    painter.line_segment([inner.left_top(), inner.right_bottom()], stroke);
                    painter.line_segment([inner.right_top(), inner.left_bottom()], stroke);
                }
                Mark::Crossed | Mark::Blank => {}
            }
        }

        let grid = layout.rect();
        for line in 0..=width.max(height) {
            // Every fifth line is heavier, to help count squares.
            let stroke = if line % 5 == 0 {
                Stroke::new(2.0, ink.gamma_multiply(0.7))
            } else {
                Stroke::new(1.0, weak.gamma_multiply(0.5))
            };
            if line <= width {
                let x = grid.left() + cell * as_f32(line);
                painter.line_segment([pos2(x, grid.top()), pos2(x, grid.bottom())], stroke);
            }
            if line <= height {
                let y = grid.top() + cell * as_f32(line);
                painter.line_segment([pos2(grid.left(), y), pos2(grid.right(), y)], stroke);
            }
        }

        for (row, clue) in self.puzzle.row_clues().iter().enumerate() {
            let color = if self.puzzle.row_done(row) { weak } else { ink };
            let anchor = pos2(
                grid.left() - cell * 0.3,
                layout.cell_rect(0, row).center().y,
            );
            let text = clue_text(clue, " ");
            painter.text(anchor, Align2::RIGHT_CENTER, text, font.clone(), color);
        }
        for (column, clue) in self.puzzle.column_clues().iter().enumerate() {
            let color = if self.puzzle.column_done(column) {
                weak
            } else {
                ink
            };
            let anchor = pos2(
                layout.cell_rect(column, 0).center().x,
                grid.top() - cell * 0.2,
            );
            let text = clue_text(clue, "\n");
            painter.text(anchor, Align2::CENTER_BOTTOM, text, font.clone(), color);
        }
    }
}

/// A clue's numbers joined by `separator`; an empty clue reads `0`.
fn clue_text(clue: &[usize], separator: &str) -> String {
    if clue.is_empty() {
        return "0".to_owned();
    }
    clue.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(separator)
}

/// A grid line number as points multiplier.
fn as_f32(line: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)] // at most 20 lines
    let value = line as f32;
    value
}

impl Game for NonogramGame {
    fn outcome(&self) -> Option<Outcome> {
        self.puzzle.is_solved().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        self.restart();
    }

    fn can_undo(&self) -> bool {
        self.puzzle.can_undo()
    }

    fn undo(&mut self) {
        self.puzzle.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let name = self.choice.label();
        let hints = hints_used(self.hints);
        Cow::Owned(if self.puzzle.is_solved() {
            format!("{name}: solved{hints}!")
        } else {
            format!("{name}{hints}")
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let layout = self.layout(ui.available_rect_before_wrap());
        let response = ui.allocate_rect(layout.rect(), Sense::click_and_drag());
        let targets = layout.centers();
        if !self.puzzle.is_solved() {
            self.handle_pointer(ui, &layout, response.hovered());
            self.handle_keys(ui, &layout, &targets);
        }
        self.paint(ui, &layout);
        let width = self.puzzle.width();
        self.cursor.paint(ui, &targets, layout.cell(), |index| {
            let (row, column) = (index / width, index % width);
            let mark = match self.puzzle.mark(index) {
                Mark::Blank => "blank",
                Mark::Filled => "filled",
                Mark::Crossed => "crossed out",
            };
            format!(
                "Row {} (clue {}), column {} (clue {}): {mark}",
                row + 1,
                clue_text(&self.puzzle.row_clues()[row], " "),
                column + 1,
                clue_text(&self.puzzle.column_clues()[column], " "),
            )
        });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Event, Modifiers};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use eframe::egui::Key;

    use super::*;

    fn harness() -> Harness<'static, NonogramGame> {
        let mut harness = Harness::builder().with_size([700.0, 600.0]).build_ui_state(
            |ui, game: &mut NonogramGame| game.ui(ui),
            NonogramGame::new(2),
        );
        harness.run();
        harness
    }

    fn center(harness: &Harness<'_, NonogramGame>, x: usize, y: usize) -> Pos2 {
        harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(x, y)
            .center()
    }

    fn button(
        harness: &mut Harness<'_, NonogramGame>,
        pos: Pos2,
        button: PointerButton,
        down: bool,
    ) {
        harness.event(Event::PointerButton {
            pos,
            button,
            pressed: down,
            modifiers: Modifiers::NONE,
        });
        harness.run();
    }

    #[test]
    fn dragging_fills_a_run_and_undo_clears_it_at_once() {
        let mut harness = harness();
        let start = center(&harness, 0, 3);

        harness.hover_at(start);
        button(&mut harness, start, PointerButton::Primary, true);
        for x in 1..4 {
            harness.hover_at(center(&harness, x, 3));
            harness.run();
        }
        let end = center(&harness, 3, 3);
        button(&mut harness, end, PointerButton::Primary, false);

        let width = harness.state().puzzle.width();
        let marks: Vec<Mark> = (0..5)
            .map(|x| harness.state().puzzle.mark(3 * width + x))
            .collect();
        assert_eq!(&marks[..4], [Mark::Filled; 4]);
        assert_eq!(marks[4], Mark::Blank);
        harness.state_mut().undo();
        assert!(!harness.state().can_undo());
    }

    #[test]
    fn right_click_marks_and_clicking_again_clears() {
        let mut harness = harness();
        let pos = center(&harness, 2, 2);
        let index = 2 * harness.state().puzzle.width() + 2;

        harness.hover_at(pos);
        button(&mut harness, pos, PointerButton::Secondary, true);
        button(&mut harness, pos, PointerButton::Secondary, false);
        assert_eq!(harness.state().puzzle.mark(index), Mark::Crossed);
        button(&mut harness, pos, PointerButton::Secondary, true);
        button(&mut harness, pos, PointerButton::Secondary, false);

        assert_eq!(harness.state().puzzle.mark(index), Mark::Blank);
    }

    #[test]
    fn mark_mode_makes_the_left_button_mark() {
        let mut harness = harness();
        harness.get_by_label("Mark empty").click();
        harness.run();
        let pos = center(&harness, 1, 1);

        harness.hover_at(pos);
        button(&mut harness, pos, PointerButton::Primary, true);
        button(&mut harness, pos, PointerButton::Primary, false);

        let index = harness.state().puzzle.width() + 1;
        assert_eq!(harness.state().puzzle.mark(index), Mark::Crossed);
    }

    #[test]
    fn hint_fills_a_square_and_counts_until_a_new_game() {
        let mut harness = harness();

        harness.get_by_label("Hint").click();
        harness.run();
        harness.get_by_label("Hint").click();
        harness.run();

        assert_eq!(harness.state().hints, 2);
        assert!(harness.state().status().ends_with(", 2 hints"));
        assert!(harness.state().puzzle.can_undo());
        harness.state_mut().new_game();
        assert_eq!(harness.state().hints, 0);
    }

    #[test]
    fn new_game_restarts_the_same_picture() {
        let mut game = NonogramGame::new(0);
        game.puzzle.set(0, Mark::Filled, false);

        game.new_game();

        assert_eq!(game.puzzle.mark(0), Mark::Blank);
        assert_eq!(game.status(), "Heart (5x5)");
    }

    #[test]
    fn clue_text_joins_numbers_and_shows_zero_for_empty_lines() {
        assert_eq!(clue_text(&[3, 1], " "), "3 1");
        assert_eq!(clue_text(&[], "\n"), "0");
    }

    #[test]
    fn enter_fills_the_highlighted_square_and_f_marks_it() {
        let mut harness = harness();
        let index = harness.state().puzzle.width() + 1;

        for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowRight, Key::Enter] {
            harness.key_press(key);
            harness.run();
        }
        assert_eq!(harness.state().puzzle.mark(index), Mark::Filled);
        harness.key_press(Key::F);
        harness.run();

        assert_eq!(harness.state().puzzle.mark(index), Mark::Crossed);
    }
}
