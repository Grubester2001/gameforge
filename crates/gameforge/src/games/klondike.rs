//! Solitaire (Klondike) table: layout, painting, clicking and dragging cards.

use std::borrow::Cow;

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Ui, Vec2, pos2, vec2};
use gameforge_core::klondike::{COLUMNS, Column, DrawMode, FOUNDATIONS, Klondike, Source, Target};
use gameforge_core::random_seed;

use crate::card_painter::{card_size, paint_card_back, paint_card_face, paint_empty_slot};
use crate::game::Game;

/// Widest a card may be drawn, in points, however large the window.
const MAX_CARD_WIDTH: f32 = 110.0;
/// Fraction of each column's width taken by the card; the rest is the gap.
const CARD_WIDTH_SHARE: f32 = 0.86;
/// Vertical offset between stacked cards, as a fraction of card height.
const FACE_DOWN_STEP: f32 = 0.12;
const FACE_UP_STEP: f32 = 0.28;
/// Horizontal offset between fanned waste cards in Draw 3, as a fraction of card width.
const WASTE_FAN_STEP: f32 = 0.22;
/// Seconds between cards during auto-complete, so the player can follow it.
const AUTO_COMPLETE_INTERVAL: f64 = 0.06;

/// Screen positions of every pile, computed fresh each frame from the available area.
#[derive(Debug, Clone, PartialEq)]
struct TableLayout {
    card: Vec2,
    stock: Rect,
    waste: Rect,
    foundations: [Rect; FOUNDATIONS],
    /// Where the bottom card of each column sits.
    columns: [Rect; COLUMNS],
    bottom: f32,
}

impl TableLayout {
    fn new(area: Rect) -> Self {
        #[allow(clippy::cast_precision_loss)] // COLUMNS is 7
        let column_width = area.width() / COLUMNS as f32;
        let card = card_size((column_width * CARD_WIDTH_SHARE).min(MAX_CARD_WIDTH));
        let gap = column_width - card.x;
        let slot = |column: usize, top: f32| {
            #[allow(clippy::cast_precision_loss)] // column is below 7
            let left = area.left() + gap / 2.0 + column as f32 * column_width;
            Rect::from_min_size(pos2(left, top), card)
        };
        let top_row = area.top() + gap / 2.0;
        let tableau_top = top_row + card.y + gap;
        Self {
            card,
            stock: slot(0, top_row),
            waste: slot(1, top_row),
            foundations: std::array::from_fn(|index| slot(COLUMNS - FOUNDATIONS + index, top_row)),
            columns: std::array::from_fn(|column| slot(column, tableau_top)),
            bottom: area.bottom(),
        }
    }

    /// Rectangles of every card in `column`, bottom card first.
    ///
    /// Face-up cards squeeze closer together when a long column would run off the screen.
    fn column_cards(&self, index: usize, column: &Column) -> Vec<Rect> {
        let count = column.cards().len();
        let face_up = count.saturating_sub(column.face_down());
        let down_step = self.card.y * FACE_DOWN_STEP;
        let mut up_step = self.card.y * FACE_UP_STEP;
        let top = self.columns[index].top();
        if face_up > 1 {
            #[allow(clippy::cast_precision_loss)] // at most 52 cards
            let fitted = (self.bottom - top - self.card.y - column.face_down() as f32 * down_step)
                / (face_up - 1) as f32;
            up_step = up_step.min(fitted.max(self.card.y * 0.1));
        }
        let mut y = top;
        (0..count)
            .map(|position| {
                let rect = Rect::from_min_size(pos2(self.columns[index].left(), y), self.card);
                y += if position < column.face_down() {
                    down_step
                } else {
                    up_step
                };
                rect
            })
            .collect()
    }

