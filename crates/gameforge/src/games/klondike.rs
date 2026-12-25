//! Solitaire (Klondike) table: layout, painting, clicking and dragging cards.

use std::borrow::Cow;

use eframe::egui::{self, Pos2, Rect, Sense, Ui, Vec2, vec2};
use gameforge_core::klondike::{
    COLUMNS, Column, DrawMode, FOUNDATIONS, Hint, Klondike, Scoring, Source, Target,
};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::{paint_card_back, paint_empty_slot};
use crate::card_table::{
    AUTO_COMPLETE_INTERVAL, CardSlides, Drag, TableGrid, column_spot_name, column_spots,
    fan_column, paint_solved,
};
use crate::game::Game;
use crate::games::{HintRequest, Pacer, paint_hint};
use crate::keyboard::{KeyCursor, Press};
use crate::sound::{self, Cue, on_ok};
use crate::stats::Outcome;

/// Horizontal offset between fanned waste cards in Draw 3, as a fraction of card width.
const WASTE_FAN_STEP: f32 = 0.22;

/// Screen positions of every pile, computed fresh each frame from the available area.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
        let grid = TableGrid::new(area, COLUMNS);
        Self {
            card: grid.card,
            stock: grid.slot(0, grid.top_row),
            waste: grid.slot(1, grid.top_row),
            foundations: std::array::from_fn(|index| {
                grid.slot(COLUMNS - FOUNDATIONS + index, grid.top_row)
            }),
            columns: std::array::from_fn(|column| grid.slot(column, grid.tableau_top)),
            bottom: area.bottom(),
        }
    }

    /// Rectangles of every card in `column`, bottom card first.
    fn column_cards(&self, index: usize, column: &Column) -> Vec<Rect> {
        fan_column(
            self.columns[index],
            column.cards().len(),
            column.face_down(),
            self.bottom,
        )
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

/// The Solitaire game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct KlondikeGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: Klondike,
    /// The seed that dealt this game.
    seed: u64,
    drag: Option<Drag<Source>>,
    auto_complete: Pacer,
    layout: Option<TableLayout>,
    /// Cards sliding to where they were moved. Not saved.
    #[serde(skip)]
    slides: CardSlides,
    #[serde(skip)]
    hint: HintRequest,
    /// Money won or lost in earlier Vegas deals of this run of Vegas games.
    #[serde(default)]
    vegas_banked: i32,
}

/// `amount` as money, such as "$15" or "-$37".
fn money(amount: i32) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    format!("{sign}${}", amount.unsigned_abs())
}

impl KlondikeGame {
    /// Deal a game from `seed`, with standard scoring.
    #[must_use]
    pub fn new(seed: u64, draw_mode: DrawMode) -> Self {
        Self::from_game(seed, Klondike::new(seed, draw_mode))
    }

