//! Hex board: a rhombus of hexagons; Red joins top and bottom, Blue joins left and right.

use std::borrow::Cow;

use eframe::egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use gameforge_core::hex::{CELLS, Hex, SIZE};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, paint_hint};
use crate::game::Game;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Largest hexagon radius (center to corner), in points.
const MAX_RADIUS: f32 = 30.0;
const EMPTY_COLOR: Color32 = Color32::from_rgb(222, 205, 170);
const LINE_COLOR: Color32 = Color32::from_rgb(90, 70, 50);
const PLAYER_COLORS: [Color32; 2] = [
    Color32::from_rgb(213, 60, 50),
    Color32::from_rgb(40, 110, 200),
];
const PLAYER_NAMES: [&str; 2] = ["Red", "Blue"];
const LAST_MOVE_COLOR: Color32 = Color32::WHITE;
const WIN_COLOR: Color32 = Color32::from_rgb(240, 196, 64);
/// sqrt(3), the width of a pointy-topped hexagon over its radius.
const ROOT_3: f32 = 1.732_050_8;

/// Where the hexagons sit on screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct HexLayout {
    /// The center of cell 0, the top-left corner.
    origin: Pos2,
    /// Center to corner.
    radius: f32,
}

impl HexLayout {
    /// The biggest board that fits `area`. Each row sits half a cell right of the one
    /// above, so the board is one and a half times as wide as a straight grid.
    fn fit(area: Rect) -> Self {
        // Exact: the board size is 11.
        #[allow(clippy::cast_precision_loss)]
        let size = SIZE as f32;
        let width_in_radii = ROOT_3 * (1.5 * size - 0.5);
        let height_in_radii = 1.5 * (size - 1.0) + 2.0;
        let radius = (area.width() / width_in_radii)
            .min(area.height() / height_in_radii)
            .min(MAX_RADIUS);
        let board = vec2(radius * width_in_radii, radius * height_in_radii);
        let top_left = pos2(area.center().x - board.x / 2.0, area.top());
        Self {
            origin: top_left + vec2(ROOT_3 * radius / 2.0, radius),
            radius,
        }
    }

    /// The whole board, for taking clicks.
    fn rect(&self) -> Rect {
        let last = self.center(CELLS - 1);
        Rect::from_min_max(
            self.origin - vec2(ROOT_3 * self.radius / 2.0, self.radius),
            last + vec2(ROOT_3 * self.radius / 2.0, self.radius),
        )
    }

    fn center(&self, cell: usize) -> Pos2 {
        // Exact: coordinates are below 11.
        #[allow(clippy::cast_precision_loss)]
        let (column, row) = ((cell % SIZE) as f32, (cell / SIZE) as f32);
        let width = ROOT_3 * self.radius;
        self.origin + vec2(width * (column + row / 2.0), 1.5 * self.radius * row)
    }

    /// The six corners of `cell`, clockwise from the upper right.
    fn corners(&self, cell: usize) -> [Pos2; 6] {
        let center = self.center(cell);
        let (half_width, half) = (ROOT_3 * self.radius / 2.0, self.radius / 2.0);
        [
            center + vec2(half_width, -half),
            center + vec2(half_width, half),
            center + vec2(0.0, self.radius),
            center + vec2(-half_width, half),
            center + vec2(-half_width, -half),
            center + vec2(0.0, -self.radius),
        ]
    }

    fn centers(&self) -> Vec<Pos2> {
        (0..CELLS).map(|cell| self.center(cell)).collect()
    }

    /// The cell under `pos`: the nearest center, if inside its hexagon's inner circle.
    fn cell_at(&self, pos: Pos2) -> Option<u8> {
        let inner = ROOT_3 * self.radius / 2.0;
        (0..CELLS)
            .map(|cell| (cell, self.center(cell).distance(pos)))
            .filter(|&(_, distance)| distance <= inner)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .and_then(|(cell, _)| u8::try_from(cell).ok())
    }
}

/// The Hex game as hosted by the launcher. The player is Red and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct HexGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Hex>,
    layout: Option<HexLayout>,
}

impl HexGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Hex::new(), opponent, seed),
            layout: None,
        }
    }

    fn board(&self) -> &Hex {
        self.game.position()
    }

    /// Place a stone on `cell` if it is the player's turn and the cell is empty.
    fn click(&mut self, cell: u8) {
        if self.board().stone(usize::from(cell)).is_none() {
            self.game.play_human(cell);
        }
    }

    fn paint(&self, painter: &Painter, layout: &HexLayout) {
        let board = self.board();
        let outline = Stroke::new(1.0, LINE_COLOR);
        for cell in 0..CELLS {
            let fill = board
                .stone(cell)
                .map_or(EMPTY_COLOR, |owner| PLAYER_COLORS[usize::from(owner)]);
            painter.add(Shape::convex_polygon(
                layout.corners(cell).to_vec(),
                fill,
                outline,
            ));
        }
        paint_edges(painter, layout);
        let radius = layout.radius;
        if let Some(cell) = self.game.hint() {
            let center = layout.center(usize::from(cell));
            paint_hint(
                painter,
                Rect::from_center_size(center, Vec2::splat(radius * 1.6)),
            );
        }
        let ring = Stroke::new(radius * 0.15, WIN_COLOR);
        for cell in board.winning_chain() {
            painter.circle_stroke(layout.center(usize::from(cell)), radius * 0.45, ring);
        }
        if let Some(&cell) = self.game.played().last() {
            painter.circle_filled(
                layout.center(usize::from(cell)),
                radius * 0.18,
                LAST_MOVE_COLOR,
            );
        }
    }
}

