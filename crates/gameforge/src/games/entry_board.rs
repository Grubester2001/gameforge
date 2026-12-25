//! Shared board for number-entry puzzles (Sudoku, Math Sudoku, Killer Sudoku, Kakuro):
//! selecting squares, typing digits or pencil marks, a digit pad, and painting digits
//! with highlights. Blocked squares are left for the game to paint.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Button, Color32, FontId, Key, Painter, Rect, Response, Role, Sense, Stroke, StrokeKind,
    Ui, WidgetInfo, pos2, vec2,
};
use gameforge_core::entry::EntryGrid;
use serde::{Deserialize, Serialize};

use super::hints_used;
use crate::grid::GridLayout;
use crate::keyboard::label_region;

/// Largest square side in points.
const MAX_CELL: f32 = 64.0;
const CONFLICT_COLOR: Color32 = Color32::from_rgb(229, 57, 53);
const DIGIT_KEYS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

/// One change the player asked for, from the keyboard or the digit pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Action {
    /// Enter a digit; `mark` makes it a pencil mark instead of an answer.
    Digit {
        digit: u8,
        mark: bool,
    },
    Erase,
}

/// Selection and input mode for a number-entry grid. The grid itself lives in the game.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct EntryBoard {
    selected: Option<usize>,
    /// Digits go in as pencil marks instead of answers.
    pencil: bool,
    /// Hints used on this puzzle.
    hints: u32,
    layout: Option<GridLayout>,
}

impl EntryBoard {
    /// The selected square, if any.
    #[cfg(test)]
    pub(crate) fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Where the grid was last drawn; `None` before the first frame.
    #[cfg(test)]
    pub(crate) fn layout(&self) -> Option<GridLayout> {
        self.layout
    }

    /// A Hint button that fills the selected square, or the next unsolved one, with its
    /// answer, counting the hints used.
    pub fn hint_button(&mut self, ui: &mut Ui, grid: &mut EntryGrid) {
        let button = ui.add_enabled(!grid.is_solved(), Button::new("Hint"));
        if button
            .on_hover_text("Fill the selected square, or the next one, with its answer")
            .clicked()
            && grid.hint(self.selected).is_some()
        {
            self.hints += 1;
        }
    }

    /// Status line: progress (or a solved message) after `name`, plus the hints used.
    #[must_use]
    pub fn status(&self, grid: &EntryGrid, name: &str) -> String {
        let hints = hints_used(self.hints);
        if grid.is_solved() {
            format!("{name} solved{hints}!")
        } else {
            let squares = grid.open_squares();
            format!(
                "{name}: {} of {squares} squares filled{hints}",
                grid.filled()
            )
        }
    }

