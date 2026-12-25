//! Chess board: click to move, promotion choice, move list, PGN copy and the computer.

use std::borrow::Cow;

use eframe::egui::epaint::CircleShape;
use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, UiBuilder, pos2, vec2,
};
use gameforge_core::ai::SearchGame;
use gameforge_core::chess::{BLACK, Chess, Kind, Move, Outcome, Piece, WHITE, square_name};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, convex_shape, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::look::Look;
use crate::stats;

const MAX_CELL: f32 = 80.0;
/// Width of the move list beside the board.
const PANEL_WIDTH: f32 = 190.0;
const LIGHT_SQUARE: Color32 = Color32::from_rgb(238, 217, 181);
const DARK_SQUARE: Color32 = Color32::from_rgb(181, 136, 99);
/// Translucent overlays, premultiplied: each color channel is already scaled by alpha.
const LAST_MOVE_TINT: Color32 = Color32::from_rgba_premultiplied(56, 56, 11, 90);
const SELECTED_TINT: Color32 = Color32::from_rgba_premultiplied(17, 52, 86, 110);
const TARGET_COLOR: Color32 = Color32::from_rgba_premultiplied(9, 26, 9, 110);
const CHECK_TINT: Color32 = Color32::from_rgba_premultiplied(110, 16, 16, 140);
const PIECE_FILL: [Color32; 2] = [
    Color32::from_rgb(250, 248, 240),
    Color32::from_rgb(40, 40, 44),
];
const PIECE_OUTLINE: [Color32; 2] = [
    Color32::from_rgb(30, 30, 30),
    Color32::from_rgb(200, 200, 200),
];
const PLAYER_NAMES: [&str; 2] = ["White", "Black"];
const PROMOTIONS: [Kind; 4] = [Kind::Queen, Kind::Rook, Kind::Bishop, Kind::Knight];

/// One convex part of a piece's silhouette, in a unit square (y grows downward).
#[derive(Debug, Clone, Copy)]
enum Part {
    /// A convex polygon.
    Polygon(&'static [(f32, f32)]),
    /// A circle: center x, center y, radius.
    Circle(f32, f32, f32),
}

const BASE: Part = Part::Polygon(&[(0.22, 0.80), (0.78, 0.80), (0.78, 0.88), (0.22, 0.88)]);
const COLLAR: Part = Part::Polygon(&[(0.30, 0.72), (0.70, 0.72), (0.72, 0.80), (0.28, 0.80)]);
const BODY: Part = Part::Polygon(&[(0.38, 0.56), (0.62, 0.56), (0.68, 0.72), (0.32, 0.72)]);

/// The parts of each piece, drawn as one silhouette.
fn parts(kind: Kind) -> &'static [Part] {
    match kind {
        Kind::Pawn => &[
            Part::Circle(0.5, 0.32, 0.12),
            Part::Polygon(&[(0.43, 0.42), (0.57, 0.42), (0.66, 0.72), (0.34, 0.72)]),
            COLLAR,
            BASE,
        ],
        Kind::Rook => &[
            Part::Polygon(&[(0.28, 0.18), (0.38, 0.18), (0.38, 0.30), (0.28, 0.30)]),
            Part::Polygon(&[(0.45, 0.18), (0.55, 0.18), (0.55, 0.30), (0.45, 0.30)]),
            Part::Polygon(&[(0.62, 0.18), (0.72, 0.18), (0.72, 0.30), (0.62, 0.30)]),
            Part::Polygon(&[(0.28, 0.28), (0.72, 0.28), (0.66, 0.38), (0.34, 0.38)]),
            Part::Polygon(&[(0.35, 0.38), (0.65, 0.38), (0.68, 0.72), (0.32, 0.72)]),
            COLLAR,
            BASE,
        ],
        Kind::Knight => &[
            Part::Polygon(&[
                (0.34, 0.72),
                (0.70, 0.72),
                (0.70, 0.42),
                (0.58, 0.22),
                (0.46, 0.24),
                (0.38, 0.46),
            ]),
            Part::Polygon(&[
                (0.30, 0.30),
                (0.50, 0.22),
                (0.56, 0.36),
                (0.32, 0.52),
                (0.22, 0.46),
            ]),
            Part::Polygon(&[(0.50, 0.25), (0.58, 0.10), (0.63, 0.27)]),
            COLLAR,
            BASE,
        ],
        Kind::Bishop => &[
            Part::Circle(0.5, 0.13, 0.045),
            Part::Polygon(&[
                (0.5, 0.16),
                (0.62, 0.28),
                (0.64, 0.42),
                (0.58, 0.52),
                (0.42, 0.52),
                (0.36, 0.42),
                (0.38, 0.28),
            ]),
            Part::Polygon(&[(0.42, 0.50), (0.58, 0.50), (0.64, 0.72), (0.36, 0.72)]),
            COLLAR,
            BASE,
        ],
        Kind::Queen => &[
            Part::Polygon(&[(0.22, 0.24), (0.30, 0.46), (0.40, 0.46)]),
            Part::Polygon(&[(0.36, 0.18), (0.38, 0.46), (0.48, 0.46)]),
            Part::Polygon(&[(0.50, 0.14), (0.44, 0.46), (0.56, 0.46)]),
            Part::Polygon(&[(0.64, 0.18), (0.52, 0.46), (0.62, 0.46)]),
            Part::Polygon(&[(0.78, 0.24), (0.60, 0.46), (0.70, 0.46)]),
            Part::Circle(0.22, 0.23, 0.035),
            Part::Circle(0.36, 0.17, 0.035),
            Part::Circle(0.50, 0.13, 0.035),
            Part::Circle(0.64, 0.17, 0.035),
            Part::Circle(0.78, 0.23, 0.035),
            Part::Polygon(&[(0.30, 0.44), (0.70, 0.44), (0.64, 0.58), (0.36, 0.58)]),
            BODY,
            COLLAR,
            BASE,
        ],
        Kind::King => &[
            Part::Polygon(&[(0.46, 0.06), (0.54, 0.06), (0.54, 0.30), (0.46, 0.30)]),
            Part::Polygon(&[(0.38, 0.13), (0.62, 0.13), (0.62, 0.20), (0.38, 0.20)]),
            Part::Polygon(&[(0.28, 0.32), (0.72, 0.32), (0.64, 0.58), (0.36, 0.58)]),
            BODY,
            COLLAR,
            BASE,
        ],
    }
}

