//! Nine Men's Morris board: place pieces, slide them along the lines, and pick a piece to
//! remove whenever a move closes a mill.

use std::borrow::Cow;

use eframe::egui::{Color32, Painter, Pos2, Rect, Sense, Stroke, Ui};
use gameforge_core::ai::SearchGame;
use gameforge_core::morris::{COORDINATES, Morris, Move, POINTS, QUIET_LIMIT};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::look::Look;
use crate::stats::Outcome;

/// The board is a 7 x 7 grid with a point on 24 of its cells.
const GRID: usize = 7;
const MAX_CELL: f32 = 80.0;
const BOARD_WOOD: (Color32, Color32) = (
    Color32::from_rgb(222, 184, 135),
    Color32::from_rgb(110, 75, 45),
);
const PIECE_COLORS: [Color32; 2] = [
    Color32::from_rgb(240, 232, 214),
    Color32::from_rgb(45, 42, 48),
];
const PLAYER_NAMES: [&str; 2] = ["White", "Black"];
const HIGHLIGHT: Color32 = Color32::from_rgb(66, 135, 245);
/// The ring on pieces a mill may take.
const THREAT: Color32 = Color32::from_rgb(229, 57, 53);
const MILL: Color32 = Color32::from_rgb(240, 196, 64);

/// The Nine Men's Morris game as hosted by the launcher. The player is White and moves
/// first.
#[derive(Debug, Serialize, Deserialize)]
pub struct MorrisGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Morris>,
    /// The piece picked up to slide or fly.
    picked: Option<u8>,
    /// A move that closes a mill, waiting for the player to pick the piece it removes.
    closing: Option<(Option<u8>, u8)>,
    layout: Option<GridLayout>,
}