    /// Rectangles of the visible waste cards (up to three in Draw 3), bottom first.
    fn waste_cards(&self, game: &Klondike) -> Vec<Rect> {
        let shown = match game.draw_mode() {
            DrawMode::One => 1,
            DrawMode::Three => 3,
        }
        .min(game.waste().len());
        (0..shown)
            .map(|position| {
                #[allow(clippy::cast_precision_loss)] // at most 3
                let shift = vec2(position as f32 * self.card.x * WASTE_FAN_STEP, 0.0);
                self.waste.translate(shift)
            })
            .collect()
    }

    /// The face-up card or run under `pos` that the player may pick up.
    fn source_at(&self, game: &Klondike, pos: Pos2) -> Option<Source> {
        if self
            .waste_cards(game)
            .last()
            .is_some_and(|rect| rect.contains(pos))
        {
            return Some(Source::Waste);
        }
        if let Some(index) = (0..FOUNDATIONS).find(|&index| {
            self.foundations[index].contains(pos) && !game.foundations()[index].is_empty()
        }) {
            return Some(Source::Foundation(index));
        }
        game.tableau()
            .iter()
            .enumerate()
            .find_map(|(column, cards)| {
                // Search from the top card down, because later cards are drawn over earlier ones.
                let rects = self.column_cards(column, cards);
                let index = rects.iter().rposition(|rect| rect.contains(pos))?;
                (index >= cards.face_down()).then_some(Source::Tableau { column, index })
            })
    }

    /// The pile a card dropped at `pos` would land on.
    fn target_at(&self, game: &Klondike, pos: Pos2) -> Option<Target> {
        if let Some(index) = self.foundations.iter().position(|rect| rect.contains(pos)) {
            return Some(Target::Foundation(index));
        }
        (0..COLUMNS)
            .find(|&column| {
                let last = self
                    .column_cards(column, &game.tableau()[column])
                    .last()
                    .copied();
                let span = self.columns[column].union(last.unwrap_or(self.columns[column]));
                span.contains(pos)
            })
            .map(Target::Tableau)
    }
}

/// Cards being dragged: where they came from and where the pointer grabbed them.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    source: Source,
    grab_offset: Vec2,
}

/// The Solitaire game as hosted by the launcher.
#[derive(Debug)]
pub struct KlondikeGame {
    game: Klondike,
    drag: Option<Drag>,
    last_auto_step: f64,
    layout: Option<TableLayout>,
}

impl KlondikeGame {
    /// Deal a game from `seed`.
    #[must_use]
    pub fn new(seed: u64, draw_mode: DrawMode) -> Self {
        Self {
            game: Klondike::new(seed, draw_mode),
            drag: None,
            last_auto_step: 0.0,
            layout: None,
        }
    }

    fn redeal(&mut self, draw_mode: DrawMode) {
        *self = Self::new(random_seed(), draw_mode);
    }

    fn handle_input(
        &mut self,
        response: &egui::Response,
        layout: &TableLayout,
        pointer: Option<Pos2>,
    ) {
        if response.drag_started() {
            // By the time a drag registers the pointer has moved, so pick up the card where
            // the button was first pressed.
            let pressed_at = response.ctx.input(|input| input.pointer.press_origin());
            self.drag = pressed_at.and_then(|pos| {
                let source = layout.source_at(&self.game, pos)?;
                let origin = source_rect(layout, &self.game, source)?.min;
                Some(Drag {
                    source,
                    grab_offset: pos - origin,
                })
            });
        }
        if response.drag_stopped()
            && let (Some(drag), Some(pos)) = (self.drag.take(), pointer)
        {
            // The drop point is the dragged card's center, which feels natural.
            let center = pos - drag.grab_offset + layout.card / 2.0;
            if let Some(target) = layout.target_at(&self.game, center) {
                // An illegal drop just snaps the cards back, so the error is not needed.
                let _ = self.game.move_cards(drag.source, target);
            }
        }
        if response.clicked()
            && let Some(pos) = pointer
        {
            if layout.stock.contains(pos) {
                let _ = self.game.draw();
            } else if let Some(source) = layout.source_at(&self.game, pos)
                && let Some(target) = self.game.best_target(source)
            {
                let _ = self.game.move_cards(source, target);
            }
        }
    }

