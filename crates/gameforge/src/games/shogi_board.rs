//! The shogi board shared by Shogi and Shogi Lessons: the board and both hands on one
//! grid, the pieces, picking a piece up and choosing whether to promote.
//!
//! The grid has a column for each player's hand beside the board: Gote's on the left (top
//! down) and Sente's on the right (bottom up).

use std::borrow::Cow;
use std::f32::consts::PI;

use eframe::egui::epaint::TextShape;
use eframe::egui::{Align2, Color32, Context, FontId, Painter, Pos2, Rect, Stroke, Ui, pos2, vec2};
use gameforge_core::shogi::{
    GOTE, HAND_KINDS, Kind, Move, Piece, Position, SENTE, SIZE, square_name,
};
use serde::{Deserialize, Serialize};

use super::{convex_shape, paint_hint};
use crate::grid::GridLayout;
use crate::look::{Look, ShogiPieces};

/// Largest square, in points.
pub const MAX_CELL: f32 = 64.0;
/// Board columns plus one column for each player's hand.
pub const COLUMNS: usize = SIZE + 2;
/// The column of Gote's hand.
pub const GOTE_HAND_COLUMN: usize = 0;
/// The column of Sente's hand.
pub const SENTE_HAND_COLUMN: usize = SIZE + 1;
/// The players' names, by player number.
pub const PLAYER_NAMES: [&str; 2] = ["Sente", "Gote"];
const WOOD: Color32 = Color32::from_rgb(222, 184, 116);
const HAND_WOOD: Color32 = Color32::from_rgb(160, 120, 70);
const LINE: Color32 = Color32::from_rgb(60, 40, 20);
const TILE: Color32 = Color32::from_rgb(248, 228, 180);
const TILE_EDGE: Color32 = Color32::from_rgb(90, 60, 30);
const TEXT: Color32 = Color32::from_rgb(20, 20, 20);
const PROMOTED_TEXT: Color32 = Color32::from_rgb(200, 20, 20);
/// Translucent overlays, premultiplied: each color channel is already scaled by alpha.
const LAST_MOVE_TINT: Color32 = Color32::from_rgba_premultiplied(70, 70, 10, 90);
const SELECTED_TINT: Color32 = Color32::from_rgba_premultiplied(17, 52, 86, 110);
const TARGET_COLOR: Color32 = Color32::from_rgba_premultiplied(9, 40, 9, 120);
const CHECK_TINT: Color32 = Color32::from_rgba_premultiplied(110, 16, 16, 140);

/// The tile outline in a unit square: a pentagon pointing toward the opponent.
const TILE_POINTS: [(f32, f32); 5] = [
    (0.5, 0.06),
    (0.82, 0.2),
    (0.9, 0.94),
    (0.1, 0.94),
    (0.18, 0.2),
];

/// What the player has picked up: a piece on the board or a piece in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Selection {
    /// The piece on this square.
    Board(u8),
    /// A piece of this kind from the hand of the side to move.
    Hand(Kind),
}

/// What lies under grid cell (`column`, `row`) as Sente sees the board: a square, or a
/// kind in either player's hand.
#[must_use]
pub fn hit(column: usize, row: usize) -> Option<Selection> {
    match column {
        GOTE_HAND_COLUMN => HAND_KINDS.get(row).copied().map(Selection::Hand),
        SENTE_HAND_COLUMN => HAND_KINDS.get(SIZE - 1 - row).copied().map(Selection::Hand),
        _ => u8::try_from(row * SIZE + column - 1)
            .ok()
            .map(Selection::Board),
    }
}

/// The cell showing `owner`'s hand pieces of `kind`, as Sente sees the board.
#[must_use]
pub fn hand_cell(owner: u8, kind: Kind) -> (usize, usize) {
    let index = HAND_KINDS
        .iter()
        .position(|&held| held == kind)
        .unwrap_or(0);
    if owner == GOTE {
        (GOTE_HAND_COLUMN, index)
    } else {
        (SENTE_HAND_COLUMN, SIZE - 1 - index)
    }
}

/// The cell showing `square`, as Sente sees the board.
#[must_use]
pub const fn square_cell(square: u8) -> (usize, usize) {
    // `as usize` widens a byte, which never loses anything.
    let square = square as usize;
    (square % SIZE + 1, square / SIZE)
}

/// Where cell (`column`, `row`) appears on screen. Flipping turns the whole grid half a
/// turn; doing it twice gives back the cell, so the same function also maps a cell on
/// screen back to the board.
#[must_use]
pub const fn shown(flipped: bool, (column, row): (usize, usize)) -> (usize, usize) {
    if flipped {
        (COLUMNS - 1 - column, SIZE - 1 - row)
    } else {
        (column, row)
    }
}