/// Draw `piece` filling `rect`: every part's outline first, then every part's fill on
/// top, so the inner edges between parts disappear and one outline remains.
fn paint_piece(painter: &Painter, rect: Rect, piece: Piece) {
    let at = |(x, y): (f32, f32)| rect.min + vec2(x, y) * rect.width();
    let size = rect.width();
    let (fill, outline) = (
        PIECE_FILL[usize::from(piece.color)],
        PIECE_OUTLINE[usize::from(piece.color)],
    );
    let stroke = Stroke::new(size * 0.05, outline);
    let shape = |part: &Part, fill: Color32, stroke: Stroke| match *part {
        Part::Polygon(points) => {
            convex_shape(points.iter().copied().map(at).collect(), fill, stroke)
        }
        Part::Circle(x, y, radius) => Shape::Circle(CircleShape {
            center: at((x, y)),
            radius: radius * size,
            fill,
            stroke,
        }),
    };
    let parts = parts(piece.kind);
    painter.extend(parts.iter().map(|part| shape(part, outline, stroke)));
    painter.extend(parts.iter().map(|part| shape(part, fill, Stroke::NONE)));
    let detail = Stroke::new(size * 0.035, outline);
    match piece.kind {
        Kind::Bishop => {
            painter.line_segment([at((0.55, 0.27)), at((0.46, 0.38))], detail);
        }
        Kind::Knight => {
            painter.circle_filled(at((0.44, 0.31)), size * 0.03, outline);
        }
        _ => {}
    }
}

/// Board cell (column, row from the top) of `square`: White at the bottom, or Black when
/// the board is `flipped` (turned half a turn, for a player of Black).
const fn cell_of(square: u8, flipped: bool) -> (usize, usize) {
    let shown = if flipped { 63 - square } else { square };
    ((shown % 8) as usize, 7 - (shown / 8) as usize)
}

