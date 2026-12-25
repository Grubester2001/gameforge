//! Spider Solitaire table: suit choice, painting, dealing rows, clicking and dragging runs.

use std::borrow::Cow;

use eframe::egui::{self, Pos2, Rect, Sense, Ui, Vec2, vec2};
use gameforge_core::cards::{Card, Rank};
use gameforge_core::random_seed;
use gameforge_core::spider::{COLUMNS, Hint, MoveError, RUNS, Source, Spider, SuitCount};
use serde::{Deserialize, Serialize};

use crate::card_painter::{paint_card_back, paint_card_face, paint_empty_slot};
use crate::card_table::{
    Drag, TableGrid, column_spot_name, column_spots, fan_column, paint_column, paint_solved,
};
use crate::game::Game;
use crate::games::{HintRequest, paint_hint};
use crate::keyboard::{KeyCursor, Press};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Horizontal offset between the stacked rows left in the stock, as a fraction of card width.
const STOCK_FAN_STEP: f32 = 0.12;

/// Screen positions of every pile, computed fresh each frame from the available area.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TableLayout {
    card: Vec2,
    stock: Rect,
    /// Where each cleared run is shown, filled from the right.
    cleared: [Rect; RUNS],
    /// Where the bottom card of each column sits.
    columns: [Rect; COLUMNS],
    bottom: f32,
}

impl TableLayout {
    fn new(area: Rect) -> Self {
        let grid = TableGrid::new(area, COLUMNS);
        Self {
            card: grid.card,
            stock: grid.slot(0, grid.top_row),
            cleared: std::array::from_fn(|index| grid.slot(COLUMNS - RUNS + index, grid.top_row)),
            columns: std::array::from_fn(|column| grid.slot(column, grid.tableau_top)),
            bottom: area.bottom(),
        }
    }

    /// Rectangles of every card in `column`, bottom card first.
    fn column_cards(&self, game: &Spider, column: usize) -> Vec<Rect> {
        let cards = &game.columns()[column];
        fan_column(
            self.columns[column],
            cards.cards().len(),
            cards.face_down(),
            self.bottom,
        )
    }

    /// The card under `pos` and its top-left corner, if a run starts there.
    fn source_at(&self, game: &Spider, pos: Pos2) -> Option<(Source, Pos2)> {
        (0..COLUMNS).find_map(|column| {
            // Search from the top card down, because later cards are drawn over earlier ones.
            let rects = self.column_cards(game, column);
            let index = rects.iter().rposition(|rect| rect.contains(pos))?;
            let source = Source { column, index };
            game.cards_at(source).ok()?;
            Some((source, rects[index].min))
        })
    }

    /// The column a run dropped at `pos` would land on.
    fn target_at(&self, game: &Spider, pos: Pos2) -> Option<usize> {
        (0..COLUMNS).find(|&column| {
            let base = self.columns[column];
            let last = self.column_cards(game, column).last().copied();
            base.union(last.unwrap_or(base)).contains(pos)
        })
    }

    /// Rectangles of the face-down rows left in the stock, bottom first.
    fn stock_cards(&self, game: &Spider) -> Vec<Rect> {
        (0..game.deals_left())
            .map(|row| {
                #[allow(clippy::cast_precision_loss)] // at most 5 rows
                let shift = vec2(row as f32 * self.card.x * STOCK_FAN_STEP, 0.0);
                self.stock.translate(shift)
            })
            .collect()
    }
}

/// The Spider Solitaire game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct SpiderGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: Spider,
    /// Why the last action was refused, shown in the status bar until the next one.
    #[serde(skip)]
    refusal: Option<MoveError>,
    drag: Option<Drag<Source>>,
    layout: Option<TableLayout>,
    #[serde(skip)]
    hint: HintRequest,
}