/// What a click on screen cell `cell` picks for `mover`: a square, or a kind in the
/// mover's own hand. The other player's hand picks nothing.
#[must_use]
pub fn clicked(cell: (usize, usize), flipped: bool, mover: u8) -> Option<Selection> {
    let (column, row) = shown(flipped, cell);
    let own_hand = if mover == SENTE {
        SENTE_HAND_COLUMN
    } else {
        GOTE_HAND_COLUMN
    };
    hit(column, row)
        .filter(|selection| matches!(selection, Selection::Board(_)) || column == own_hand)
}

/// Whether `mv` leaves or lands on `square`.
#[must_use]
pub fn touches(mv: Move, square: u8) -> bool {
    mv.to() == square || matches!(mv, Move::Step { from, .. } if from == square)
}

/// Whether `mv` is a move of the piece `selection` picked up.
fn moves_piece(selection: Selection, mv: Move) -> bool {
    match (selection, mv) {
        (Selection::Board(square), Move::Step { from, .. }) => from == square,
        (Selection::Hand(kind), Move::Drop { kind: dropped, .. }) => dropped == kind,
        (Selection::Board(_), Move::Drop { .. }) | (Selection::Hand(_), Move::Step { .. }) => false,
    }
}

/// How to write the pieces: the choice from Settings, or the letters if no font with the
/// kanji is installed (egui refuses to draw a character no font has).
fn pieces_written(ctx: &Context) -> ShogiPieces {
    let chosen = Look::of(ctx).shogi;
    let has_kanji = || ctx.fonts_mut(|fonts| fonts.has_glyph(&FontId::proportional(16.0), '歩'));
    match chosen {
        ShogiPieces::Japanese | ShogiPieces::Both if !has_kanji() => ShogiPieces::English,
        ShogiPieces::Japanese | ShogiPieces::Both | ShogiPieces::English => chosen,
    }
}

/// Draw `piece` in `rect`: a tile pointing at the opponent, written in red when promoted
/// with its letter, its kanji, or its kanji over a small English name, as chosen in
/// Settings. The far player's pieces are turned around, as on a real board: Gote's, or
/// Sente's when the board is `flipped`.
fn paint_piece(painter: &Painter, rect: Rect, piece: Piece, flipped: bool) {
    let size = rect.width();
    // `!=` on two booleans is "exactly one of them": Gote's pieces, unless flipped.
    let upside_down = (piece.owner == GOTE) != flipped;
    let points: Vec<Pos2> = TILE_POINTS
        .iter()
        .map(|&(x, y)| {
            let y = if upside_down { 1.0 - y } else { y };
            rect.min + vec2(x, y) * size
        })
        .collect();
    painter.add(convex_shape(points, TILE, Stroke::new(1.0, TILE_EDGE)));
    let color = if piece.kind.is_promoted() {
        PROMOTED_TEXT
    } else {
        TEXT
    };
    let kanji = piece.kind.kanji(piece.owner);
    // Each line of writing: its text, its height and how far below the tile's middle its
    // center sits, all as fractions of the tile.
    let lines: &[(&str, f32, f32)] = match pieces_written(painter.ctx()) {
        ShogiPieces::English => &[(piece.kind.unpromoted().symbol(), 0.5, 0.06)],
        ShogiPieces::Japanese => &[(kanji, 0.52, 0.08)],
        ShogiPieces::Both => &[(kanji, 0.4, 0.0), (piece.kind.label(), 0.15, 0.31)],
    };
    for &(text, height, below) in lines {
        let galley =
            painter.layout_no_wrap(text.to_owned(), FontId::proportional(size * height), color);
        // Turned around, "below" points up the screen; the text's own spacing under the
        // letters shifts it by a little more.
        let shift = if upside_down { 0.02 - below } else { below };
        let center = rect.center() + vec2(0.0, shift * size);
        // Text rotates about its top-left corner; half a turn puts that corner
        // bottom-right.
        let (corner, angle) = if upside_down {
            (center + galley.size() / 2.0, PI)
        } else {
            (center - galley.size() / 2.0, 0.0)
        };
        painter.add(TextShape::new(corner, galley, color).with_angle(angle));
    }
}

