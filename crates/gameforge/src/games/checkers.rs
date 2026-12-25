//! Checkers board: select a piece, then its destination; forced captures are highlighted.

use std::borrow::Cow;

use eframe::egui::{Color32, Painter, Pos2, Rect, Sense, Stroke, Ui};
use gameforge_core::checkers::{Checkers, Move, Piece, SIZE};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::look::Look;
use crate::stats::Outcome;

const MAX_CELL: f32 = 70.0;
const LIGHT_SQUARE: Color32 = Color32::from_rgb(240, 217, 181);
const DARK_SQUARE: Color32 = Color32::from_rgb(160, 110, 75);
const PIECE_COLORS: [Color32; 2] = [
    Color32::from_rgb(40, 40, 45),
    Color32::from_rgb(235, 225, 205),
];
const PLAYER_NAMES: [&str; 2] = ["Dark", "Light"];
const HIGHLIGHT: Color32 = Color32::from_rgb(66, 135, 245);
const CROWN: Color32 = Color32::from_rgb(240, 196, 64);

/// The Checkers game as hosted by the launcher. The player is Dark and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct CheckersGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Checkers>,
    selected: Option<u8>,
    last_move: Option<Move>,
    layout: Option<GridLayout>,
}

impl CheckersGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Checkers::new(), opponent, seed),
            selected: None,
            last_move: None,
            layout: None,
        }
    }

    fn board(&self) -> &Checkers {
        self.game.position()
    }

    /// The moves a person may make now; empty during the computer's turn.
    fn human_moves(&self) -> Vec<Move> {
        if self.game.awaiting_human() {
            self.board().moves()
        } else {
            Vec::new()
        }
    }

    /// A click on `square`: pick up a movable piece, or move the picked-up piece there.
    fn click(&mut self, square: u8) {
        let moves = self.human_moves();
        if moves.iter().any(|mv| mv.from() == square) {
            self.selected = Some(square);
            return;
        }
        let chosen = self.selected.and_then(|from| {
            moves
                .iter()
                .copied()
                .find(|mv| mv.from() == from && mv.to() == square)
        });
        if let Some(mv) = chosen
            && self.game.play_human(mv)
        {
            self.last_move = Some(mv);
        }
        self.selected = None;
    }

    /// Whether the board is shown from Light's side: for the player of Light over the
    /// network.
    fn flipped(&self) -> bool {
        self.game.local_side() == Some(1)
    }

    /// The square shown in cell `square` (row * 8 + column from the top left), or the
    /// cell showing `square`: turning the board half a turn maps each square to 63 minus
    /// itself, which works both ways.
    fn shown(&self, square: u8) -> u8 {
        if self.flipped() { 63 - square } else { square }
    }

    fn square_rect(&self, layout: &GridLayout, square: u8) -> Rect {
        let index = usize::from(self.shown(square));
        layout.cell_rect(index % SIZE, index / SIZE)
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let cell = layout.cell_rect(0, 0).width();
        let moves = self.human_moves();
        let (light_square, dark_square) = Look::of(ui.ctx())
            .board
            .squares((LIGHT_SQUARE, DARK_SQUARE));
        for square in 0..64u8 {
            let rect = self.square_rect(layout, square);
            let dark = (square / 8 + square % 8) % 2 == 1;
            painter.rect_filled(rect, 0.0, if dark { dark_square } else { light_square });
        }
        if let Some(mv) = self.last_move {
            let centers: Vec<Pos2> = mv
                .path()
                .iter()
                .map(|&square| self.square_rect(layout, square).center())
                .collect();
            painter.line(
                centers,
                Stroke::new(cell * 0.08, HIGHLIGHT.gamma_multiply(0.5)),
            );
        }
        // A hint frames every square of the suggested move's path, jumps included.
        for &square in self.game.hint().iter().flat_map(Move::path) {
            paint_hint(painter, self.square_rect(layout, square));
        }
        // The latest move's piece glides along its path, hop by hop for a multiple jump.
        let gliding = self.game.motion(ui).map(|(mv, t)| {
            let centers: Vec<Pos2> = mv
                .path()
                .iter()
                .map(|&square| self.square_rect(layout, square).center())
                .collect();
            (mv.to(), along(&centers, t))
        });
        for square in 0..64u8 {
            if let Some(piece) = self.board().piece(square) {
                let center = match gliding {
                    Some((to, at)) if to == square => at,
                    _ => self.square_rect(layout, square).center(),
                };
                paint_piece(painter, center, cell, piece);
            }
        }
        let ring = Stroke::new(cell * 0.06, HIGHLIGHT);
        match self.selected {
            Some(from) => {
                let center = self.square_rect(layout, from).center();
                painter.circle_stroke(center, cell * 0.44, ring);
                for mv in moves.iter().filter(|mv| mv.from() == from) {
                    let target = self.square_rect(layout, mv.to()).center();
                    painter.circle_filled(target, cell * 0.14, HIGHLIGHT);
                }
            }
            None => {
                // Ring every piece that can move, so forced captures stand out.
                for from in moves.iter().map(Move::from) {
                    let center = self.square_rect(layout, from).center();
                    painter.circle_stroke(center, cell * 0.44, Stroke::new(cell * 0.03, HIGHLIGHT));
                }
            }
        }
    }
}