impl MorrisGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Morris::new(), opponent, seed),
            picked: None,
            closing: None,
            layout: None,
        }
    }

    fn board(&self) -> &Morris {
        self.game.position()
    }

    /// The moves a person may make now; empty during the computer's turn.
    fn human_moves(&self) -> Vec<Move> {
        if self.game.awaiting_human() {
            self.board().legal_moves()
        } else {
            Vec::new()
        }
    }

    /// The moves that match what the player has picked so far, ending at `to`.
    fn moves_to(&self, moves: &[Move], to: u8) -> Vec<Move> {
        let placing = self.board().in_hand(self.board().to_move()) > 0;
        let from = if placing { None } else { self.picked };
        moves
            .iter()
            .copied()
            .filter(|mv| mv.from == from && mv.to == to)
            .collect()
    }

    /// A click on `point`: finish a capture, pick up a piece, or place or move one there.
    fn click(&mut self, point: u8) {
        let moves = self.human_moves();
        if let Some((from, to)) = self.closing.take() {
            if let Some(&mv) = moves
                .iter()
                .find(|mv| mv.from == from && mv.to == to && mv.remove == Some(point))
            {
                self.game.play_human(mv);
            }
            self.picked = None;
            return;
        }
        if moves.iter().any(|mv| mv.from == Some(point)) {
            self.picked = Some(point);
            return;
        }
        let chosen = self.moves_to(&moves, point);
        match chosen.as_slice() {
            [] => {}
            [only] => {
                self.game.play_human(*only);
            }
            [first, ..] => self.closing = Some((first.from, first.to)),
        }
        self.picked = None;
    }

    /// The pieces the closing move may remove; empty when no mill is waiting.
    fn removable(&self) -> Vec<u8> {
        self.closing.map_or_else(Vec::new, |(from, to)| {
            self.human_moves()
                .iter()
                .filter(|mv| mv.from == from && mv.to == to)
                .filter_map(|mv| mv.remove)
                .collect()
        })
    }

    fn point_rect(layout: &GridLayout, point: u8) -> Rect {
        let (column, row) = COORDINATES[usize::from(point)];
        layout.cell_rect(usize::from(column), usize::from(row))
    }

    /// The center of each point, in point order: the keyboard's targets.
    fn centers(layout: &GridLayout) -> Vec<Pos2> {
        (0..POINTS)
            .map(|point| {
                let (column, row) = COORDINATES[point];
                layout
                    .cell_rect(usize::from(column), usize::from(row))
                    .center()
            })
            .collect()
    }

    /// The point on the cell at `pos`, if that cell has one.
    fn point_at(layout: &GridLayout, pos: Pos2) -> Option<u8> {
        let (column, row) = layout.cell_at(pos)?;
        let place = (u8::try_from(column).ok()?, u8::try_from(row).ok()?);
        let point = COORDINATES.iter().position(|&spot| spot == place)?;
        u8::try_from(point).ok()
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let cell = layout.cell();
        let (wood, ink) = Look::of(ui.ctx()).board.squares(BOARD_WOOD);
        painter.rect_filled(layout.rect(), cell * 0.1, wood);
        let centers = Self::centers(layout);
        paint_lines(painter, &centers, Stroke::new(cell * 0.05, ink));
        for &center in &centers {
            painter.circle_filled(center, cell * 0.1, ink);
        }
        if let Some(mv) = self.game.hint() {
            for point in [mv.from, Some(mv.to), mv.remove].into_iter().flatten() {
                paint_hint(painter, Self::point_rect(layout, point));
            }
        }
        let mills = self.board().mills();
        // The latest move's piece glides from where it was.
        let gliding = self.game.motion(ui).and_then(|(mv, t)| {
            let from = centers[usize::from(mv.from?)];
            Some((mv.to, from.lerp(centers[usize::from(mv.to)], t)))
        });
        for (point, &resting) in (0..).zip(&centers) {
            let Some(owner) = self.board().piece(usize::from(point)) else {
                continue;
            };
            let center = match gliding {
                Some((to, at)) if to == point => at,
                Some(_) | None => resting,
            };
            paint_piece(painter, center, cell, owner);
            if mills & (1 << point) != 0 {
                painter.circle_stroke(center, cell * 0.2, Stroke::new(cell * 0.05, MILL));
            }
        }
        self.paint_choices(painter, &centers, cell);
    }

    /// Ring the piece picked up and dot where it may go, or ring the pieces a mill may
    /// take.
    fn paint_choices(&self, painter: &Painter, centers: &[Pos2], cell: f32) {
        let removable = self.removable();
        if !removable.is_empty() {
            for point in removable {
                let ring = Stroke::new(cell * 0.06, THREAT);
                painter.circle_stroke(centers[usize::from(point)], cell * 0.42, ring);
            }
            return;
        }
        let Some(from) = self.picked else {
            return;
        };
        painter.circle_stroke(
            centers[usize::from(from)],
            cell * 0.42,
            Stroke::new(cell * 0.06, HIGHLIGHT),
        );
        for mv in self.human_moves().iter().filter(|mv| mv.from == Some(from)) {
            painter.circle_filled(centers[usize::from(mv.to)], cell * 0.14, HIGHLIGHT);
        }
    }

    /// A line under the board telling each side's pieces to place and on the board.
    fn piece_counts(&self) -> String {
        let board = self.board();
        let side = |player: u8| {
            let name = PLAYER_NAMES[usize::from(player)];
            let on_board = board.on_board(player);
            match board.in_hand(player) {
                0 => format!("{name}: {on_board} on the board"),
                in_hand => format!("{name}: {in_hand} to place, {on_board} on the board"),
            }
        };
        format!("{}    {}", side(0), side(1))
    }
}

/// Draw the three squares and the four lines joining their midpoints.
fn paint_lines(painter: &Painter, centers: &[Pos2], stroke: Stroke) {
    for ring in centers.as_chunks::<8>().0 {
        let mut corners: Vec<Pos2> = ring.iter().step_by(2).copied().collect();
        corners.push(ring[0]);
        painter.line(corners, stroke);
    }
    for place in (1..8).step_by(2) {
        painter.line_segment([centers[place], centers[place + 16]], stroke);
    }
}

/// A piece as a disc with a rim of the other side's color.
fn paint_piece(painter: &Painter, center: Pos2, cell: f32, owner: u8) {
    let color = PIECE_COLORS[usize::from(owner)];
    let rim = PIECE_COLORS[usize::from(1 - owner)];
    painter.circle(center, cell * 0.34, color, Stroke::new(cell * 0.03, rim));
    painter.circle_stroke(
        center,
        cell * 0.22,
        Stroke::new(cell * 0.02, rim.gamma_multiply(0.5)),
    );
}

impl Game for MorrisGame {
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