/// Everything the board shows.
#[derive(Debug, Clone, Copy)]
pub struct ShogiView<'a> {
    /// The position on the board and in the hands.
    pub position: &'a Position,
    /// The last move, tinted.
    pub last: Option<Move>,
    /// The piece picked up.
    pub selected: Option<Selection>,
    /// The moves the picked-up piece can make; their squares are marked.
    pub targets: &'a [Move],
    /// A move to frame as a hint.
    pub hint: Option<Move>,
    /// Whether the board is seen from Gote's side.
    pub flipped: bool,
    /// A piece on its way: from, to and how far along, from 0 to 1.
    pub gliding: Option<(u8, u8, f32)>,
}

/// Draw the board, both hands and the pieces of `view` in `layout`, which has
/// [`COLUMNS`] columns and [`SIZE`] rows.
pub fn paint_board(ui: &Ui, layout: &GridLayout, view: &ShogiView<'_>) {
    let painter = ui.painter();
    let position = view.position;
    let cell = layout.cell_rect(0, 0).width();
    let board = layout
        .cell_rect(1, 0)
        .union(layout.cell_rect(SIZE, SIZE - 1));
    painter.rect_filled(board, 2.0, WOOD);
    for column in [GOTE_HAND_COLUMN, SENTE_HAND_COLUMN] {
        let hand = layout
            .cell_rect(column, 0)
            .union(layout.cell_rect(column, SIZE - 1));
        painter.rect_filled(hand.shrink(cell * 0.08), 4.0, HAND_WOOD);
    }
    paint_grid(painter, board, cell);

    let mover = position.side_to_move();
    let label_font = FontId::proportional(cell * 0.16);
    let square_rect = |square: u8| {
        let (column, row) = shown(view.flipped, square_cell(square));
        layout.cell_rect(column, row)
    };
    for square in 0..u8::try_from(SIZE * SIZE).unwrap_or(0) {
        let (column, row) = square_cell(square);
        let (shown_column, shown_row) = shown(view.flipped, (column, row));
        let rect = layout.cell_rect(shown_column, shown_row);
        if view.last.is_some_and(|mv| touches(mv, square)) {
            painter.rect_filled(rect.shrink(1.0), 0.0, LAST_MOVE_TINT);
        }
        if view.selected == Some(Selection::Board(square)) {
            painter.rect_filled(rect.shrink(1.0), 0.0, SELECTED_TINT);
        }
        if view.hint.is_some_and(|mv| touches(mv, square)) {
            paint_hint(painter, rect);
        }
        if let Some(piece) = position.piece(square) {
            if piece.kind == Kind::King && piece.owner == mover && position.in_check() {
                painter.circle_filled(rect.center(), cell * 0.46, CHECK_TINT);
            }
            if view.gliding.is_none_or(|(_, to, _)| to != square) {
                paint_piece(painter, rect.shrink(cell * 0.04), piece, view.flipped);
            }
        }
        if view.targets.iter().any(|mv| mv.to() == square) {
            painter.circle_filled(rect.center(), cell * 0.12, TARGET_COLOR);
        }
        // File numbers across the top and rank letters down the right side, whichever
        // squares are shown there.
        if shown_row == 0 {
            painter.text(
                rect.center_top() - vec2(0.0, 1.0),
                Align2::CENTER_BOTTOM,
                (SIZE + 1 - column).to_string(),
                label_font.clone(),
                Color32::GRAY,
            );
        }
        if shown_column == SIZE {
            let rank = char::from(b'a' + u8::try_from(row).unwrap_or(0)).to_string();
            painter.text(
                rect.right_top() + vec2(-2.0, 1.0),
                Align2::RIGHT_TOP,
                rank,
                label_font.clone(),
                LINE,
            );
        }
    }
    if let Some((from, to, t)) = view.gliding
        && let Some(piece) = position.piece(to)
    {
        let rect = square_rect(from).lerp_towards(&square_rect(to), t);
        paint_piece(painter, rect.shrink(cell * 0.04), piece, view.flipped);
    }
    paint_hands(painter, layout, view);
}

/// The grid lines and the four star points.
fn paint_grid(painter: &Painter, board: Rect, cell: f32) {
    let line = Stroke::new(1.0, LINE);
    for index in 0..=SIZE {
        #[allow(clippy::cast_precision_loss)] // at most 9
        let offset = index as f32 * cell;
        painter.line_segment(
            [
                pos2(board.left() + offset, board.top()),
                pos2(board.left() + offset, board.bottom()),
            ],
            line,
        );
        painter.line_segment(
            [
                pos2(board.left(), board.top() + offset),
                pos2(board.right(), board.top() + offset),
            ],
            line,
        );
    }
    for (column, row) in [(3, 3), (6, 3), (3, 6), (6, 6)] {
        #[allow(clippy::cast_precision_loss)] // small grid numbers
        let point = board.min + vec2(column as f32, row as f32) * cell;
        painter.circle_filled(point, cell * 0.05, LINE);
    }
}