    /// Host `game`, dealt from `seed`.
    fn from_game(seed: u64, game: Klondike) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game,
            seed,
            drag: None,
            auto_complete: Pacer::default(),
            layout: None,
            slides: CardSlides::default(),
            hint: HintRequest::default(),
            vegas_banked: 0,
        }
    }

    /// Deal a new game. Under Vegas scoring the money from this deal carries over to the
    /// next; any change of scoring starts afresh.
    fn redeal(&mut self, draw_mode: DrawMode, scoring: Scoring) {
        let banked = match (self.game.scoring(), scoring) {
            (Scoring::Vegas, Scoring::Vegas) => self.vegas_banked + self.game.score(),
            (Scoring::Standard | Scoring::Vegas, _) => 0,
        };
        let seed = random_seed();
        *self = Self::from_game(seed, Klondike::new(seed, draw_mode).with_scoring(scoring));
        self.vegas_banked = banked;
    }

    /// The spots the keyboard cursor visits: stock, waste, foundations and face-up cards.
    fn targets(&self, layout: &TableLayout) -> Vec<Pos2> {
        let mut targets = vec![layout.stock.center()];
        targets.extend(layout.waste_cards(&self.game).last().map(Rect::center));
        targets.extend(layout.foundations.iter().map(Rect::center));
        for (index, column) in self.game.tableau().iter().enumerate() {
            let rects = layout.column_cards(index, column);
            targets.extend(column_spots(&rects, column.face_down()));
        }
        targets
    }

    /// What keyboard spot `index` (as [`Self::targets`] lists them) shows, for screen
    /// readers.
    fn spot_name(&self, index: usize) -> String {
        let game = &self.game;
        if index == 0 {
            return match game.stock().len() {
                0 => "Stock: empty, press to turn the waste over".to_owned(),
                count => format!("Stock: {count} cards"),
            };
        }
        let mut index = index - 1;
        if let Some(top) = game.waste().last() {
            if index == 0 {
                return format!("Waste: {top}");
            }
            index -= 1;
        }
        if let Some(pile) = game.foundations().get(index) {
            return match pile.last() {
                Some(top) => format!("Foundation {}: {top}", index + 1),
                None => format!("Foundation {}: empty", index + 1),
            };
        }
        let columns = game
            .tableau()
            .iter()
            .map(|column| (column.cards(), column.face_down()));
        column_spot_name(columns, index - game.foundations().len()).unwrap_or_default()
    }

    fn handle_input(
        &mut self,
        response: &egui::Response,
        layout: &TableLayout,
        pointer: Option<Pos2>,
        press: Option<Press>,
    ) {
        self.drag = Drag::begin(response, |pos| {
            let source = layout.source_at(&self.game, pos)?;
            Some((source, source_rect(layout, &self.game, source)?.min))
        })
        .or(self.drag);
        if response.drag_stopped()
            && let (Some(drag), Some(pos)) = (self.drag.take(), pointer)
            && let Some(target) = layout.target_at(&self.game, drag.drop_point(pos, layout.card))
        {
            // An illegal drop just snaps the cards back, so the error is not needed.
            let _ = on_ok(self.game.move_cards(drag.source, target), Cue::Card);
        }
        if let Some(Press { pos, .. }) = press {
            if layout.stock.contains(pos) {
                let _ = on_ok(self.game.draw(), Cue::Card);
            } else if let Some(source) = layout.source_at(&self.game, pos)
                && let Some(target) = self.game.best_target(source)
            {
                let _ = on_ok(self.game.move_cards(source, target), Cue::Card);
            }
        }
    }

    fn auto_complete(&mut self, ui: &Ui) {
        if self.drag.is_some() || !self.game.can_auto_complete() {
            return;
        }
        if self.auto_complete.ready(ui, AUTO_COMPLETE_INTERVAL) && self.game.auto_complete_step() {
            sound::cue(Cue::Card);
        }
    }

    fn paint(&mut self, ui: &Ui, layout: &TableLayout, cursor: Option<Pos2>) {
        let painter = ui.painter();
        let slot_color = ui.visuals().weak_text_color();
        let dragged = self.drag.map(|drag| drag.source);
        self.slides.begin(ui.max_rect());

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
                self.slides.face(ui, *card, *rect);
            }
        }

        for (index, foundation) in self.game.foundations().iter().enumerate() {
            let rect = layout.foundations[index];
            let lifted = usize::from(dragged == Some(Source::Foundation(index)));
            match foundation.iter().rev().nth(lifted) {
                Some(card) => self.slides.face(ui, *card, rect),
                None => paint_empty_slot(painter, rect, slot_color),
            }
        }

        for (column, cards) in self.game.tableau().iter().enumerate() {
            let lifted_from = match dragged {
                Some(Source::Tableau {
                    column: from,
                    index,
                }) if from == column => index,
                _ => cards.cards().len(),
            };
            if cards.cards().is_empty() {
                paint_empty_slot(painter, layout.columns[column], slot_color);
            }
            let rects = layout.column_cards(column, cards);
            let shown = rects.iter().zip(cards.cards()).take(lifted_from);
            for (position, (rect, card)) in shown.enumerate() {
                if position < cards.face_down() {
                    paint_card_back(painter, *rect);
                } else {
                    self.slides.face(ui, *card, *rect);
                }
            }
        }

        // Dragged cards last, so they float above everything else.
        if let (Some(drag), Some(pos)) = (self.drag, cursor)
            && let Ok(cards) = self.game.cards_at(drag.source)
        {
            drag.paint(painter, pos, cards, layout.card);
            for (rect, card) in drag.card_rects(pos, cards.len(), layout.card).zip(cards) {
                self.slides.hold(*card, rect);
            }
        }
        self.slides.finish(ui);

        if self.game.is_won() {
            paint_solved(painter, ui.max_rect(), layout.card);
        }
    }
}