/// The point `t` (0.0 to 1.0) of the way along the path through `points`, each hop taking
/// an equal share of the time.
fn along(points: &[Pos2], t: f32) -> Pos2 {
    let hops = points.len().saturating_sub(1);
    if hops == 0 {
        return points.first().copied().unwrap_or_default();
    }
    // Paths have at most a handful of hops, so these conversions are exact.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let (hop, within) = {
        let scaled = t.clamp(0.0, 1.0) * hops as f32;
        let hop = (scaled as usize).min(hops - 1);
        (hop, scaled - hop as f32)
    };
    points[hop].lerp(points[hop + 1], within)
}

/// A piece as a disc with a rim; kings carry a gold crown ring.
fn paint_piece(painter: &Painter, center: Pos2, cell: f32, piece: Piece) {
    let color = PIECE_COLORS[usize::from(piece.owner)];
    let rim = PIECE_COLORS[usize::from(1 - piece.owner)];
    painter.circle(center, cell * 0.38, color, Stroke::new(cell * 0.03, rim));
    painter.circle_stroke(
        center,
        cell * 0.26,
        Stroke::new(cell * 0.02, rim.gamma_multiply(0.5)),
    );
    if piece.king {
        painter.circle_stroke(center, cell * 0.18, Stroke::new(cell * 0.07, CROWN));
    }
}

impl Game for CheckersGame {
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

    fn undo(&mut self) {
        self.game.undo();
        self.selected = None;
        self.last_move = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        Cow::Owned(if board.is_draw() {
            "Draw: 40 moves each with no capture or man moved".to_owned()
        } else if let winner @ Some(_) = board.winner() {
            self.game.win_status(winner, PLAYER_NAMES)
        } else if self.game.is_thinking() {
            "The computer is thinking...".to_owned()
        } else {
            let mover = self.game.turn_status(PLAYER_NAMES);
            let must_capture = board.moves().first().is_some_and(Move::is_capture);
            if must_capture {
                format!("{mover}: you must capture")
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

        if let Some(mv) = self.game.poll_computer() {
            self.last_move = Some(mv);
        }
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        let layout = GridLayout::fit(ui.available_rect_before_wrap(), SIZE, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            && let Ok(square) = u8::try_from(y * SIZE + x)
        {
            self.click(self.shown(square));
        }
        self.paint(ui, &layout);
        let hint = self.game.hint();
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                // 64 squares, so the index fits in a u8.
                let square = self.shown(u8::try_from(index).unwrap_or(u8::MAX));
                let place = layout.place_name(index);
                if (square / 8 + square % 8).is_multiple_of(2) {
                    return format!("{place}: light square, not used");
                }
                let piece = self
                    .board()
                    .piece(square)
                    .map_or(Cow::Borrowed("empty"), |piece| {
                        let owner = PLAYER_NAMES[usize::from(piece.owner)];
                        let kind = if piece.king { "king" } else { "piece" };
                        Cow::Owned(format!("{owner} {kind}"))
                    });
                let picked = if self.selected == Some(square) {
                    ", picked up"
                } else {
                    ""
                };
                let hinted = if hint.is_some_and(|mv| mv.path().contains(&square)) {
                    ", hint"
                } else {
                    ""
                };
                format!("{place}: {piece}{picked}{hinted}")
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, CheckersGame> {
        let mut harness = Harness::builder().with_size([700.0, 640.0]).build_ui_state(
            |ui, game: &mut CheckersGame| game.ui(ui),
            CheckersGame::new(5, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_square(harness: &mut Harness<'_, CheckersGame>, square: u8) {
        let pos = harness
            .state()
            .square_rect(&harness.state().layout.expect("laid out"), square)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    /// Row 5, column 0: a Dark man that may step to row 4, column 1.
    const FROM: u8 = 40;
    const TO: u8 = 33;

    #[test]
    fn select_then_click_a_destination_moves() {
        let mut harness = harness(Opponent::Human);

        click_square(&mut harness, FROM);
        assert_eq!(harness.state().selected, Some(FROM));
        click_square(&mut harness, TO);

        let board = harness.state().board();
        assert_eq!(board.piece(FROM), None);
        assert_eq!(
            board.piece(TO),
            Some(Piece {
                owner: 0,
                king: false
            })
        );
        assert_eq!(harness.state().status(), "Light to move");
    }

    #[test]
    fn clicking_elsewhere_drops_the_selection() {
        let mut harness = harness(Opponent::Human);

        click_square(&mut harness, FROM);
        click_square(&mut harness, 0);

        assert_eq!(harness.state().selected, None);
        assert_eq!(*harness.state().board(), Checkers::new());
    }

    #[test]
    fn computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_square(&mut harness, FROM);
        click_square(&mut harness, TO);
        for _ in 0..1000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().board().to_move(), 0);
        assert!(
            harness
                .state()
                .last_move
                .is_some_and(|mv| mv.from() != FROM)
        );
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), Checkers::new());
    }

    #[test]
    fn light_over_the_network_sees_the_board_turned_around() {
        let (host, guest) = crate::lan::testing::connected_pair();
        let mut light = CheckersGame::new(1, Opponent::Lan);
        light.game.attach_lan(guest);
        let mut dark = CheckersGame::new(1, Opponent::Lan);
        dark.game.attach_lan(host);
        let layout = GridLayout::fit(
            Rect::from_min_size(Pos2::ZERO, eframe::egui::vec2(400.0, 400.0)),
            8,
            8,
            50.0,
        );

        assert!(light.flipped() && !dark.flipped());
        assert_eq!(light.square_rect(&layout, 63), dark.square_rect(&layout, 0));
        assert!(light.status().starts_with("Waiting for your opponent"));
    }
}