/// Both players' pieces in hand, with counts above one.
fn paint_hands(painter: &Painter, layout: &GridLayout, view: &ShogiView<'_>) {
    let position = view.position;
    let mover = position.side_to_move();
    let cell = layout.cell_rect(0, 0).width();
    for owner in [SENTE, GOTE] {
        for kind in HAND_KINDS {
            let count = position.in_hand(owner, kind);
            if count == 0 {
                continue;
            }
            let (column, row) = shown(view.flipped, hand_cell(owner, kind));
            let rect = layout.cell_rect(column, row);
            if owner == mover && view.selected == Some(Selection::Hand(kind)) {
                painter.rect_filled(rect.shrink(cell * 0.08), 2.0, SELECTED_TINT);
            }
            if owner == mover
                && matches!(view.hint, Some(Move::Drop { kind: dropped, .. }) if dropped == kind)
            {
                paint_hint(painter, rect);
            }
            let piece = Piece { owner, kind };
            paint_piece(painter, rect.shrink(cell * 0.14), piece, view.flipped);
            if count > 1 {
                painter.text(
                    rect.right_bottom() - vec2(3.0, 2.0),
                    Align2::RIGHT_BOTTOM,
                    count.to_string(),
                    FontId::proportional(cell * 0.24),
                    Color32::WHITE,
                );
            }
        }
    }
}

/// What grid cell `index` (row by row on screen, hands included) shows, for screen
/// readers.
#[must_use]
pub fn describe_cell(view: &ShogiView<'_>, index: usize) -> String {
    let position = view.position;
    let (column, row) = shown(view.flipped, (index % COLUMNS, index / COLUMNS));
    let picked = |selection| {
        if view.selected == Some(selection) {
            ", picked up"
        } else {
            ""
        }
    };
    match hit(column, row) {
        Some(Selection::Board(square)) => {
            let piece = position
                .piece(square)
                .map_or(Cow::Borrowed("empty"), |piece| {
                    let owner = PLAYER_NAMES[usize::from(piece.owner)];
                    Cow::Owned(format!("{owner} {}", piece.kind.name()))
                });
            let hinted = if view.hint.is_some_and(|mv| touches(mv, square)) {
                ", hint"
            } else {
                ""
            };
            let picked = picked(Selection::Board(square));
            format!("{}: {piece}{picked}{hinted}", square_name(square))
        }
        Some(Selection::Hand(kind)) => {
            let owner = if column == GOTE_HAND_COLUMN {
                GOTE
            } else {
                SENTE
            };
            let count = position.in_hand(owner, kind);
            let picked = picked(Selection::Hand(kind));
            let name = PLAYER_NAMES[usize::from(owner)];
            format!("{name} hand: {count} {}{picked}", kind.name())
        }
        None => String::new(),
    }
}

/// Picking a piece up, from the board or the hand, then its square, then whether to
/// promote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovePicker {
    /// The piece picked up.
    selected: Option<Selection>,
    /// A move that may or may not promote, waiting for the player's choice.
    promotion: Option<(u8, u8)>,
}

impl MovePicker {
    /// The piece picked up.
    #[must_use]
    pub const fn selected(self) -> Option<Selection> {
        self.selected
    }

