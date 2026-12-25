//! Pyramid solitaire table: the pyramid, the stock and waste, picking pairs and hints.

use std::borrow::Cow;

use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2,
};
use gameforge_core::cards::Rank;
use gameforge_core::pyramid::{Hint, MoveError, PYRAMID, Pyramid, Spot, row_and_place};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::{paint_card_back, paint_card_face, paint_empty_slot};
use crate::card_table::{TableGrid, paint_solved};
use crate::game::Game;
use crate::games::{HintRequest, paint_hint};
use crate::keyboard::KeyCursor;
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Card columns the table is split into: the stock and waste, a gap, and the pyramid's
/// seven.
const COLUMNS: usize = 9;
/// The column under the pyramid's point.
const MIDDLE_COLUMN: usize = 5;
/// How far each row sits below the one above, as a share of the card height.
const ROW_STEP: f32 = 0.5;
const SELECTED_COLOR: Color32 = Color32::from_rgb(250, 222, 120);

/// Screen positions of every card, computed fresh each frame from the available area.
#[derive(Debug, Clone, PartialEq)]
struct TableLayout {
    card: Vec2,
    stock: Rect,
    waste: Rect,
    /// Each pyramid card, row by row from the top.
    pyramid: [Rect; PYRAMID],
}

impl TableLayout {
    fn new(area: Rect) -> Self {
        let grid = TableGrid::new(area, COLUMNS);
        let step = grid.card.x + grid.gap;
        let middle = grid.slot(MIDDLE_COLUMN, grid.top_row).center().x;
        Self {
            card: grid.card,
            stock: grid.slot(0, grid.top_row),
            waste: grid.slot(0, grid.tableau_top),
            pyramid: std::array::from_fn(|index| {
                let (row, place) = row_and_place(index);
                #[allow(clippy::cast_precision_loss)] // rows and places are below 7
                let (row, place) = (row as f32, place as f32);
                let center_x = middle + (place - row / 2.0) * step;
                let top = grid.top_row + row * grid.card.y * ROW_STEP;
                Rect::from_min_size(pos2(center_x - grid.card.x / 2.0, top), grid.card)
            }),
        }
    }

    /// Where `spot` is drawn.
    fn rect(&self, spot: Spot) -> Rect {
        match spot {
            Spot::Pyramid(index) => self.pyramid[index],
            Spot::Waste => self.waste,
        }
    }

    /// The card under `pos`: the frontmost pyramid card there, covered or not, or the
    /// waste's top card.
    fn spot_at(&self, game: &Pyramid, pos: Pos2) -> Option<Spot> {
        // Lower rows are drawn over higher ones, so search from the bottom row up.
        (0..PYRAMID)
            .rev()
            .find(|&index| game.pyramid_card(index).is_some() && self.pyramid[index].contains(pos))
            .map(Spot::Pyramid)
            .or_else(|| {
                (self.waste.contains(pos) && !game.waste().is_empty()).then_some(Spot::Waste)
            })
    }
}

/// The Pyramid game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct PyramidGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: Pyramid,
    /// The first card of a pair being picked.
    selected: Option<Spot>,
    /// Why the last pick was refused, shown in the status bar until the next one.
    #[serde(skip)]
    refusal: Option<MoveError>,
    #[serde(skip)]
    layout: Option<TableLayout>,
    #[serde(skip)]
    hint: HintRequest,
}

