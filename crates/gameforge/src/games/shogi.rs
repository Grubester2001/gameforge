//! Shogi board: pieces on the board and in hand, drops, the promotion choice, the move
//! list and the computer.

use std::borrow::Cow;
use std::f32::consts::PI;

use eframe::egui::epaint::TextShape;
use eframe::egui::{
    Align2, Color32, Context, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use gameforge_core::ai::SearchGame;
use gameforge_core::random_seed;
use gameforge_core::shogi::{
    GOTE, HAND_KINDS, Kind, Move, Outcome, Piece, SENTE, SIZE, Shogi, square_name,
};
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, convex_shape, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::look::{Look, ShogiPieces};
use crate::stats;

const MAX_CELL: f32 = 64.0;
/// Board columns plus one column for each player's hand.
const COLUMNS: usize = SIZE + 2;
/// Hand columns: Gote's on the left (top down), Sente's on the right (bottom up).
const GOTE_HAND_COLUMN: usize = 0;
const SENTE_HAND_COLUMN: usize = SIZE + 1;
const PANEL_WIDTH: f32 = 170.0;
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
const PLAYER_NAMES: [&str; 2] = ["Sente", "Gote"];

/// What the player has picked up: a piece on the board or a piece in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Selection {
    Board(u8),
    Hand(Kind),
}

/// The tile outline in a unit square: a pentagon pointing toward the opponent.
const TILE_POINTS: [(f32, f32); 5] = [
    (0.5, 0.06),
    (0.82, 0.2),
    (0.9, 0.94),
    (0.1, 0.94),
    (0.18, 0.2),
];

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

/// The Shogi game as hosted by the launcher. The player is Sente, at the bottom.
#[derive(Debug, Serialize, Deserialize)]
pub struct ShogiGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Shogi>,
    selected: Option<Selection>,
    /// A move that may or may not promote, waiting for the player's choice.
    promotion: Option<(u8, u8)>,
    layout: Option<GridLayout>,
}

