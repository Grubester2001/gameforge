//! Three Peaks solitaire table: the peaks, the stock and waste, plays and hints.

use std::borrow::Cow;

use eframe::egui::{Pos2, Rect, Sense, Ui, Vec2, pos2};
use gameforge_core::peaks::{Hint, MoveError, PEAKS, PLACES, Peaks, ROWS};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::{paint_card_back, paint_card_face, paint_empty_slot};
use crate::card_table::{TableGrid, paint_solved};
use crate::game::Game;
use crate::games::{HintRequest, paint_hint};
use crate::keyboard::KeyCursor;
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Card columns across the bottom row of the peaks.
const COLUMNS: usize = 10;
/// The columns of the stock and the waste, side by side below the middle of the peaks.
const STOCK_COLUMN: usize = 4;
const WASTE_COLUMN: usize = 5;
/// How far each row sits below the one above, as a share of the card height.
const ROW_STEP: f32 = 0.5;

/// Screen positions of every card, computed fresh each frame from the available area.
#[derive(Debug, Clone, PartialEq)]
struct TableLayout {
    card: Vec2,
    stock: Rect,
    waste: Rect,
    /// Each peak card, in [`PLACES`] order.
    peaks: [Rect; PEAKS],
}

impl TableLayout {
    fn new(area: Rect) -> Self {
        let grid = TableGrid::new(area, COLUMNS);
        let left = grid.slot(0, grid.top_row).left();
        let half_step = f32::midpoint(grid.card.x, grid.gap);
        #[allow(clippy::cast_precision_loss)] // a handful of rows
        let below = grid.top_row + (ROWS - 1) as f32 * grid.card.y * ROW_STEP + grid.card.y;
        let stock_top = below + grid.gap;
        Self {
            card: grid.card,
            stock: grid.slot(STOCK_COLUMN, stock_top),
            waste: grid.slot(WASTE_COLUMN, stock_top),
            peaks: std::array::from_fn(|index| {
                let (row, x) = PLACES[index];
                #[allow(clippy::cast_precision_loss)] // rows and places are small
                let (row, x) = (row as f32, x as f32);
                let top = grid.top_row + row * grid.card.y * ROW_STEP;
                Rect::from_min_size(pos2(left + x * half_step, top), grid.card)
            }),
        }
    }

    /// The frontmost peak card under `pos`, face up or down.
    fn card_at(&self, game: &Peaks, pos: Pos2) -> Option<usize> {
        // Lower rows are drawn over higher ones, so search from the bottom row up.
        (0..PEAKS)
            .rev()
            .find(|&index| game.card(index).is_some() && self.peaks[index].contains(pos))
    }
}

/// The Three Peaks game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct PeaksGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: Peaks,
    /// Why the last play was refused, shown in the status bar until the next one.
    #[serde(skip)]
    refusal: Option<MoveError>,
    #[serde(skip)]
    layout: Option<TableLayout>,
    #[serde(skip)]
    hint: HintRequest,
}

impl PeaksGame {
    /// Deal a game from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Peaks::new(seed),
            refusal: None,
            layout: None,
            hint: HintRequest::default(),
        }
    }

    /// Act on a press at `pos`: turn a stock card or play a peak card.
    fn press(&mut self, layout: &TableLayout, pos: Pos2) {
        let result = if layout.stock.contains(pos) {
            self.game.draw()
        } else if let Some(index) = layout.card_at(&self.game, pos) {
            self.game.play(index)
        } else {
            return;
        };
        self.refusal = on_ok(result, Cue::Card).err();
    }

    /// The face-up peak cards, which the keyboard visits after the stock and waste.
    fn uncovered(&self) -> Vec<usize> {
        (0..PEAKS)
            .filter(|&index| self.game.is_uncovered(index))
            .collect()
    }

    /// The spots the keyboard cursor visits: the stock, the waste and every face-up card.
    fn targets(layout: &TableLayout, uncovered: &[usize]) -> Vec<Pos2> {
        [layout.stock.center(), layout.waste.center()]
            .into_iter()
            .chain(uncovered.iter().map(|&index| layout.peaks[index].center()))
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
        if let Some(card) = self.game.waste_card() {
            paint_card_face(painter, layout.waste, card);
        }
        for (index, rect) in layout.peaks.iter().enumerate() {
            match self.game.card(index) {
                Some(card) if self.game.is_uncovered(index) => {
                    paint_card_face(painter, *rect, card);
                }
                Some(_) => paint_card_back(painter, *rect),
                None => {}
            }
        }
        match self
            .game
            .hint()
            .filter(|_| self.hint.showing(self.game.moves()))
        {
            Some(Hint::Play(index)) => paint_hint(painter, layout.peaks[index]),
            Some(Hint::Draw) => paint_hint(painter, layout.stock),
            None => {}
        }
        if self.game.is_won() {
            paint_solved(painter, ui.max_rect(), layout.card);
        }
    }

    /// What a screen reader says for keyboard target `index` (see [`Self::targets`]).
    fn describe(&self, uncovered: &[usize], index: usize) -> String {
        match index {
            0 => format!("Stock: {} cards", self.game.stock_len()),
            1 => self
                .game
                .waste_card()
                .map_or_else(String::new, |card| format!("Waste: {card}")),
            _ => {
                // Stale for a frame after a play, so look it up gently.
                let Some((&card_index, card)) = uncovered
                    .get(index - 2)
                    .and_then(|card_index| Some((card_index, self.game.card(*card_index)?)))
                else {
                    return String::new();
                };
                let row = PLACES[card_index].0 + 1;
                let plays = if self.game.can_play(card_index) {
                    ", plays"
                } else {
                    ""
                };
                format!("Row {row}: {card}{plays}")
            }
        }
    }
}

