//! Dots and Boxes board: click between two dots to draw a line, against the computer or a
//! second player, on boards of 3x3 to 8x8 boxes.

use std::borrow::Cow;

use eframe::egui::{Align2, Color32, FontId, Pos2, Sense, Stroke, Ui};
use gameforge_core::dots_and_boxes::{DotsAndBoxes, MAX_SIZE, MIN_SIZE};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{HINT_COLOR, Opponent};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 80.0;
/// Boxes along each side of the board a new game starts with.
pub const DEFAULT_SIZE: u8 = 4;
/// How close to a line (in box widths) a click must be to draw it.
const PICK_DISTANCE: f32 = 0.3;
const DOT_COLOR: Color32 = Color32::from_rgb(200, 200, 210);
const LINE_COLOR: Color32 = Color32::from_rgb(150, 150, 165);
const LAST_LINE_COLOR: Color32 = Color32::from_rgb(255, 200, 70);
const PLAYER_COLORS: [Color32; 2] = [
    Color32::from_rgb(66, 133, 244),
    Color32::from_rgb(229, 57, 53),
];
const PLAYER_NAMES: [&str; 2] = ["Blue", "Red"];

/// `value` rounded down to a whole number if it lies in `0..=limit`.
fn whole(value: f32, limit: usize) -> Option<usize> {
    #[allow(clippy::cast_precision_loss)] // small board coordinates
    let end = limit as f32 + 1.0;
    if !(0.0..end).contains(&value) {
        return None;
    }
    // In range and non-negative, so truncation is the floor and cannot overflow.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(value as usize)
}

/// The Dots and Boxes game as hosted by the launcher. The player is Blue and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct DotsAndBoxesGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<DotsAndBoxes>,
    size: u8,
    last_line: Option<usize>,
    layout: Option<GridLayout>,
}

impl DotsAndBoxesGame {
    /// Start a game on a `size` x `size` box board against `opponent`, with `seed` driving
    /// the computer's choices. Sizes outside 3 to 8 are clamped.
    #[must_use]
    pub fn new(size: u8, seed: u64, opponent: Opponent) -> Self {
        let board = DotsAndBoxes::square(size);
        Self {
            cursor: KeyCursor::default(),
            size: u8::try_from(board.width()).unwrap_or(MIN_SIZE),
            // Both computers of a network game must have the same board size.
            game: Match::new(board, opponent, seed).with_variant(&format!("{size}x{size}")),
            last_line: None,
            layout: None,
        }
    }

    fn board(&self) -> &DotsAndBoxes {
        self.game.position()
    }

    /// The screen position of dot (`x`, `y`).
    fn dot(layout: &GridLayout, x: usize, y: usize) -> Pos2 {
        // `cell_rect` does not check bounds, so the right and bottom dots work too.
        layout.cell_rect(x, y).min
    }

    /// The undrawn line nearest `pos`, if the pointer is close enough to one.
    fn line_near(&self, layout: &GridLayout, pos: Pos2) -> Option<usize> {
        let board = self.board();
        let cell = layout.cell_rect(0, 0).width();
        let local = (pos - layout.rect().min) / cell;
        let (width, height) = (board.width(), board.height());
        let horizontal = whole(local.x, width - 1)
            .zip(whole(local.y + 0.5, height))
            .map(|(x, y)| {
                #[allow(clippy::cast_precision_loss)] // small board coordinates
                let distance = (local.y - y as f32).abs();
                (board.horizontal_line(x, y), distance)
            });
        let vertical = whole(local.x + 0.5, width)
            .zip(whole(local.y, height - 1))
            .map(|(x, y)| {
                #[allow(clippy::cast_precision_loss)] // small board coordinates
                let distance = (local.x - x as f32).abs();
                (board.vertical_line(x, y), distance)
            });
        [horizontal, vertical]
            .into_iter()
            .flatten()
            .filter(|&(line, distance)| distance < PICK_DISTANCE && !board.is_drawn(line))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(line, _)| line)
    }

    fn draw_line(&mut self, line: usize) {
        if self.game.play_human(line) {
            self.last_line = Some(line);
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout, hovered: Option<usize>) {
        let painter = ui.painter();
        let board = self.board();
        let cell = layout.cell_rect(0, 0).width();
        for y in 0..board.height() {
            for x in 0..board.width() {
                if let Some(owner) = board.owner(x, y) {
                    let rect = layout.cell_rect(x, y).shrink(cell * 0.08);
                    let color = PLAYER_COLORS[usize::from(owner)];
                    painter.rect_filled(rect, 4.0, color.gamma_multiply(0.35));
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        &PLAYER_NAMES[usize::from(owner)][..1],
                        FontId::proportional(cell * 0.4),
                        color,
                    );
                }
            }
        }
        let width = (cell * 0.06).max(2.0);
        let preview = hovered.filter(|_| self.game.awaiting_human());
        for line in 0..board.line_count() {
            let color = if self.last_line == Some(line) {
                LAST_LINE_COLOR
            } else if board.is_drawn(line) {
                LINE_COLOR
            } else if self.game.hint() == Some(line) {
                HINT_COLOR
            } else if preview == Some(line) {
                PLAYER_COLORS[usize::from(board.to_move())].gamma_multiply(0.6)
            } else {
                continue;
            };
            let [(x1, y1), (x2, y2)] = board.line_ends(line);
            painter.line_segment(
                [Self::dot(layout, x1, y1), Self::dot(layout, x2, y2)],
                Stroke::new(width, color),
            );
        }
        for y in 0..=board.height() {
            for x in 0..=board.width() {
                painter.circle_filled(Self::dot(layout, x, y), width * 1.4, DOT_COLOR);
            }
        }
    }
}