    /// Take back the player's last move, and the computer's reply to it.
    fn undo(&mut self) {
        self.game.undo();
        self.picked = None;
        self.closing = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        Cow::Owned(if let winner @ Some(_) = board.winner() {
            self.game.win_status(winner, PLAYER_NAMES)
        } else if board.is_over() {
            format!("Draw: {QUIET_LIMIT} moves with no capture")
        } else if self.game.is_thinking() {
            "The computer is thinking...".to_owned()
        } else if self.closing.is_some() {
            "Mill! Pick a piece to remove".to_owned()
        } else {
            let mover = self.game.turn_status(PLAYER_NAMES);
            let to_move = board.to_move();
            if board.in_hand(to_move) > 0 {
                format!("{mover}: place a piece")
            } else if board.can_fly(to_move) {
                format!("{mover}: three pieces left, so they may fly anywhere")
            } else {
                mover
            }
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
        ui.label(self.piece_counts());

        let layout = GridLayout::fit(ui.available_rect_before_wrap(), GRID, GRID, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let centers = Self::centers(&layout);
        if let Some(point) = self
            .cursor
            .press(ui, &response, &centers)
            .and_then(|press| Self::point_at(&layout, press.pos))
        {
            self.click(point);
        }
        self.paint(ui, &layout);
        let hint = self.game.hint();
        self.cursor.paint(ui, &centers, layout.cell(), |index| {
            let piece = self
                .board()
                .piece(index)
                .map_or("empty", |owner| PLAYER_NAMES[usize::from(owner)]);
            // 24 points, so the index fits in a u8.
            let point = u8::try_from(index).unwrap_or(u8::MAX);
            let picked = if self.picked == Some(point) {
                ", picked up"
            } else {
                ""
            };
            let hinted = if hint.is_some_and(|mv| {
                mv.to == point || mv.from == Some(point) || mv.remove == Some(point)
            }) {
                ", hint"
            } else {
                ""
            };
            let (column, row) = COORDINATES[index];
            format!(
                "Point at column {}, row {}: {piece}{picked}{hinted}",
                column + 1,
                row + 1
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

    fn harness(opponent: Opponent) -> Harness<'static, MorrisGame> {
        let mut harness = Harness::builder().with_size([700.0, 700.0]).build_ui_state(
            |ui, game: &mut MorrisGame| game.ui(ui),
            MorrisGame::new(5, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_point(harness: &mut Harness<'_, MorrisGame>, point: u8) {
        let layout = harness.state().layout.expect("laid out");
        let pos = MorrisGame::point_rect(&layout, point).center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn clicks_place_pieces_in_turn() {
        let mut harness = harness(Opponent::Human);

        click_point(&mut harness, 0);
        click_point(&mut harness, 8);

        let board = *harness.state().board();
        assert_eq!(board.piece(0), Some(0));
        assert_eq!(board.piece(8), Some(1));
        assert_eq!(board.in_hand(0), 8);
        assert_eq!(harness.state().status(), "White to move: place a piece");
    }

    #[test]
    fn a_mill_waits_for_the_piece_to_remove() {
        let mut harness = harness(Opponent::Human);
        // White builds the outer top row; Black places two pieces on the middle ring.
        for point in [0, 8, 1, 10] {
            click_point(&mut harness, point);
        }

        click_point(&mut harness, 2);

        assert_eq!(harness.state().removable(), [8, 10]);
        assert_eq!(harness.state().status(), "Mill! Pick a piece to remove");
        click_point(&mut harness, 10);
        let board = *harness.state().board();
        assert_eq!((board.piece(2), board.piece(10)), (Some(0), None));
        assert_eq!(board.to_move(), 1);
    }

    #[test]
    fn computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_point(&mut harness, 0);
        for _ in 0..600 {
            harness.step();
            if harness.state().board().to_move() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert_eq!(harness.state().board().in_hand(1), 8);
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), Morris::new());
    }

    #[test]
    fn only_cells_with_points_are_clickable() {
        let layout = GridLayout::fit(
            Rect::from_min_size(Pos2::ZERO, eframe::egui::vec2(700.0, 700.0)),
            GRID,
            GRID,
            MAX_CELL,
        );

        let corner = layout.cell_rect(0, 0).center();
        let between = layout.cell_rect(1, 0).center();

        assert_eq!(MorrisGame::point_at(&layout, corner), Some(0));
        assert_eq!(MorrisGame::point_at(&layout, between), None);
    }
}