/// Where the hint frames go: the cards to move and the pile they go to, or the stock.
fn hint_rects(layout: &TableLayout, game: &Klondike, hint: Hint) -> Vec<Rect> {
    match hint {
        Hint::Draw => vec![layout.stock],
        Hint::Move(source, target) => {
            let moving = match source {
                Source::Tableau { column, index } => layout
                    .column_cards(column, &game.tableau()[column])
                    .get(index..)
                    .and_then(|run| Some(run.first()?.union(*run.last()?))),
                Source::Waste | Source::Foundation(_) => source_rect(layout, game, source),
            };
            let landing = match target {
                Target::Foundation(index) => layout.foundations[index],
                Target::Tableau(column) => layout
                    .column_cards(column, &game.tableau()[column])
                    .last()
                    .copied()
                    .unwrap_or(layout.columns[column]),
            };
            moving.into_iter().chain([landing]).collect()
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
    fn seed(&self) -> Option<u64> {
        Some(self.seed)
    }

    fn outcome(&self) -> Option<Outcome> {
        self.game.is_won().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        self.redeal(self.game.draw_mode(), self.game.scoring());
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        // The Undo button is disabled when there is nothing to undo.
        let _ = self.game.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let (moves, score) = (self.game.moves(), self.game.score());
        let scored = match self.game.scoring() {
            Scoring::Standard => format!("Score: {score}"),
            Scoring::Vegas => format!(
                "This deal: {}    In all: {}",
                money(score),
                money(self.vegas_banked + score)
            ),
        };
        if self.game.is_won() {
            return Cow::Owned(format!("Solved in {moves} moves!    {scored}"));
        }
        let passes = self
            .game
            .redeals_left()
            .map(|left| format!("    Redeals left: {left}"))
            .unwrap_or_default();
        Cow::Owned(format!(
            "{scored}    Moves: {moves}    Stock: {}{passes}",
            self.game.stock().len()
        ))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (mode, label) in [(DrawMode::One, "Draw 1"), (DrawMode::Three, "Draw 3")] {
                let selected = self.game.draw_mode() == mode;
                if ui.selectable_label(selected, label).clicked() && !selected {
                    self.redeal(mode, self.game.scoring());
                }
            }
            ui.separator();
            for scoring in Scoring::ALL {
                let selected = self.game.scoring() == scoring;
                let tip = match scoring {
                    Scoring::Standard => {
                        "Points for each good move, less for turning the waste over"
                    }
                    Scoring::Vegas => {
                        "Each deal costs $52 and each card on a foundation pays $5; one pass \
                         through the stock in Draw 1, three in Draw 3"
                    }
                };
                if ui
                    .selectable_label(selected, scoring.label())
                    .on_hover_text(tip)
                    .clicked()
                    && !selected
                {
                    self.redeal(self.game.draw_mode(), scoring);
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
        self.auto_complete(ui);
        self.paint(ui, &layout, pointer);
        if let Some(hint) = self
            .game
            .hint()
            .filter(|_| self.hint.showing(self.game.moves()))
        {
            for rect in hint_rects(&layout, &self.game, hint) {
                paint_hint(ui.painter(), rect);
            }
        }
        self.cursor
            .paint(ui, &targets, layout.card.x * 0.7, |index| {
                self.spot_name(index)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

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
    fn hint_frames_its_cards_until_the_next_move() {
        let mut harness = harness(KlondikeGame::new(1, DrawMode::One));
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();

        assert!(harness.state().hint.showing(0));
        let game = &harness.state().game;
        let hint = game.hint().expect("a fresh deal has a next step");
        // A move frames its cards and their destination; a draw frames the stock.
        let frames = if hint == Hint::Draw { 1 } else { 2 };
        assert_eq!(hint_rects(&layout(&harness), game, hint).len(), frames);
        harness.state_mut().game.draw().expect("the stock is full");
        harness.run();
        assert!(!harness.state().hint.showing(harness.state().game.moves()));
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

    #[test]
    fn vegas_money_carries_over_from_deal_to_deal() {
        let mut harness = harness(KlondikeGame::new(4, DrawMode::Three));
        harness.run();

        harness.get_by_label("Vegas").click();
        harness.run();
        assert_eq!(
            harness.state().status(),
            "This deal: -$52    In all: -$52    Moves: 0    Stock: 24    Redeals left: 2"
        );

        harness.state_mut().new_game();
        assert!(
            harness
                .state()
                .status()
                .starts_with("This deal: -$52    In all: -$104")
        );
        harness.get_by_label("Standard").click();
        harness.run();
        assert!(harness.state().status().starts_with("Score: 0    Moves: 0"));
    }
}