impl PyramidGame {
    /// Deal a game from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Pyramid::new(seed),
            selected: None,
            refusal: None,
            layout: None,
            hint: HintRequest::default(),
        }
    }

    /// Pick the card at `spot`: remove it if it is a King, otherwise hold it, put it back,
    /// or pair it with the card already held.
    fn pick(&mut self, spot: Spot) {
        self.refusal = None;
        let Some(card) = self.game.available(spot) else {
            self.refusal = Some(MoveError::NotAvailable);
            return;
        };
        if card.rank() == Rank::King {
            self.selected = None;
            self.refusal = on_ok(self.game.remove(spot, None), Cue::Card).err();
            return;
        }
        self.selected = match self.selected {
            Some(held) if held == spot => None,
            Some(held) => match on_ok(self.game.remove(held, Some(spot)), Cue::Card) {
                Ok(()) => None,
                // A card that does not pair becomes the one held, so the next pick can.
                Err(error) => {
                    self.refusal = Some(error);
                    Some(spot)
                }
            },
            None => Some(spot),
        };
    }

    fn draw(&mut self) {
        self.selected = None;
        self.refusal = on_ok(self.game.draw(), Cue::Card).err();
    }

    /// The uncovered pyramid cards, which the keyboard visits after the stock and waste.
    fn uncovered(&self) -> Vec<usize> {
        (0..PYRAMID)
            .filter(|&index| self.game.is_uncovered(index))
            .collect()
    }

    /// The spots the keyboard cursor visits: the stock, the waste and every uncovered card.
    fn targets(layout: &TableLayout, uncovered: &[usize]) -> Vec<Pos2> {
        [layout.stock.center(), layout.waste.center()]
            .into_iter()
            .chain(
                uncovered
                    .iter()
                    .map(|&index| layout.pyramid[index].center()),
            )
            .collect()
    }

    fn paint(&self, ui: &Ui, layout: &TableLayout) {
        let painter = ui.painter();
        let slot_color = ui.visuals().weak_text_color();
        if self.game.stock_len() > 0 {
            paint_card_back(painter, layout.stock);
        } else {
            paint_empty_slot(painter, layout.stock, slot_color);
        }
        match self.game.waste().last() {
            Some(&card) => paint_card_face(painter, layout.waste, card),
            None => paint_empty_slot(painter, layout.waste, slot_color),
        }
        for (index, rect) in layout.pyramid.iter().enumerate() {
            if let Some(card) = self.game.pyramid_card(index) {
                paint_card_face(painter, *rect, card);
            }
        }
        if let Some(spot) = self.selected {
            paint_selected(painter, layout.rect(spot));
        }
        let hint = self
            .game
            .hint()
            .filter(|_| self.hint.showing(self.game.moves()));
        match hint {
            Some(Hint::Draw) => paint_hint(painter, layout.stock),
            Some(Hint::Remove(first, second)) => {
                for spot in std::iter::once(first).chain(second) {
                    paint_hint(painter, layout.rect(spot));
                }
            }
            None => {}
        }
        if self.game.is_won() {
            paint_solved(painter, ui.max_rect(), layout.card);
        }
    }

    /// What a screen reader says for keyboard target `index` (see [`Self::targets`]).
    fn describe(&self, uncovered: &[usize], index: usize) -> String {
        let (spot, name) = match index {
            0 => {
                return format!(
                    "Stock: {} cards, {} redeals left",
                    self.game.stock_len(),
                    self.game.redeals_left()
                );
            }
            1 => (Spot::Waste, Cow::Borrowed("Waste")),
            _ => {
                // Stale for a frame after a removal, so look it up gently.
                let Some(&card_index) = uncovered.get(index - 2) else {
                    return String::new();
                };
                let row = row_and_place(card_index).0 + 1;
                (Spot::Pyramid(card_index), Cow::Owned(format!("Row {row}")))
            }
        };
        let card = self
            .game
            .available(spot)
            .map_or(Cow::Borrowed("empty"), |card| Cow::Owned(card.to_string()));
        let picked = if self.selected == Some(spot) {
            ", picked"
        } else {
            ""
        };
        format!("{name}: {card}{picked}")
    }
}

/// Outline the card held for a pair.
fn paint_selected(painter: &Painter, rect: Rect) {
    let width = rect.width() * 0.06;
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(width, SELECTED_COLOR),
        StrokeKind::Outside,
    );
}