/// The square in board cell (`column`, `row`), the board `flipped` or not.
fn square_at(column: usize, row: usize, flipped: bool) -> Option<u8> {
    let shown = u8::try_from((7 - row) * 8 + column).ok()?;
    Some(if flipped { 63 - shown } else { shown })
}

/// The Chess game as hosted by the launcher. The player has White.
#[derive(Debug, Serialize, Deserialize)]
pub struct ChessGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Chess>,
    selected: Option<u8>,
    /// A pawn move to the last rank waiting for the player to pick the new piece.
    promotion: Option<(u8, u8)>,
    layout: Option<GridLayout>,
}

impl ChessGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Chess::new(), opponent, seed),
            selected: None,
            promotion: None,
            layout: None,
        }
    }

    fn chess(&self) -> &Chess {
        self.game.position()
    }

    /// Legal moves from `from` for the person to move (none while the computer thinks).
    fn moves_from(&self, from: u8) -> Vec<Move> {
        if !self.game.awaiting_human() {
            return Vec::new();
        }
        self.chess()
            .legal_moves()
            .into_iter()
            .filter(|mv| mv.from == from)
            .collect()
    }

    /// Handle a click on `square`: select a piece, or move the selected one there.
    fn click(&mut self, square: u8) {
        self.promotion = None;
        if let Some(from) = self.selected {
            let moves: Vec<Move> = self
                .moves_from(from)
                .into_iter()
                .filter(|mv| mv.to == square)
                .collect();
            match moves.as_slice() {
                [mv] => {
                    self.game.play_human(*mv);
                    self.selected = None;
                    return;
                }
                [_, ..] => {
                    self.promotion = Some((from, square));
                    return;
                }
                [] => {}
            }
        }
        let mover = self.chess().position().side_to_move();
        let own = self
            .chess()
            .position()
            .piece(square)
            .is_some_and(|piece| piece.color == mover);
        self.selected = (own && !self.moves_from(square).is_empty()).then_some(square);
    }

    fn promote(&mut self, kind: Kind) {
        let Some((from, to)) = self.promotion.take() else {
            return;
        };
        if let Some(mv) = self
            .moves_from(from)
            .into_iter()
            .find(|mv| mv.to == to && mv.promotion == Some(kind))
        {
            self.game.play_human(mv);
        }
        self.selected = None;
    }

    fn player_name(&self, color: u8) -> Cow<'static, str> {
        match self.game.opponent() {
            Opponent::Computer(difficulty) if color == BLACK => {
                Cow::Owned(format!("Computer ({})", difficulty.name()))
            }
            Opponent::Computer(_) => Cow::Borrowed("You"),
            Opponent::Human | Opponent::Lan => Cow::Borrowed(PLAYER_NAMES[usize::from(color)]),
        }
    }

    /// Whether the board is shown from Black's side: for the player of Black over the
    /// network.
    fn flipped(&self) -> bool {
        self.game.local_side() == Some(BLACK)
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let chess = self.game.shown();
        let position = chess.position();
        let last = chess.moves().last().copied();
        let targets = self
            .selected
            .map(|from| self.moves_from(from))
            .unwrap_or_default();
        let king = Piece {
            color: position.side_to_move(),
            kind: Kind::King,
        };
        let checked_king = position
            .in_check()
            .then(|| (0..64u8).find(|&square| position.piece(square) == Some(king)))
            .flatten();
        let cell = layout.cell_rect(0, 0).width();
        let (light_square, dark_square) = Look::of(ui.ctx())
            .board
            .squares((LIGHT_SQUARE, DARK_SQUARE));
        let flipped = self.flipped();
        let gliding = self.game.motion(ui).map(|(mv, t)| (*mv, t));
        let hint = self.game.hint();
        for square in 0..64u8 {
            let (column, row) = cell_of(square, flipped);
            let rect = layout.cell_rect(column, row);
            let light = (column + row) % 2 == 0;
            painter.rect_filled(rect, 0.0, if light { light_square } else { dark_square });
            if last.is_some_and(|mv| mv.from == square || mv.to == square) {
                painter.rect_filled(rect, 0.0, LAST_MOVE_TINT);
            }
            if self.selected == Some(square) {
                painter.rect_filled(rect, 0.0, SELECTED_TINT);
            }
            if checked_king == Some(square) {
                painter.circle_filled(rect.center(), cell * 0.48, CHECK_TINT);
            }
            if hint.is_some_and(|mv| mv.from == square || mv.to == square) {
                paint_hint(painter, rect);
            }
            if let Some(piece) = position.piece(square)
                && gliding.is_none_or(|(mv, _)| mv.to != square)
            {
                paint_piece(painter, rect, piece);
            }
            if targets.iter().any(|mv| mv.to == square) {
                if position.piece(square).is_some() {
                    painter.circle_stroke(
                        rect.center(),
                        cell * 0.44,
                        Stroke::new(cell * 0.06, TARGET_COLOR),
                    );
                } else {
                    painter.circle_filled(rect.center(), cell * 0.14, TARGET_COLOR);
                }
            }
        }
        if let Some((mv, t)) = gliding
            && let Some(piece) = position.piece(mv.to)
        {
            let at = |square| {
                let (column, row) = cell_of(square, flipped);
                layout.cell_rect(column, row)
            };
            paint_piece(painter, at(mv.from).lerp_towards(&at(mv.to), t), piece);
        }
        // File letters along the bottom edge and rank numbers along the left edge.
        let label_font = FontId::proportional(cell * 0.16);
        for index in 0..8u8 {
            let label_color = |light: bool| if light { dark_square } else { light_square };
            let column = usize::from(index);
            let bottom = layout.cell_rect(column, 7);
            painter.text(
                bottom.right_bottom() - vec2(2.0, 1.0),
                Align2::RIGHT_BOTTOM,
                char::from(b'a' + if flipped { 7 - index } else { index }).to_string(),
                label_font.clone(),
                label_color((column + 7) % 2 == 0),
            );
            let left = layout.cell_rect(0, column);
            painter.text(
                left.left_top() + vec2(2.0, 1.0),
                Align2::LEFT_TOP,
                if flipped { index + 1 } else { 8 - index }.to_string(),
                label_font.clone(),
                label_color(column % 2 == 0),
            );
        }
    }

    /// The numbered move list, whose moves show earlier positions, and the PGN button.
    fn move_list(&mut self, ui: &mut Ui) {
        ui.strong("Moves");
        let chess = self.chess();
        if ui
            .button("Copy PGN")
            .on_hover_text("Copy the game in PGN, the standard chess game format")
            .clicked()
        {
            let pgn = chess.pgn(&self.player_name(WHITE), &self.player_name(BLACK));
            ui.ctx().copy_text(pgn);
        }
        ui.separator();
        self.game
            .move_list(ui, |chess, _| Cow::Borrowed(chess.san_moves()));
    }
}