    fn auto_complete(&mut self, ui: &Ui) {
        if self.drag.is_some() || !self.game.can_auto_complete() {
            return;
        }
        let now = ui.input(|input| input.time);
        if now - self.last_auto_step >= AUTO_COMPLETE_INTERVAL {
            self.game.auto_complete_step();
            self.last_auto_step = now;
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(AUTO_COMPLETE_INTERVAL));
    }

    fn paint(&self, ui: &Ui, layout: &TableLayout, cursor: Option<Pos2>) {
        let painter = ui.painter();
        let slot_color = ui.visuals().weak_text_color();
        let dragged = self.drag.map(|drag| drag.source);

        if self.game.stock().is_empty() {
            paint_empty_slot(painter, layout.stock, slot_color);
        } else {
            paint_card_back(painter, layout.stock);
        }

        let waste_rects = layout.waste_cards(&self.game);
        let waste_top = self.game.waste().len().saturating_sub(waste_rects.len());
        for (rect, card) in waste_rects.iter().zip(&self.game.waste()[waste_top..]) {
            let is_dragged_top = dragged == Some(Source::Waste) && Some(rect) == waste_rects.last();
            if !is_dragged_top {
                paint_card_face(painter, *rect, *card);
            }
        }

        for (index, foundation) in self.game.foundations().iter().enumerate() {
            let rect = layout.foundations[index];
            let lifted = usize::from(dragged == Some(Source::Foundation(index)));
            match foundation.iter().rev().nth(lifted) {
                Some(card) => paint_card_face(painter, rect, *card),
                None => paint_empty_slot(painter, rect, slot_color),
            }
        }

        for (column, cards) in self.game.tableau().iter().enumerate() {
            let rects = layout.column_cards(column, cards);
            if rects.is_empty() {
                paint_empty_slot(painter, layout.columns[column], slot_color);
            }
            let lifted_from = match dragged {
                Some(Source::Tableau {
                    column: from,
                    index,
                }) if from == column => index,
                _ => rects.len(),
            };
            for (position, (rect, card)) in rects.iter().zip(cards.cards()).enumerate() {
                if position >= lifted_from {
                    break;
                }
                if position < cards.face_down() {
                    paint_card_back(painter, *rect);
                } else {
                    paint_card_face(painter, *rect, *card);
                }
            }
        }

        // Dragged cards last, so they float above everything else.
        if let (Some(drag), Some(pos)) = (self.drag, cursor)
            && let Ok(cards) = self.game.cards_at(drag.source)
        {
            let step = layout.card.y * FACE_UP_STEP;
            let origin = pos - drag.grab_offset;
            for (position, card) in cards.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)] // at most 13 cards
                let offset = vec2(0.0, position as f32 * step);
                let rect = Rect::from_min_size(origin + offset, layout.card);
                paint_card_face(painter, rect, *card);
            }
        }

        if self.game.is_won() {
            painter.text(
                ui.max_rect().center(),
                Align2::CENTER_CENTER,
                "Solved!",
                FontId::proportional(layout.card.x * 0.6),
                Color32::from_rgb(240, 196, 64),
            );
        }
    }
}

/// The rectangle of the bottom card that `source` would pick up.
fn source_rect(layout: &TableLayout, game: &Klondike, source: Source) -> Option<Rect> {
    match source {
        Source::Waste => layout.waste_cards(game).last().copied(),
        Source::Foundation(index) => layout.foundations.get(index).copied(),
        Source::Tableau { column, index } => layout
            .column_cards(column, &game.tableau()[column])
            .get(index)
            .copied(),
    }
}