    /// Show the digit pad, take input and draw `grid`. Returns the grid layout so the
    /// caller can draw extra markings (such as Math Sudoku cages) on top.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `grid` - The puzzle being played; edited in place.
    /// * `locked` - When true (the puzzle is solved) the grid only displays.
    pub fn show(&mut self, ui: &mut Ui, grid: &mut EntryGrid, locked: bool) -> GridLayout {
        let digits = grid.max_digit();
        let pad_action = self.digit_pad(ui, digits);
        let size = grid.size();
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), size, size, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if !locked {
            self.handle_pointer(&response, &layout, size);
            let action = pad_action.or_else(|| self.handle_keys(ui, size, digits));
            if let (Some(action), Some(index)) = (action, self.selected) {
                // Givens refuse edits; the board simply ignores the refusal.
                let _ = match action {
                    Action::Digit { digit, mark: true } => grid.toggle_mark(index, digit),
                    Action::Digit { digit, mark: false } => grid.set(index, digit),
                    Action::Erase => grid.clear(index),
                };
            }
        }
        self.paint(ui, grid, &layout);
        self.layout = Some(layout);
        layout
    }

    /// The row of digit buttons (1 to `digits`), Erase and the pencil toggle.
    fn digit_pad(&mut self, ui: &mut Ui, digits: u8) -> Option<Action> {
        let mut action = None;
        ui.horizontal(|ui| {
            for digit in 1..=digits {
                if ui.button(digit.to_string()).clicked() {
                    action = Some(Action::Digit {
                        digit,
                        mark: self.pencil,
                    });
                }
            }
            if ui.button("Erase").clicked() {
                action = Some(Action::Erase);
            }
            ui.separator();
            ui.toggle_value(&mut self.pencil, "Pencil marks")
                .on_hover_text("Digits go in as notes (or hold Shift while typing)");
        });
        ui.add_space(4.0);
        action
    }

    fn handle_pointer(&mut self, response: &Response, layout: &GridLayout, size: usize) {
        if response.clicked()
            && let Some((x, y)) = response
                .interact_pointer_pos()
                .and_then(|pos| layout.cell_at(pos))
        {
            self.selected = Some(y * size + x);
        }
    }

    /// Arrow keys move the selection; digits enter, Shift+digit marks, Delete erases,
    /// P switches pencil mode.
    fn handle_keys(&mut self, ui: &Ui, size: usize, digits: u8) -> Option<Action> {
        let (digit, erase, pencil_key, shift, moves) = ui.input(|input| {
            let digit = DIGIT_KEYS
                .iter()
                .take(usize::from(digits))
                .position(|&key| input.key_pressed(key));
            let erase = [Key::Delete, Key::Backspace, Key::Num0]
                .into_iter()
                .any(|key| input.key_pressed(key));
            let moves = [
                (Key::ArrowLeft, -1, 0),
                (Key::ArrowRight, 1, 0),
                (Key::ArrowUp, 0, -1),
                (Key::ArrowDown, 0, 1),
            ]
            .map(|(key, dx, dy)| (input.key_pressed(key), dx, dy));
            (
                digit,
                erase,
                input.key_pressed(Key::P),
                input.modifiers.shift,
                moves,
            )
        });
        if pencil_key {
            self.pencil = !self.pencil;
        }
        for (pressed, dx, dy) in moves {
            if pressed {
                self.move_selection(dx, dy, size);
            }
        }
        if erase {
            return Some(Action::Erase);
        }
        let index = digit?;
        Some(Action::Digit {
            digit: u8::try_from(index + 1).expect("at most 9 digit keys"),
            // Shift flips the mode for one key press.
            mark: self.pencil != shift,
        })
    }

    fn move_selection(&mut self, dx: isize, dy: isize, size: usize) {
        let index = self.selected.unwrap_or(0);
        let wrap = |value: usize, delta: isize| {
            // `rem_euclid` keeps the result in 0..size even when moving left from 0.
            usize::try_from((value.cast_signed() + delta).rem_euclid(size.cast_signed()))
                .expect("rem_euclid of a positive modulus is non-negative")
        };
        self.selected = Some(wrap(index / size, dy) * size + wrap(index % size, dx));
    }

    fn paint(&self, ui: &Ui, grid: &EntryGrid, layout: &GridLayout) {
        let painter = ui.painter();
        let visuals = ui.visuals();
        let size = grid.size();
        let selected_digit = self.selected.and_then(|index| grid.value(index));
        let peer_fill = visuals.selection.bg_fill.gamma_multiply(0.15);
        let same_digit_fill = visuals.selection.bg_fill.gamma_multiply(0.45);
        let given_ink = visuals.strong_text_color();
        let entry_ink = visuals.selection.stroke.color;
        let mark_ink = visuals.weak_text_color();

        for index in (0..size * size).filter(|&index| !grid.is_blocked(index)) {
            let rect = layout.cell_rect(index % size, index / size);
            let value = grid.value(index);
            let fill = match self.selected {
                Some(selected) if selected == index => Some(visuals.selection.bg_fill),
                _ if value.is_some() && value == selected_digit => Some(same_digit_fill),
                Some(selected) if grid.are_peers(selected, index) => Some(peer_fill),
                _ => None,
            };
            if let Some(fill) = fill {
                painter.rect_filled(rect, 0.0, fill);
            }
            label_region(ui, rect, ("square", index), || {
                let text = format!("{}: {}", layout.place_name(index), square_text(grid, index));
                WidgetInfo::selected(Role::Cell, true, self.selected == Some(index), text)
            });
            match value {
                Some(digit) => {
                    let ink = if grid.has_conflict(index) {
                        CONFLICT_COLOR
                    } else if grid.is_given(index) {
                        given_ink
                    } else {
                        entry_ink
                    };
                    let font = FontId::proportional(rect.height() * 0.6);
                    let text = digit.to_string();
                    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, ink);
                }
                None => paint_marks(painter, rect, grid.marks(index), grid.max_digit(), mark_ink),
            }
        }
        paint_lines(painter, grid, layout, visuals.text_color());
    }
}