impl SpiderGame {
    /// Deal a game from `seed` with `suit_count` suits.
    #[must_use]
    pub fn new(seed: u64, suit_count: SuitCount) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Spider::new(seed, suit_count),
            refusal: None,
            drag: None,
            layout: None,
            hint: HintRequest::default(),
        }
    }

    /// Where the hint frames go: the run to move and the column it goes to, or the stock.
    fn hint_rects(&self, layout: &TableLayout, hint: Hint) -> Vec<Rect> {
        match hint {
            Hint::Deal => vec![layout.stock],
            Hint::Move(source, target) => {
                let run = layout.column_cards(&self.game, source.column);
                let moving = run
                    .get(source.index..)
                    .and_then(|run| Some(run.first()?.union(*run.last()?)));
                let landing = layout
                    .column_cards(&self.game, target)
                    .last()
                    .copied()
                    .unwrap_or(layout.columns[target]);
                moving.into_iter().chain([landing]).collect()
            }
        }
    }

    fn redeal(&mut self, suit_count: SuitCount) {
        *self = Self::new(random_seed(), suit_count);
    }

    /// The spots the keyboard cursor visits: the stock and every face-up card.
    fn targets(&self, layout: &TableLayout) -> Vec<Pos2> {
        let mut targets = vec![layout.stock.center()];
        for column in 0..COLUMNS {
            let face_down = self.game.columns()[column].face_down();
            targets.extend(column_spots(
                &layout.column_cards(&self.game, column),
                face_down,
            ));
        }
        targets
    }

    fn handle_input(
        &mut self,
        response: &egui::Response,
        layout: &TableLayout,
        pointer: Option<Pos2>,
        press: Option<Press>,
    ) {
        self.drag = Drag::begin(response, |pos| layout.source_at(&self.game, pos)).or(self.drag);
        if response.drag_stopped()
            && let (Some(drag), Some(pos)) = (self.drag.take(), pointer)
            && let Some(target) = layout.target_at(&self.game, drag.drop_point(pos, layout.card))
            && target != drag.source.column
        {
            self.refusal = on_ok(self.game.move_cards(drag.source, target), Cue::Card).err();
        }
        if let Some(Press { pos, .. }) = press {
            let on_stock = layout
                .stock_cards(&self.game)
                .iter()
                .chain([&layout.stock])
                .any(|rect| rect.contains(pos));
            if on_stock {
                self.refusal = on_ok(self.game.deal(), Cue::Card).err();
            } else if let Some((source, _)) = layout.source_at(&self.game, pos)
                && let Some(target) = self.game.best_target(source)
            {
                self.refusal = on_ok(self.game.move_cards(source, target), Cue::Card).err();
            }
        }
    }

    fn paint(&self, ui: &Ui, layout: &TableLayout, cursor: Option<Pos2>) {
        let painter = ui.painter();
        let slot_color = ui.visuals().weak_text_color();

        let stock = layout.stock_cards(&self.game);
        if stock.is_empty() {
            paint_empty_slot(painter, layout.stock, slot_color);
        }
        for rect in stock {
            paint_card_back(painter, rect);
        }

        // Cleared runs fill the slots from the right, each shown by its King.
        let first = RUNS - self.game.cleared().len();
        for (index, rect) in layout.cleared.iter().enumerate() {
            match index
                .checked_sub(first)
                .and_then(|run| self.game.cleared().get(run))
            {
                Some(&suit) => paint_card_face(painter, *rect, Card::new(Rank::King, suit)),
                None => paint_empty_slot(painter, *rect, slot_color),
            }
        }

        let lifted = self.drag.map(|drag| drag.source);
        for (column, cards) in self.game.columns().iter().enumerate() {
            let lifted_from = match lifted {
                Some(Source {
                    column: from,
                    index,
                }) if from == column => index,
                _ => cards.cards().len(),
            };
            let rects = layout.column_cards(&self.game, column);
            paint_column(ui, layout.columns[column], &rects, cards, lifted_from);
        }

        // Dragged cards last, so they float above everything else.
        if let (Some(drag), Some(pos)) = (self.drag, cursor)
            && let Ok(cards) = self.game.cards_at(drag.source)
        {
            drag.paint(painter, pos, cards, layout.card);
        }

        if self.game.is_won() {
            paint_solved(painter, ui.max_rect(), layout.card);
        }
    }
}