impl Game for ChessGame {
    fn outcome(&self) -> Option<stats::Outcome> {
        self.game.outcome()
    }

    fn new_game(&mut self) {
        // A network game carries on with the same connection.
        let lan = self.game.take_lan();
        *self = Self::new(random_seed(), self.game.opponent());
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
        self.promotion = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let chess = self.chess();
        if let Some(outcome) = chess.outcome() {
            return Cow::Owned(match outcome {
                Outcome::Checkmate { winner } if self.game.local_side().is_some() => {
                    let name = self.game.side_name(winner, PLAYER_NAMES);
                    if name == "You" {
                        "Checkmate: you win!".to_owned()
                    } else {
                        format!("Checkmate: {} wins.", name.to_lowercase())
                    }
                }
                other => other.to_string(),
            });
        }
        let check = if chess.position().in_check() {
            "Check! "
        } else {
            ""
        };
        Cow::Owned(format!("{check}{}", self.game.turn_status(PLAYER_NAMES)))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(random_seed(), opponent);
        }
        if self.promotion.is_some() {
            let mut chosen = None;
            ui.horizontal(|ui| {
                ui.weak("Promote to:");
                for kind in PROMOTIONS {
                    let name = match kind {
                        Kind::Queen => "Queen",
                        Kind::Rook => "Rook",
                        Kind::Bishop => "Bishop",
                        _ => "Knight",
                    };
                    if ui.button(name).clicked() {
                        chosen = Some(kind);
                    }
                }
            });
            if let Some(kind) = chosen {
                self.promote(kind);
            }
        }
        ui.separator();