/// What square `index` holds, for screen readers: "5, given", "3, clashes with another 3"
/// or "empty, pencil marks 1 4".
fn square_text(grid: &EntryGrid, index: usize) -> String {
    let Some(digit) = grid.value(index) else {
        let marks = grid.marks(index);
        if marks == 0 {
            return "empty".to_owned();
        }
        // Bit `digit` marks a digit, as in `paint_marks`; grids go up to 9.
        let digits: Vec<String> = (1..=9_u8)
            .filter(|digit| marks & (1 << digit) != 0)
            .map(|digit| digit.to_string())
            .collect();
        return format!("empty, pencil marks {}", digits.join(" "));
    };
    let kind = if grid.is_given(index) { ", given" } else { "" };
    let clash = if grid.has_conflict(index) {
        Cow::Owned(format!(", clashes with another {digit}"))
    } else {
        Cow::Borrowed("")
    };
    format!("{digit}{kind}{clash}")
}

/// Draw pencil marks as small digits in a 3x3 pattern (2x2 when digits stop at 4).
fn paint_marks(painter: &Painter, rect: Rect, marks: u16, digits: u8, ink: Color32) {
    if marks == 0 {
        return;
    }
    let per_row: usize = if digits <= 4 { 2 } else { 3 };
    #[allow(clippy::cast_precision_loss)] // 2 or 3
    let step = rect.width() / per_row as f32;
    let font = FontId::proportional(step * 0.7);
    for digit in (1..=9u8).filter(|&digit| marks & (1 << digit) != 0) {
        let slot = usize::from(digit - 1);
        #[allow(clippy::cast_precision_loss)] // slot is below 9
        let center = rect.min
            + vec2(
                (slot % per_row) as f32 * step + step / 2.0,
                (slot / per_row) as f32 * step + step / 2.0,
            );
        painter.text(
            center,
            Align2::CENTER_CENTER,
            digit.to_string(),
            font.clone(),
            ink,
        );
    }
}

/// Thin lines between squares, thick ones around boxes and the whole grid.
fn paint_lines(painter: &Painter, grid: &EntryGrid, layout: &GridLayout, ink: Color32) {
    let outline = layout.rect();
    let size = grid.size();
    let thin = Stroke::new(1.0, ink.gamma_multiply(0.35));
    let thick = Stroke::new(2.5, ink);
    let (box_width, box_height) = grid.box_shape().unwrap_or((size, size));
    for line in 1..size {
        let x = layout.cell_rect(line, 0).left();
        let y = layout.cell_rect(0, line).top();
        let vertical = if line % box_width == 0 { thick } else { thin };
        let horizontal = if line % box_height == 0 { thick } else { thin };
        painter.line_segment(
            [pos2(x, outline.top()), pos2(x, outline.bottom())],
            vertical,
        );
        painter.line_segment(
            [pos2(outline.left(), y), pos2(outline.right(), y)],
            horizontal,
        );
    }
    painter.rect_stroke(outline, 0.0, thick, StrokeKind::Middle);
}