impl Game for SpiderGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.is_won().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        self.redeal(self.game.suit_count());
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
        let score = self.game.score();
        Cow::Owned(match (self.game.is_won(), self.refusal) {
            (true, _) => format!("Solved in {} moves, score {score}", self.game.moves()),
            (false, Some(refusal)) => format!("Score: {score}    {refusal}"),
            (false, None) => format!(
                "Score: {score}    Moves: {}    Runs cleared: {} of {RUNS}    Deals left: {}",
                self.game.moves(),
                self.game.cleared().len(),
                self.game.deals_left()
            ),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for suit_count in SuitCount::ALL {
                let selected = self.game.suit_count() == suit_count;
                if ui.selectable_label(selected, suit_count.label()).clicked() && !selected {
                    self.redeal(suit_count);
                }
            }
            ui.separator();
            self.hint.button(ui, !self.game.is_won(), self.game.moves());
        });
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area);
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let targets = self.targets(&layout);
        let press = self.cursor.press(ui, &response, &targets);
        self.handle_input(&response, &layout, pointer, press);
        self.paint(ui, &layout, pointer);
        if let Some(hint) = self
            .game
            .hint()
            .filter(|_| self.hint.showing(self.game.moves()))
        {
            for rect in self.hint_rects(&layout, hint) {
                paint_hint(ui.painter(), rect);
            }
        }
        self.cursor
            .paint(ui, &targets, layout.card.x * 0.7, |index| {
                let Some(index) = index.checked_sub(1) else {
                    return format!("Stock: {} deals left", self.game.deals_left());
                };
                let columns = self
                    .game
                    .columns()
                    .iter()
                    .map(|column| (column.cards(), column.face_down()));
                column_spot_name(columns, index).unwrap_or_default()
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(game: SpiderGame) -> Harness<'static, SpiderGame> {
        Harness::builder()
            .with_size([1000.0, 700.0])
            .build_ui_state(|ui, game: &mut SpiderGame| game.ui(ui), game)
    }

    fn layout(harness: &Harness<'_, SpiderGame>) -> TableLayout {
        harness
            .state()
            .layout
            .clone()
            .expect("laid out after the first frame")
    }

    fn click(harness: &mut Harness<'_, SpiderGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn hint_frames_its_cards_until_the_next_move() {
        let mut harness = harness(SpiderGame::new(1, SuitCount::One));
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();

        let state = harness.state();
        assert!(state.hint.showing(0));
        let hint = state.game.hint().expect("a fresh deal has a next step");
        let frames = if hint == Hint::Deal { 1 } else { 2 };
        assert_eq!(state.hint_rects(&layout(&harness), hint).len(), frames);
        harness.state_mut().game.deal().expect("the stock is full");
        harness.run();
        assert!(!harness.state().hint.showing(harness.state().game.moves()));
    }

    #[test]
    fn clicking_the_stock_deals_a_row() {
        let mut harness = harness(SpiderGame::new(1, SuitCount::One));
        harness.run();
        let stock = layout(&harness).stock.center();

        click(&mut harness, stock);

        assert_eq!(harness.state().game.deals_left(), 4);
        assert_eq!(harness.state().game.columns()[9].cards().len(), 6);
    }

    #[test]
    fn clicking_a_top_card_moves_it_when_it_fits() {
        // Find a deal with a legal opening move from one top card.
        let (seed, column) = (0..200)
            .find_map(|seed| {
                let game = Spider::new(seed, SuitCount::One);
                (0..COLUMNS).find_map(|column| {
                    let index = game.columns()[column].cards().len() - 1;
                    game.best_target(Source { column, index })
                        .map(|_| (seed, column))
                })
            })
            .expect("some deal has an opening move");
        let mut harness = harness(SpiderGame::new(seed, SuitCount::One));
        harness.run();
        let top = *layout(&harness)
            .column_cards(&harness.state().game, column)
            .last()
            .expect("column has cards");

        click(&mut harness, top.center());

        assert_eq!(harness.state().game.moves(), 1);
    }

    #[test]
    fn choosing_a_suit_count_deals_a_new_game() {
        let mut harness = harness(SpiderGame::new(1, SuitCount::One));
        harness.run();

        harness.get_by_label("4 suits").click();
        harness.run();

        assert_eq!(harness.state().game.suit_count(), SuitCount::Four);
    }

    #[test]
    fn status_reports_score_and_deals() {
        let game = SpiderGame::new(1, SuitCount::Two);

        assert_eq!(
            game.status(),
            "Score: 500    Moves: 0    Runs cleared: 0 of 8    Deals left: 5"
        );
    }
}