        if self.game.poll_computer().is_some() {
            self.selected = None;
        }
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        let area = ui.available_rect_before_wrap();
        let board_area = Rect::from_min_max(area.min, pos2(area.max.x - PANEL_WIDTH, area.max.y));
        let layout = GridLayout::fit(board_area, 8, 8, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some(square) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            .and_then(|(column, row)| square_at(column, row, self.flipped()))
        {
            self.click(square);
        }
        if self.game.is_reviewing() {
            // A piece picked up before looking back cannot move from an earlier position.
            self.selected = None;
        }
        self.paint(ui, &layout);
        let panel = Rect::from_min_max(
            Pos2::new(layout.rect().max.x + 16.0, layout.rect().min.y),
            Pos2::new(area.max.x, layout.rect().max.y),
        );
        ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| self.move_list(ui));
        let position = self.game.shown().position();
        let hint = self.game.hint();
        let flipped = self.flipped();
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                let Some(square) = square_at(index % 8, index / 8, flipped) else {
                    return String::new();
                };
                let piece = position
                    .piece(square)
                    .map_or(Cow::Borrowed("empty"), |piece| {
                        let color = if piece.color == WHITE {
                            "white"
                        } else {
                            "black"
                        };
                        Cow::Owned(format!("{color} {}", piece.kind.name()))
                    });
                let selected = if self.selected == Some(square) {
                    ", picked up"
                } else {
                    ""
                };
                let hinted = match hint {
                    Some(mv) if mv.from == square => ", hint: move this piece",
                    Some(mv) if mv.to == square => ", hint: move here",
                    Some(_) | None => "",
                };
                format!("{}: {piece}{selected}{hinted}", square_name(square))
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(game: ChessGame) -> Harness<'static, ChessGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 760.0])
            .build_ui_state(|ui, game: &mut ChessGame| game.ui(ui), game);
        harness.run_steps(2);
        harness
    }

    fn click_square(harness: &mut Harness<'_, ChessGame>, name: &str) {
        let bytes = name.as_bytes();
        let square = (bytes[1] - b'1') * 8 + (bytes[0] - b'a');
        let (column, row) = cell_of(square, false);
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(column, row)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn cells_and_squares_map_both_ways() {
        for flipped in [false, true] {
            for square in 0..64 {
                let (column, row) = cell_of(square, flipped);
                assert_eq!(square_at(column, row, flipped), Some(square));
            }
        }
        assert_eq!(cell_of(0, false), (0, 7), "a1 is at the bottom left");
        assert_eq!(cell_of(0, true), (7, 0), "and top right for Black");
    }

    #[test]
    fn clicking_a_pawn_and_a_target_plays_the_move() {
        let mut harness = harness(ChessGame::new(1, Opponent::Human));

        click_square(&mut harness, "e2");
        assert!(harness.state().selected.is_some());
        click_square(&mut harness, "e4");

        assert_eq!(harness.state().chess().san_moves(), ["e4"]);
        assert!(harness.state().status().starts_with("Black to move"));
        harness.get_by_label("Copy PGN");
    }

    #[test]
    fn promotion_asks_for_the_piece() {
        let chess = Chess::from_fen("8/4P3/8/8/8/8/k7/4K3 w - - 0 1").expect("valid");
        let mut game = ChessGame::new(1, Opponent::Human);
        game.game = Match::new(chess, Opponent::Human, 1);
        let mut harness = harness(game);

        click_square(&mut harness, "e7");
        click_square(&mut harness, "e8");
        assert!(harness.state().promotion.is_some());
        harness.get_by_label("Knight").click();
        harness.run_steps(2);

        assert_eq!(harness.state().chess().san_moves(), ["e8=N"]);
    }

    #[test]
    fn computer_replies_and_undo_takes_both_back() {
        let mut harness = harness(ChessGame::new(3, Opponent::Computer(Difficulty::Easy)));

        click_square(&mut harness, "d2");
        click_square(&mut harness, "d4");
        for _ in 0..3000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().chess().san_moves().len(), 2);
        assert!(harness.state().status().starts_with("Your turn"));
        harness.state_mut().undo();
        assert_eq!(*harness.state().chess(), Chess::new());
    }
}