/// Color each player's two goal edges: Red along the top and bottom rows, Blue down the
/// left and right columns.
fn paint_edges(painter: &Painter, layout: &HexLayout) {
    let width = layout.radius * 0.25;
    let [red, blue] = PLAYER_COLORS.map(|color| Stroke::new(width, color));
    for index in 0..SIZE {
        let top = layout.corners(index);
        let bottom = layout.corners(CELLS - SIZE + index);
        let left = layout.corners(index * SIZE);
        let right = layout.corners(index * SIZE + SIZE - 1);
        painter.line(vec![top[4], top[5], top[0]], red);
        painter.line(vec![bottom[1], bottom[2], bottom[3]], red);
        painter.line(vec![left[2], left[3], left[4]], blue);
        painter.line(vec![right[5], right[0], right[1]], blue);
    }
}

impl Game for HexGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.outcome()
    }

    fn opponent(&self) -> Option<Opponent> {
        Some(self.game.opponent())
    }

    fn new_game(&mut self) {
        // A network game carries on with the same connection.
        let lan = self.game.take_lan();
        *self = Self::new(random_seed(), self.game.opponent().after(self.outcome()));
        self.game.resume_lan(lan);
    }

    fn wants_restart(&self) -> bool {
        self.game.restart_requested()
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    /// Take back the player's last stone, and the computer's reply to it.
    fn undo(&mut self) {
        self.game.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        Cow::Owned(match self.board().winner() {
            winner @ Some(_) => self.game.win_status(winner, PLAYER_NAMES),
            None => self.game.turn_status(PLAYER_NAMES),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.separator();
        self.game.poll_computer();
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }
        ui.label("Red joins the top and bottom edges; Blue joins the left and right.");

        let layout = HexLayout::fit(ui.available_rect_before_wrap());
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let centers = layout.centers();
        if let Some(cell) = self
            .cursor
            .press(ui, &response, &centers)
            .and_then(|press| layout.cell_at(press.pos))
        {
            self.click(cell);
        }
        self.paint(ui.painter(), &layout);
        let hint = self.game.hint();
        self.cursor
            .paint(ui, &centers, layout.radius * 1.6, |cell| {
                let stone = self
                    .board()
                    .stone(cell)
                    .map_or("empty", |owner| PLAYER_NAMES[usize::from(owner)]);
                let hinted = if hint.map(usize::from) == Some(cell) {
                    ", hint"
                } else {
                    ""
                };
                format!(
                    "Row {}, cell {}: {stone}{hinted}",
                    cell / SIZE + 1,
                    cell % SIZE + 1
                )
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, HexGame> {
        let mut harness = Harness::builder().with_size([900.0, 700.0]).build_ui_state(
            |ui, game: &mut HexGame| game.ui(ui),
            HexGame::new(5, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_cell(harness: &mut Harness<'_, HexGame>, cell: usize) {
        let pos = harness.state().layout.expect("laid out").center(cell);
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn clicks_place_stones_in_turn_and_occupied_cells_are_refused() {
        let mut harness = harness(Opponent::Human);

        click_cell(&mut harness, 60);
        click_cell(&mut harness, 60);
        click_cell(&mut harness, 61);

        let board = harness.state().board();
        assert_eq!(board.stone(60), Some(0));
        assert_eq!(board.stone(61), Some(1));
        assert_eq!(harness.state().status(), "Red to move");
    }

    #[test]
    fn the_layout_finds_each_cell_and_ignores_the_gaps() {
        let layout = HexLayout::fit(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)));

        assert!(
            (0..CELLS)
                .all(|cell| layout.cell_at(layout.center(cell)).map(usize::from) == Some(cell))
        );
        let outside = layout.center(0) - vec2(layout.radius * 2.0, 0.0);
        assert_eq!(layout.cell_at(outside), None);
        assert!(layout.rect().contains(layout.center(CELLS - 1)));
    }

    #[test]
    fn computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_cell(&mut harness, 60);
        for _ in 0..2_000 {
            harness.step();
            if harness.state().board().to_move() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert_eq!(harness.state().game.played().len(), 2);
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), Hex::new());
    }
}