    /// A move waiting for the promotion choice: from and to.
    #[cfg(test)]
    #[must_use]
    pub const fn promotion(self) -> Option<(u8, u8)> {
        self.promotion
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
            .map(|selection| {
                legal
                    .iter()
                    .copied()
                    .filter(|&mv| moves_piece(selection, mv))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Handle a click on `target`: pick up a piece of the side to move, or move the one
    /// picked up there.
    ///
    /// # Arguments
    ///
    /// * `position` - The position on the board.
    /// * `legal` - The moves allowed now; empty when it is not the player's turn.
    /// * `target` - What was clicked, from [`clicked`].
    ///
    /// # Returns
    ///
    /// The move to play, once one is complete. A move that may promote waits for
    /// [`Self::promotion_bar`].
    pub fn click(
        &mut self,
        position: &Position,
        legal: &[Move],
        target: Selection,
    ) -> Option<Move> {
        self.promotion = None;
        if let (Some(selection), Selection::Board(square)) = (self.selected, target) {
            let mut moves = legal
                .iter()
                .filter(|mv| moves_piece(selection, **mv) && mv.to() == square);
            match (moves.next(), moves.next()) {
                (Some(&mv), None) => {
                    self.selected = None;
                    return Some(mv);
                }
                (Some(&Move::Step { from, to, .. }), Some(_)) => {
                    self.promotion = Some((from, to));
                    return None;
                }
                (Some(&Move::Drop { .. }), Some(_)) | (None, _) => {}
            }
        }
        let own = match target {
            Selection::Board(square) => position
                .piece(square)
                .is_some_and(|piece| piece.owner == position.side_to_move()),
            // `clicked` only offers the mover's own hand.
            Selection::Hand(_) => true,
        };
        self.selected = (own && legal.iter().any(|&mv| moves_piece(target, mv))).then_some(target);
        None
    }

    /// While a promotion waits, ask whether to promote.
    ///
    /// # Returns
    ///
    /// The move once the player chooses.
    pub fn promotion_bar(&mut self, ui: &mut Ui) -> Option<Move> {
        let (from, to) = self.promotion?;
        let mut choice = None;
        ui.horizontal(|ui| {
            ui.weak("Promote this piece?");
            if ui.button("Promote").clicked() {
                choice = Some(true);
            }
            if ui.button("Don't promote").clicked() {
                choice = Some(false);
            }
        });
        let promote = choice?;
        self.clear();
        Some(Move::Step { from, to, promote })
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    #[test]
    fn pieces_fall_back_to_letters_without_the_kanji_font() {
        let mut harness = Harness::new_ui(|_| {});
        harness.run();
        assert_eq!(pieces_written(&harness.ctx), ShogiPieces::English);

        crate::fonts::install(&harness.ctx);
        harness.run();

        assert_eq!(pieces_written(&harness.ctx), ShogiPieces::Both);
    }

    #[test]
    fn cells_map_to_squares_and_hands() {
        assert_eq!(hit(1, 0), Some(Selection::Board(0)));
        assert_eq!(hit(SIZE, SIZE - 1), Some(Selection::Board(80)));
        assert_eq!(hit(GOTE_HAND_COLUMN, 0), Some(Selection::Hand(Kind::Pawn)));
        assert_eq!(
            hit(SENTE_HAND_COLUMN, SIZE - 1),
            Some(Selection::Hand(Kind::Pawn))
        );
        assert_eq!(hit(SENTE_HAND_COLUMN, 0), None, "only seven kinds in hand");
        for kind in HAND_KINDS {
            for owner in [SENTE, GOTE] {
                let (column, row) = hand_cell(owner, kind);
                assert_eq!(hit(column, row), Some(Selection::Hand(kind)));
            }
        }
    }

    #[test]
    fn only_the_movers_own_hand_can_be_clicked() {
        let gote_pawn = hand_cell(GOTE, Kind::Pawn);
        let sente_pawn = hand_cell(SENTE, Kind::Pawn);

        assert_eq!(clicked(gote_pawn, false, SENTE), None);
        assert_eq!(
            clicked(sente_pawn, false, SENTE),
            Some(Selection::Hand(Kind::Pawn))
        );
        assert_eq!(
            clicked(gote_pawn, false, GOTE),
            Some(Selection::Hand(Kind::Pawn))
        );
        // Flipped, Gote's hand is drawn where Sente's normally is.
        assert_eq!(
            clicked(shown(true, gote_pawn), true, GOTE),
            Some(Selection::Hand(Kind::Pawn))
        );
    }

    #[test]
    fn the_picker_picks_up_moves_and_asks_about_promotion() {
        let position = Position::from_sfen("4k4/9/9/4S4/9/9/9/9/4K4 b P 1").expect("valid");
        let legal = position.legal_moves();
        let mut picker = MovePicker::default();

        assert_eq!(picker.click(&position, &legal, Selection::Board(4)), None);
        assert_eq!(picker.selected(), None, "Gote's king cannot be picked up");
        picker.click(&position, &legal, Selection::Board(31));
        assert_eq!(picker.selected(), Some(Selection::Board(31)));
        // Three squares into the zone, each with or without promoting, and two back.
        assert_eq!(picker.targets(&legal).len(), 8);
        assert_eq!(picker.click(&position, &legal, Selection::Board(22)), None);
        assert_eq!(picker.promotion(), Some((31, 22)));

        picker.click(&position, &legal, Selection::Hand(Kind::Pawn));
        assert_eq!(picker.promotion(), None);
        let drop = picker.click(&position, &legal, Selection::Board(40));
        assert_eq!(
            drop,
            Some(Move::Drop {
                kind: Kind::Pawn,
                to: 40
            })
        );
        assert_eq!(picker.selected(), None);
        assert_eq!(picker.click(&position, &[], Selection::Board(31)), None);
        assert_eq!(picker.selected(), None, "nothing to pick up off turn");
    }
}
