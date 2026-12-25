//! The chess board shared by Chess and Chess Puzzles: the pieces, the squares with their
//! highlights, screen reader descriptions, and picking a move with clicks.

use std::borrow::Cow;

use eframe::egui::epaint::CircleShape;
use eframe::egui::{Align2, Color32, FontId, Painter, Rect, Shape, Stroke, Ui, vec2};
use gameforge_core::chess::{Kind, Move, Piece, Position, WHITE, square_name};
use serde::{Deserialize, Serialize};

use super::{convex_shape, paint_hint};
use crate::grid::GridLayout;
use crate::look::Look;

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
pub const fn cell_of(square: u8, flipped: bool) -> (usize, usize) {
    let shown = if flipped { 63 - square } else { square };
    ((shown % 8) as usize, 7 - (shown / 8) as usize)
}

/// The square in board cell (`column`, `row`), the board `flipped` or not.
pub fn square_at(column: usize, row: usize, flipped: bool) -> Option<u8> {
    let shown = u8::try_from((7 - row) * 8 + column).ok()?;
    Some(if flipped { 63 - shown } else { shown })
}

/// What the board shows besides the pieces.
#[derive(Debug, Clone, Copy)]
pub struct BoardView<'a> {
    /// The position drawn.
    pub position: &'a Position,
    /// The last move played, tinted.
    pub last: Option<Move>,
    /// The square of the piece picked up.
    pub selected: Option<u8>,
    /// Moves the picked-up piece can make, marked on their target squares.
    pub targets: &'a [Move],
    /// A suggested move, framed.
    pub hint: Option<Move>,
    /// Whether Black is at the bottom.
    pub flipped: bool,
    /// A move being animated and how far along it is, from 0 to 1.
    pub gliding: Option<(Move, f32)>,
}