impl Game for PeaksGame {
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
        self.refusal = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let (score, cleared) = (self.game.score(), self.game.cleared_count());
        Cow::Owned(if self.game.is_won() {
            format!("All three peaks cleared! Score {score}")
        } else if let Some(refusal) = self.refusal {
            refusal.to_string()
        } else if self.game.hint().is_none() {
            format!(
                "No moves left, with {cleared} of {PEAKS} cards cleared and a score of \
                 {score}. Press New game for another deal."
            )
        } else {
            format!(
                "Score: {score}    Run: {}    Cleared: {cleared} of {PEAKS}    Stock: {}",
                self.game.run(),
                self.game.stock_len()
            )
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let playing = self.game.hint().is_some();
            self.hint.button(ui, playing, self.game.moves());
        });
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area);
        let response = ui.allocate_rect(area, Sense::click());
        let targets = Self::targets(&layout, &self.uncovered());
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            self.press(&layout, press.pos);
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

    fn harness(seed: u64) -> Harness<'static, PeaksGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 650.0])
            .build_ui_state(|ui, game: &mut PeaksGame| game.ui(ui), PeaksGame::new(seed));
        harness.run();
        harness
    }

    fn layout(harness: &Harness<'_, PeaksGame>) -> TableLayout {
        harness
            .state()
            .layout
            .clone()
            .expect("laid out after the first frame")
    }

    fn click(harness: &mut Harness<'_, PeaksGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn clicking_a_card_that_plays_moves_it_to_the_waste() {
        let (seed, index) = (0..500)
            .find_map(|seed| match Peaks::new(seed).hint() {
                Some(Hint::Play(index)) => Some((seed, index)),
                Some(Hint::Draw) | None => None,
            })
            .expect("some deal starts with a play");
        let mut harness = harness(seed);
        let card = harness.state().game.card(index);

        let center = layout(&harness).peaks[index].center();
        click(&mut harness, center);

        let state = harness.state();
        assert_eq!(state.game.waste_card(), card);
        assert_eq!(state.game.score(), 1);
    }

    #[test]
    fn covered_cards_are_refused_and_the_stock_turns() {
        let mut harness = harness(1);
        let layout = layout(&harness);
        let top = layout.peaks[0];

        click(&mut harness, pos2(top.center().x, top.top() + 4.0));
        assert_eq!(harness.state().refusal, Some(MoveError::Covered));

        click(&mut harness, layout.stock.center());
        let state = harness.state();
        assert_eq!(state.game.stock_len(), 22);
        assert_eq!(state.refusal, None);
    }

    #[test]
    fn hint_shows_until_the_next_move_and_readers_hear_the_table() {
        let mut harness = harness(2);

        harness.get_by_label("Hint").click();
        harness.run();
        assert!(harness.state().hint.showing(0));
        harness.get_by_label("Stock: 23 cards");
        harness.get_by_label_contains("Waste: ");

        harness.state_mut().game.draw().expect("a full stock");
        harness.run();
        assert!(!harness.state().hint.showing(harness.state().game.moves()));
    }

    #[test]
    fn status_shows_score_run_and_stock() {
        let game = PeaksGame::new(4);

        assert_eq!(
            game.status(),
            "Score: 0    Run: 0    Cleared: 0 of 28    Stock: 23"
        );
    }
}