impl Game for DotsAndBoxesGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.outcome()
    }

    fn opponent(&self) -> Option<Opponent> {
        Some(self.game.opponent())
    }

    fn new_game(&mut self) {
        // A network game carries on with the same connection.
        let lan = self.game.take_lan();
        let opponent = self.game.opponent().after(self.outcome());
        *self = Self::new(self.size, random_seed(), opponent);
        self.game.resume_lan(lan);
    }

    fn wants_restart(&self) -> bool {
        self.game.restart_requested()
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        self.game.undo();
        self.last_line = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        let [blue, red] = board.scores();
        let state = if board.is_over() {
            self.game.win_status(board.winner(), PLAYER_NAMES)
        } else {
            self.game.turn_status(PLAYER_NAMES)
        };
        Cow::Owned(format!("{state}    Boxes: Blue {blue} : {red} Red"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(self.size, random_seed(), opponent);
        }
        ui.horizontal(|ui| {
            ui.weak("Boxes:");
            for size in MIN_SIZE..=MAX_SIZE {
                let label = format!("{size}x{size}");
                if ui.selectable_label(self.size == size, label).clicked() && self.size != size {
                    *self = Self::new(size, random_seed(), self.game.opponent());
                }
            }
        });
        ui.separator();

        if let Some(line) = self.game.poll_computer() {
            self.last_line = Some(line);
        }
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        // Leave room around the board for the outer dots.
        let area = ui.available_rect_before_wrap().shrink(12.0);
        let board = self.board();
        let layout = GridLayout::fit(area, board.width(), board.height(), MAX_CELL);
        let response = ui.allocate_rect(layout.rect().expand(12.0), Sense::click());
        let hovered = response
            .hover_pos()
            .and_then(|pos| self.line_near(&layout, pos));
        let targets: Vec<Pos2> = (0..board.line_count())
            .map(|line| line_center(&layout, board, line))
            .collect();
        if let Some(line) = self
            .cursor
            .press(ui, &response, &targets)
            .and_then(|press| self.line_near(&layout, press.pos))
        {
            self.draw_line(line);
        }
        self.paint(ui, &layout, hovered);
        let board = self.board();
        let hint = self.game.hint();
        self.cursor
            .paint(ui, &targets, layout.cell() * 0.5, |line| {
                let [(x1, y1), (x2, y2)] = board.line_ends(line);
                let state = if board.is_drawn(line) {
                    "drawn"
                } else if hint == Some(line) {
                    "open, hint"
                } else {
                    "open"
                };
                // Dots are counted from 1 at the top left, column first.
                format!(
                    "Line from dot {},{} to dot {},{}: {state}",
                    x1 + 1,
                    y1 + 1,
                    x2 + 1,
                    y2 + 1
                )
            });
        self.layout = Some(layout);
    }
}

/// The middle of `line` on screen: where the keyboard cursor stops, and where tests click.
fn line_center(layout: &GridLayout, board: &DotsAndBoxes, line: usize) -> Pos2 {
    let [(x1, y1), (x2, y2)] = board.line_ends(line);
    let (a, b) = (
        DotsAndBoxesGame::dot(layout, x1, y1),
        DotsAndBoxesGame::dot(layout, x2, y2),
    );
    a.lerp(b, 0.5)
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::{Difficulty, SearchGame};

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, DotsAndBoxesGame> {
        let mut harness = Harness::builder().with_size([700.0, 640.0]).build_ui_state(
            |ui, game: &mut DotsAndBoxesGame| game.ui(ui),
            DotsAndBoxesGame::new(3, 4, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_line(harness: &mut Harness<'_, DotsAndBoxesGame>, line: usize) {
        let state = harness.state();
        let pos = line_center(&state.layout.expect("laid out"), state.board(), line);
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn clicks_pick_the_nearest_line() {
        let harness = harness(Opponent::Human);
        let state = harness.state();
        let layout = state.layout.expect("laid out");
        let board = state.board();

        for line in 0..board.line_count() {
            let pos = line_center(&layout, board, line);
            assert_eq!(state.line_near(&layout, pos), Some(line));
        }
        let box_center = layout.cell_rect(1, 1).center();
        assert_eq!(state.line_near(&layout, box_center), None);
    }

    #[test]
    fn closing_a_box_scores_and_keeps_the_turn() {
        let mut harness = harness(Opponent::Human);
        let board = *harness.state().board();
        let sides = [
            board.horizontal_line(0, 0),
            board.vertical_line(1, 1),
            board.vertical_line(0, 0),
            board.horizontal_line(0, 1),
            board.vertical_line(1, 0),
        ];

        for line in sides {
            click_line(&mut harness, line);
        }

        let state = harness.state();
        assert_eq!(state.board().owner(0, 0), Some(0));
        assert_eq!(state.board().to_move(), 0);
        assert!(state.status().ends_with("Blue 1 : 0 Red"));
    }

    #[test]
    fn computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Hard));
        let first = harness.state().board().horizontal_line(1, 1);

        click_line(&mut harness, first);
        for _ in 0..1000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().board().to_move(), 0);
        assert_eq!(harness.state().board().legal_moves().len(), 22);
        harness.state_mut().undo();
        assert!(!harness.state().board().is_drawn(first));
        assert!(harness.state().status().starts_with("Your turn"));
    }
}