impl Game for KlondikeGame {
    fn new_game(&mut self) {
        self.redeal(self.game.draw_mode());
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        // The Undo button is disabled when there is nothing to undo.
        let _ = self.game.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        if self.game.is_won() {
            Cow::Owned(format!("Solved in {} moves", self.game.moves()))
        } else {
            Cow::Owned(format!(
                "Moves: {}    Stock: {}",
                self.game.moves(),
                self.game.stock().len()
            ))
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (mode, label) in [(DrawMode::One, "Draw 1"), (DrawMode::Three, "Draw 3")] {
                let selected = self.game.draw_mode() == mode;
                if ui.selectable_label(selected, label).clicked() && !selected {
                    self.redeal(mode);
                }
            }
        });
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area);
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let pointer = ui.input(|input| input.pointer.latest_pos());
        self.handle_input(&response, &layout, pointer);
        self.auto_complete(ui);
        self.paint(ui, &layout, pointer);
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    fn harness(game: KlondikeGame) -> Harness<'static, KlondikeGame> {
        Harness::builder()
            .with_size([900.0, 700.0])
            .build_ui_state(|ui, game: &mut KlondikeGame| game.ui(ui), game)
    }

    fn layout(harness: &Harness<'_, KlondikeGame>) -> TableLayout {
        harness
            .state()
            .layout
            .clone()
            .expect("laid out after the first frame")
    }

    fn click(harness: &mut Harness<'_, KlondikeGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn layout_keeps_piles_apart_and_inside_the_area() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(700.0, 500.0));

        let layout = TableLayout::new(area);

        assert!(area.contains_rect(layout.columns[COLUMNS - 1]));
        assert!(!layout.stock.intersects(layout.waste));
        assert!(layout.columns[0].top() > layout.stock.bottom());
        assert!(layout.card.x <= MAX_CARD_WIDTH);
    }

    #[test]
    fn long_columns_squeeze_to_fit_the_area() {
        let layout = TableLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(700.0, 400.0)));
        let game = Klondike::new(1, DrawMode::One);

        let rects = layout.column_cards(6, &game.tableau()[6]);

        assert_eq!(rects.len(), 7);
        assert!(rects.iter().all(|rect| rect.bottom() <= 400.0 + 0.01));
    }

    #[test]
    fn clicking_the_stock_draws_a_card() {
        let mut harness = harness(KlondikeGame::new(1, DrawMode::One));
        harness.run();
        let stock = layout(&harness).stock.center();

        click(&mut harness, stock);

        assert_eq!(harness.state().game.waste().len(), 1);
        assert_eq!(harness.state().game.moves(), 1);
    }

    #[test]
    fn dragging_a_card_onto_a_legal_column_moves_it() {
        // Find a seed whose opening deal has a legal tableau-to-tableau move.
        let (seed, from, to) = (0..500)
            .find_map(|seed| {
                let game = Klondike::new(seed, DrawMode::One);
                (0..COLUMNS).find_map(|from| {
                    let source = Source::Tableau {
                        column: from,
                        index: from,
                    };
                    (0..COLUMNS)
                        .find(|&to| game.can_move(source, Target::Tableau(to)))
                        .map(|to| (seed, from, to))
                })
            })
            .expect("some deal has an opening move");
        let mut harness = harness(KlondikeGame::new(seed, DrawMode::One));
        harness.run();
        let table = layout(&harness);
        let game = &harness.state().game;
        let start = table.column_cards(from, &game.tableau()[from])[from].center();
        let end = table.column_cards(to, &game.tableau()[to])[to].center();

        harness.hover_at(start);
        harness.drag_at(start);
        harness.run();
        harness.hover_at(end);
        harness.run();
        harness.drop_at(end);
        harness.run();

        let game = &harness.state().game;
        assert_eq!(game.tableau()[to].cards().len(), to + 2);
        assert_eq!(game.moves(), 1);
    }

    #[test]
    fn new_game_keeps_the_draw_mode_and_resets_moves() {
        let mut game = KlondikeGame::new(4, DrawMode::Three);
        game.game.draw().expect("draw");

        game.new_game();

        assert_eq!(game.game.draw_mode(), DrawMode::Three);
        assert_eq!(game.game.moves(), 0);
        assert!(!game.can_undo());
    }
}