impl ShogiGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Shogi::new(), opponent, seed),
            selected: None,
            promotion: None,
            layout: None,
        }
    }

    fn shogi(&self) -> &Shogi {
        self.game.position()
    }

    /// Legal moves for the current selection (none while the computer thinks).
    fn moves_for(&self, selection: Selection) -> Vec<Move> {
        if !self.game.awaiting_human() {
            return Vec::new();
        }
        self.shogi()
            .legal_moves()
            .into_iter()
            .filter(|&mv| match (selection, mv) {
                (Selection::Board(square), Move::Step { from, .. }) => from == square,
                (Selection::Hand(kind), Move::Drop { kind: dropped, .. }) => dropped == kind,
                _ => false,
            })
            .collect()
    }

    /// What lies under board cell (`column`, `row`): a board square or a hand kind.
    fn hit(column: usize, row: usize) -> Option<Selection> {
        match column {
            GOTE_HAND_COLUMN => HAND_KINDS.get(row).copied().map(Selection::Hand),
            SENTE_HAND_COLUMN => HAND_KINDS.get(SIZE - 1 - row).copied().map(Selection::Hand),
            _ => u8::try_from(row * SIZE + column - 1)
                .ok()
                .map(Selection::Board),
        }
    }

    /// The cell showing `owner`'s hand pieces of `kind`.
    fn hand_cell(owner: u8, kind: Kind) -> (usize, usize) {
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

    fn square_cell(square: u8) -> (usize, usize) {
        let square = usize::from(square);
        (square % SIZE + 1, square / SIZE)
    }

    /// What grid cell `index` (row by row, hands included) shows, for screen readers.
    fn cell_name(&self, index: usize) -> String {
        let position = self.game.shown().position();
        let (column, row) = self.shown((index % COLUMNS, index / COLUMNS));
        let picked = |selection| {
            if self.selected == Some(selection) {
                ", picked up"
            } else {
                ""
            }
        };
        match Self::hit(column, row) {
            Some(Selection::Board(square)) => {
                let piece = position
                    .piece(square)
                    .map_or(Cow::Borrowed("empty"), |piece| {
                        let owner = PLAYER_NAMES[usize::from(piece.owner)];
                        Cow::Owned(format!("{owner} {}", piece.kind.name()))
                    });
                let hinted = if self.game.hint().is_some_and(|mv| touches(mv, square)) {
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

    /// Whether the board is shown from Gote's side: for the player of Gote over the
    /// network.
    fn flipped(&self) -> bool {
        self.game.local_side() == Some(GOTE)
    }

    /// Where cell (`column`, `row`) appears on screen, hands included. Flipping turns the
    /// whole grid half a turn; doing it twice gives back the cell, so the same function
    /// also maps a cell on screen back to the board.
    fn shown(&self, (column, row): (usize, usize)) -> (usize, usize) {
        if self.flipped() {
            (COLUMNS - 1 - column, SIZE - 1 - row)
        } else {
            (column, row)
        }
    }

    /// Handle a click on `target`: pick up a piece, or move the picked one there.
    fn click(&mut self, target: Selection) {
        self.promotion = None;
        if let (Some(selection), Selection::Board(square)) = (self.selected, target) {
            let moves: Vec<Move> = self
                .moves_for(selection)
                .into_iter()
                .filter(|mv| mv.to() == square)
                .collect();
            match moves.as_slice() {
                [mv] => {
                    self.game.play_human(*mv);
                    self.selected = None;
                    return;
                }
                [Move::Step { from, to, .. }, _] => {
                    self.promotion = Some((*from, *to));
                    return;
                }
                _ => {}
            }
        }
        let mover = self.shogi().position().side_to_move();
        let own = match target {
            Selection::Board(square) => self
                .shogi()
                .position()
                .piece(square)
                .is_some_and(|piece| piece.owner == mover),
            Selection::Hand(kind) => {
                let (column, _) = Self::hand_cell(mover, kind);
                let clicked_own_hand = matches!(
                    (mover, column),
                    (SENTE, SENTE_HAND_COLUMN) | (GOTE, GOTE_HAND_COLUMN)
                );
                clicked_own_hand && self.shogi().position().in_hand(mover, kind) > 0
            }
        };
        self.selected = (own && !self.moves_for(target).is_empty()).then_some(target);
    }

    fn promote(&mut self, promote: bool) {
        if let Some((from, to)) = self.promotion.take() {
            self.game.play_human(Move::Step { from, to, promote });
            self.selected = None;
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let shown = self.game.shown();
        let position = shown.position();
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
        Self::paint_grid(painter, board, cell);

        let last = shown.moves().last().copied();
        let targets: Vec<u8> = self
            .selected
            .map(|selection| self.moves_for(selection).iter().map(|mv| mv.to()).collect())
            .unwrap_or_default();
        let mover = position.side_to_move();
        let label_font = FontId::proportional(cell * 0.16);
        let square_rect = |square: u8| {
            let (column, row) = self.shown(Self::square_cell(square));
            layout.cell_rect(column, row)
        };
        // A piece moved on the board glides there; a dropped piece simply appears.
        let gliding = self.game.motion(ui).and_then(|(mv, t)| match *mv {
            Move::Step { from, to, .. } => Some((from, to, t)),
            Move::Drop { .. } => None,
        });
        let hint = self.game.hint();
        for square in 0..u8::try_from(SIZE * SIZE).unwrap_or(0) {
            let (column, row) = Self::square_cell(square);
            let (shown_column, shown_row) = self.shown((column, row));
            let rect = layout.cell_rect(shown_column, shown_row);
            if last.is_some_and(|mv| touches(mv, square)) {
                painter.rect_filled(rect.shrink(1.0), 0.0, LAST_MOVE_TINT);
            }
            if self.selected == Some(Selection::Board(square)) {
                painter.rect_filled(rect.shrink(1.0), 0.0, SELECTED_TINT);
            }
            if hint.is_some_and(|mv| touches(mv, square)) {
                paint_hint(painter, rect);
            }
            if let Some(piece) = position.piece(square) {
                if piece.kind == Kind::King && piece.owner == mover && position.in_check() {
                    painter.circle_filled(rect.center(), cell * 0.46, CHECK_TINT);
                }
                if gliding.is_none_or(|(_, to, _)| to != square) {
                    paint_piece(painter, rect.shrink(cell * 0.04), piece, self.flipped());
                }
            }
            if targets.contains(&square) {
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
        if let Some((from, to, t)) = gliding
            && let Some(piece) = position.piece(to)
        {
            let rect = square_rect(from).lerp_towards(&square_rect(to), t);
            paint_piece(painter, rect.shrink(cell * 0.04), piece, self.flipped());
        }
        self.paint_hands(painter, layout);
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
    fn paint_hands(&self, painter: &Painter, layout: &GridLayout) {
        let position = self.game.shown().position();
        let mover = position.side_to_move();
        let cell = layout.cell_rect(0, 0).width();
        for owner in [SENTE, GOTE] {
            for kind in HAND_KINDS {
                let count = position.in_hand(owner, kind);
                if count == 0 {
                    continue;
                }
                let (column, row) = self.shown(Self::hand_cell(owner, kind));
                let rect = layout.cell_rect(column, row);
                if owner == mover && self.selected == Some(Selection::Hand(kind)) {
                    painter.rect_filled(rect.shrink(cell * 0.08), 2.0, SELECTED_TINT);
                }
                if owner == mover
                    && matches!(self.game.hint(), Some(Move::Drop { kind: dropped, .. }) if dropped == kind)
                {
                    paint_hint(painter, rect);
                }
                let piece = Piece { owner, kind };
                paint_piece(painter, rect.shrink(cell * 0.14), piece, self.flipped());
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
}

/// Whether `mv` leaves or lands on `square`.
fn touches(mv: Move, square: u8) -> bool {
    mv.to() == square || matches!(mv, Move::Step { from, .. } if from == square)
}

impl Game for ShogiGame {
    fn outcome(&self) -> Option<stats::Outcome> {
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
        self.promotion = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let shogi = self.shogi();
        let won = |winner: u8| match self.game.side_name(winner, PLAYER_NAMES) {
            "You" => "you win".to_owned(),
            name => format!("{} wins", name.to_lowercase()),
        };
        if let Some(outcome) = shogi.outcome() {
            return Cow::Owned(match outcome {
                Outcome::Checkmate { winner } if self.game.local_side().is_some() => {
                    format!("Checkmate: {}!", won(winner))
                }
                Outcome::Checkmate { winner } => {
                    format!("Checkmate: {} wins!", PLAYER_NAMES[usize::from(winner)])
                }
                Outcome::PerpetualCheck { winner } if self.game.local_side().is_some() => {
                    format!("Perpetual check: {} by repetition.", won(winner))
                }
                Outcome::PerpetualCheck { winner } => format!(
                    "Perpetual check: {} wins by repetition.",
                    PLAYER_NAMES[usize::from(winner)]
                ),
                Outcome::Repetition => "Draw by fourfold repetition (sennichite).".to_owned(),
            });
        }
        let check = if shogi.position().in_check() {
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
            if let Some(promote) = choice {
                self.promote(promote);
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
        let board_area = Rect::from_min_max(
            area.min + vec2(0.0, 14.0),
            pos2(area.max.x - PANEL_WIDTH, area.max.y),
        );
        let layout = GridLayout::fit(board_area, COLUMNS, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some(target) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            .and_then(|cell| {
                let (column, row) = self.shown(cell);
                Self::hit(column, row)
            })
        {
            self.click(target);
        }
        if self.game.is_reviewing() {
            // A piece picked up before looking back cannot move from an earlier position.
            self.selected = None;
        }
        self.paint(ui, &layout);
        let panel = Rect::from_min_max(
            pos2(layout.rect().max.x + 20.0, layout.rect().min.y),
            pos2(area.max.x, layout.rect().max.y),
        );
        ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| {
            ui.strong("Moves");
            ui.separator();
            self.game
                .move_list(ui, |shogi, _| Cow::Borrowed(shogi.notation()));
        });
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                self.cell_name(index)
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

    #[test]
    fn pieces_fall_back_to_letters_without_the_kanji_font() {
        let mut harness = Harness::new_ui(|_| {});
        harness.run();
        assert_eq!(pieces_written(&harness.ctx), ShogiPieces::English);

        crate::fonts::install(&harness.ctx);
        harness.run();

        assert_eq!(pieces_written(&harness.ctx), ShogiPieces::Both);
    }

    fn harness(opponent: Opponent) -> Harness<'static, ShogiGame> {
        let mut harness = Harness::builder()
            .with_size([1000.0, 760.0])
            .build_ui_state(
                |ui, game: &mut ShogiGame| game.ui(ui),
                ShogiGame::new(2, opponent),
            );
        // The launcher installs the kanji font at startup; this harness has no launcher.
        crate::fonts::install(&harness.ctx);
        harness.run_steps(2);
        harness
    }

    fn click_cell(harness: &mut Harness<'_, ShogiGame>, (column, row): (usize, usize)) {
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
    fn cells_map_to_squares_and_hands() {
        assert_eq!(ShogiGame::hit(1, 0), Some(Selection::Board(0)));
        assert_eq!(ShogiGame::hit(SIZE, SIZE - 1), Some(Selection::Board(80)));
        assert_eq!(
            ShogiGame::hit(GOTE_HAND_COLUMN, 0),
            Some(Selection::Hand(Kind::Pawn))
        );
        assert_eq!(
            ShogiGame::hit(SENTE_HAND_COLUMN, SIZE - 1),
            Some(Selection::Hand(Kind::Pawn))
        );
        assert_eq!(
            ShogiGame::hit(SENTE_HAND_COLUMN, 0),
            None,
            "only seven kinds in hand"
        );
        for kind in HAND_KINDS {
            for owner in [SENTE, GOTE] {
                let (column, row) = ShogiGame::hand_cell(owner, kind);
                assert_eq!(ShogiGame::hit(column, row), Some(Selection::Hand(kind)));
            }
        }
    }

    #[test]
    fn clicking_a_pawn_and_its_target_plays_the_move() {
        let mut harness = harness(Opponent::Human);

        // Sente's pawn on 7g (row 6, column 2) to 7f.
        click_cell(&mut harness, ShogiGame::square_cell(56));
        assert_eq!(harness.state().selected, Some(Selection::Board(56)));
        click_cell(&mut harness, ShogiGame::square_cell(47));

        assert_eq!(harness.state().shogi().notation(), ["P-7f"]);
        assert!(harness.state().status().starts_with("Gote to move"));
    }

    #[test]
    fn a_bishop_trade_offers_promotion_and_then_a_drop() {
        let mut harness = harness(Opponent::Human);
        // 1. P-7f P-3d opens both bishops' diagonals; 2. Bx2b+ takes Gote's bishop.
        for (from, to) in [(56, 47), (24, 33)] {
            click_cell(&mut harness, ShogiGame::square_cell(from));
            click_cell(&mut harness, ShogiGame::square_cell(to));
        }
        click_cell(&mut harness, ShogiGame::square_cell(64));
        click_cell(&mut harness, ShogiGame::square_cell(16));
        assert_eq!(harness.state().promotion, Some((64, 16)));
        harness.get_by_label("Promote").click();
        harness.run_steps(2);
        assert_eq!(
            harness
                .state()
                .shogi()
                .notation()
                .last()
                .map(String::as_str),
            Some("Bx2b+")
        );

        // Gote's silver on 3a takes the horse back, so each side holds a bishop.
        click_cell(&mut harness, ShogiGame::square_cell(6));
        click_cell(&mut harness, ShogiGame::square_cell(16));
        let position = *harness.state().shogi().position();
        assert_eq!(position.in_hand(GOTE, Kind::Bishop), 1);
        assert_eq!(position.in_hand(SENTE, Kind::Bishop), 1);

        // Sente picks the bishop from hand and drops it on 5e.
        click_cell(&mut harness, ShogiGame::hand_cell(SENTE, Kind::Bishop));
        assert_eq!(
            harness.state().selected,
            Some(Selection::Hand(Kind::Bishop))
        );
        click_cell(&mut harness, ShogiGame::square_cell(40));
        assert_eq!(
            harness
                .state()
                .shogi()
                .notation()
                .last()
                .map(String::as_str),
            Some("B*5e")
        );
    }

    #[test]
    fn computer_replies_and_undo_takes_both_back() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_cell(&mut harness, ShogiGame::square_cell(56));
        click_cell(&mut harness, ShogiGame::square_cell(47));
        for _ in 0..3000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().shogi().moves().len(), 2);
        harness.state_mut().undo();
        assert_eq!(*harness.state().shogi(), Shogi::new());
    }

    #[test]
    fn gote_over_the_network_sees_the_board_turned_around() {
        let (_host, guest) = crate::lan::testing::connected_pair();
        let mut game = ShogiGame::new(1, Opponent::Lan);
        game.game.attach_lan(guest);

        assert!(game.flipped());
        // The top-left board cell on screen shows the bottom-right square, 1i.
        let (column, row) = game.shown((1, 0));
        assert_eq!(ShogiGame::hit(column, row), Some(Selection::Board(80)));
        // Gote's own hand moves to the bottom right, where Sente's normally is.
        assert_eq!(
            game.shown(ShogiGame::hand_cell(GOTE, HAND_KINDS[0])).0,
            COLUMNS - 1
        );
        assert!(game.status().starts_with("Waiting for your opponent"));
    }
}