impl Game for PyramidGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.is_won().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        // The Undo button is disabled when there is nothing to undo.
        let _ = self.game.undo();
        self.selected = None;
        self.refusal = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let cleared = self.game.cleared_count();
        if self.game.is_won() {
            return Cow::Owned(format!("Cleared in {} moves!", self.game.moves()));
        }
        if let Some(refusal) = self.refusal {
            return Cow::Owned(refusal.to_string());
        }
        if !self.game.has_move() {
            return Cow::Owned(format!(
                "No moves left, with {cleared} of {PYRAMID} cards cleared. Press New game \
                 for another deal."
            ));
        }
        Cow::Owned(format!(
            "Cleared: {cleared} of {PYRAMID}    Stock: {}    Redeals left: {}",
            self.game.stock_len(),
            self.game.redeals_left()
        ))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.hint
                .button(ui, self.game.has_move(), self.game.moves());
        });
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area);
        let response = ui.allocate_rect(area, Sense::click());
        let uncovered = self.uncovered();
        let targets = Self::targets(&layout, &uncovered);
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            if layout.stock.contains(press.pos) {
                self.draw();
            } else if let Some(spot) = layout.spot_at(&self.game, press.pos) {
                self.pick(spot);
            }
        }
        self.paint(ui, &layout);
        let uncovered = self.uncovered();
        let targets = Self::targets(&layout, &uncovered);
        self.cursor
            .paint(ui, &targets, layout.card.x * 0.7, |index| {
                self.describe(&uncovered, index)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(seed: u64) -> Harness<'static, PyramidGame> {
        let mut harness = Harness::builder().with_size([900.0, 700.0]).build_ui_state(
            |ui, game: &mut PyramidGame| game.ui(ui),
            PyramidGame::new(seed),
        );
        harness.run();
        harness
    }

    fn layout(harness: &Harness<'_, PyramidGame>) -> TableLayout {
        harness
            .state()
            .layout
            .clone()
            .expect("laid out after the first frame")
    }

    fn click(harness: &mut Harness<'_, PyramidGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    /// A seed whose first hint removes something from the pyramid, with that hint.
    fn seed_with_removal() -> (u64, Spot, Option<Spot>) {
        (0..500)
            .find_map(|seed| match Pyramid::new(seed).hint() {
                Some(Hint::Remove(first, second)) => Some((seed, first, second)),
                Some(Hint::Draw) | None => None,
            })
            .expect("some deal starts with a removal")
    }

    #[test]
    fn clicking_a_pair_or_a_king_removes_it() {
        let (seed, first, second) = seed_with_removal();
        let mut harness = harness(seed);
        let layout = layout(&harness);

        click(&mut harness, layout.rect(first).center());
        if let Some(second) = second {
            assert_eq!(harness.state().selected, Some(first));
            click(&mut harness, layout.rect(second).center());
        }

        let state = harness.state();
        assert_eq!(state.game.cleared_count(), 1 + u32::from(second.is_some()));
        assert_eq!(state.selected, None);
    }

    #[test]
    fn covered_cards_are_refused_and_the_stock_draws() {
        let mut harness = harness(1);
        let layout = layout(&harness);

        // The top card's visible part is above the row below it.
        let top = layout.pyramid[0];
        click(&mut harness, pos2(top.center().x, top.top() + 4.0));
        assert_eq!(harness.state().refusal, Some(MoveError::NotAvailable));

        click(&mut harness, layout.stock.center());
        let state = harness.state();
        assert_eq!(state.game.waste().len(), 1);
        assert_eq!(state.refusal, None);
    }

    #[test]
    fn clicking_the_held_card_puts_it_back() {
        let game = Pyramid::new(2);
        let index = (21..PYRAMID)
            .find(|&index| {
                game.pyramid_card(index)
                    .is_some_and(|card| card.rank() != Rank::King)
            })
            .expect("not every bottom card is a King");
        let mut harness = harness(2);
        let center = layout(&harness).pyramid[index].center();

        click(&mut harness, center);
        assert_eq!(harness.state().selected, Some(Spot::Pyramid(index)));
        click(&mut harness, center);
        assert_eq!(harness.state().selected, None);
    }

    #[test]
    fn hint_frames_cards_until_the_next_move_and_readers_hear_the_table() {
        let mut harness = harness(3);

        harness.get_by_label("Hint").click();
        harness.run();
        assert!(harness.state().hint.showing(0));
        harness.get_by_label_contains("Stock: 24 cards");
        harness.get_by_label("Waste: empty");

        harness.state_mut().draw();
        harness.run();
        assert!(!harness.state().hint.showing(harness.state().game.moves()));
    }

    #[test]
    fn status_counts_cards_and_redeals() {
        let game = PyramidGame::new(4);

        assert_eq!(
            game.status(),
            "Cleared: 0 of 28    Stock: 24    Redeals left: 2"
        );
    }
}