/// Draw the board: squares, highlights, pieces, and the file and rank labels.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `layout` - The 8 x 8 grid of squares.
/// * `view` - The position and highlights.
pub fn paint_board(ui: &Ui, layout: &GridLayout, view: &BoardView<'_>) {
    let painter = ui.painter();
    let position = view.position;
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
    let flipped = view.flipped;
    for square in 0..64u8 {
        let (column, row) = cell_of(square, flipped);
        let rect = layout.cell_rect(column, row);
        let light = (column + row) % 2 == 0;
        painter.rect_filled(rect, 0.0, if light { light_square } else { dark_square });
        if view
            .last
            .is_some_and(|mv| mv.from == square || mv.to == square)
        {
            painter.rect_filled(rect, 0.0, LAST_MOVE_TINT);
        }
        if view.selected == Some(square) {
            painter.rect_filled(rect, 0.0, SELECTED_TINT);
        }
        if checked_king == Some(square) {
            painter.circle_filled(rect.center(), cell * 0.48, CHECK_TINT);
        }
        if view
            .hint
            .is_some_and(|mv| mv.from == square || mv.to == square)
        {
            paint_hint(painter, rect);
        }
        if let Some(piece) = position.piece(square)
            && view.gliding.is_none_or(|(mv, _)| mv.to != square)
        {
            paint_piece(painter, rect, piece);
        }
        if view.targets.iter().any(|mv| mv.to == square) {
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
    if let Some((mv, t)) = view.gliding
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

/// What a screen reader says for the square in keyboard-cursor cell `index` (row by row
/// from the top left), such as "e4: white pawn, picked up".
#[must_use]
pub fn describe_cell(view: &BoardView<'_>, index: usize) -> String {
    let Some(square) = square_at(index % 8, index / 8, view.flipped) else {
        return String::new();
    };
    let piece = view
        .position
        .piece(square)
        .map_or(Cow::Borrowed("empty"), |piece| {
            let color = if piece.color == WHITE {
                "white"
            } else {
                "black"
            };
            Cow::Owned(format!("{color} {}", piece.kind.name()))
        });
    let selected = if view.selected == Some(square) {
        ", picked up"
    } else {
        ""
    };
    let hinted = match view.hint {
        Some(mv) if mv.from == square => ", hint: move this piece",
        Some(mv) if mv.to == square => ", hint: move here",
        Some(_) | None => "",
    };
    format!("{}: {piece}{selected}{hinted}", square_name(square))
}

/// Picking a move with clicks: a piece, then its target square, then the new piece for a
/// pawn reaching the last rank.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovePicker {
    /// The square of the piece picked up.
    selected: Option<u8>,
    /// A pawn move to the last rank waiting for the new piece to be chosen.
    promotion: Option<(u8, u8)>,
}

impl MovePicker {
    /// The square of the piece picked up.
    #[must_use]
    pub const fn selected(self) -> Option<u8> {
        self.selected
    }

    /// Put down the piece picked up and forget any promotion.
    pub const fn clear(&mut self) {
        self.selected = None;
        self.promotion = None;
    }

    /// The moves in `legal` the picked-up piece can make.
    #[must_use]
    pub fn targets(self, legal: &[Move]) -> Vec<Move> {
        self.selected
            .map(|from| legal.iter().copied().filter(|mv| mv.from == from).collect())
            .unwrap_or_default()
    }

    /// Handle a click on `square`: pick up a piece of the side to move, or move the one
    /// picked up there.
    ///
    /// # Arguments
    ///
    /// * `position` - The position on the board.
    /// * `legal` - The moves allowed now; empty when it is not the player's turn.
    /// * `square` - The square clicked.
    ///
    /// # Returns
    ///
    /// The move to play, once one is complete. A promotion waits for
    /// [`Self::promotion_bar`].
    pub fn click(&mut self, position: &Position, legal: &[Move], square: u8) -> Option<Move> {
        self.promotion = None;
        if let Some(from) = self.selected {
            let mut moves = legal.iter().filter(|mv| mv.from == from && mv.to == square);
            match (moves.next(), moves.next()) {
                (Some(&mv), None) => {
                    self.selected = None;
                    return Some(mv);
                }
                (Some(_), Some(_)) => {
                    self.promotion = Some((from, square));
                    return None;
                }
                (None, _) => {}
            }
        }
        let mover = position.side_to_move();
        let own = position
            .piece(square)
            .is_some_and(|piece| piece.color == mover);
        self.selected = (own && legal.iter().any(|mv| mv.from == square)).then_some(square);
        None
    }

    /// While a promotion waits, show the Queen, Rook, Bishop and Knight buttons.
    ///
    /// # Returns
    ///
    /// The promotion move from `legal` once a piece is chosen.
    pub fn promotion_bar(&mut self, ui: &mut Ui, legal: &[Move]) -> Option<Move> {
        let (from, to) = self.promotion?;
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
        let kind = chosen?;
        self.clear();
        legal
            .iter()
            .copied()
            .find(|mv| mv.from == from && mv.to == to && mv.promotion == Some(kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn a_piece_then_a_target_makes_a_move_and_other_clicks_reselect() {
        let position = Position::default();
        let legal = position.legal_moves();
        let mut picker = MovePicker::default();

        assert_eq!(picker.click(&position, &legal, 12), None, "pick up e2");
        assert_eq!(picker.selected(), Some(12));
        assert_eq!(picker.targets(&legal).len(), 2);
        assert_eq!(
            picker.click(&position, &legal, 52),
            None,
            "e7 is not a target"
        );
        assert_eq!(picker.selected(), None, "and not White's piece");
        picker.click(&position, &legal, 12);
        let mv = picker.click(&position, &legal, 28).expect("e2-e4");

        assert_eq!((mv.from, mv.to), (12, 28));
        assert_eq!(picker.selected(), None);
        assert_eq!(picker.click(&position, &[], 12), None);
        assert_eq!(picker.selected(), None, "nothing to pick up off turn");
    }
}
