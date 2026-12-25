//! FreeCell table: numbered deals, painting, clicking and dragging cards.

use std::borrow::Cow;

use eframe::egui::{self, DragValue, Pos2, Rect, Sense, Ui, Vec2};
use gameforge_core::cards::Card;
use gameforge_core::freecell::{
    CELLS, COLUMNS, FOUNDATIONS, FreeCell, MAX_DEAL, MoveError, Source, Table, Target,
};
use gameforge_core::plan::Plan;
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::paint_empty_slot;
use crate::card_table::{
    AUTO_COMPLETE_INTERVAL, CardSlides, Drag, TableGrid, column_spot_name, column_spots,
    fan_column, paint_solved,
};
use crate::game::Game;
use crate::games::{Background, HintRequest, Pacer, paint_hint};
use crate::keyboard::{KeyCursor, Press};
use crate::sound::{self, Cue, on_ok};
use crate::stats::Outcome;

/// Screen positions of every pile, computed fresh each frame from the available area.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TableLayout {
    card: Vec2,
    cells: [Rect; CELLS],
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
            cells: std::array::from_fn(|cell| grid.slot(cell, grid.top_row)),
            foundations: std::array::from_fn(|index| {
                grid.slot(COLUMNS - FOUNDATIONS + index, grid.top_row)
            }),
            columns: std::array::from_fn(|column| grid.slot(column, grid.tableau_top)),
            bottom: area.bottom(),
        }
    }

    /// Rectangles of every card in `column`, bottom card first.
    fn column_cards(&self, game: &FreeCell, column: usize) -> Vec<Rect> {
        fan_column(
            self.columns[column],
            game.columns()[column].len(),
            0,
            self.bottom,
        )
    }

    /// The card or run under `pos` that the player may pick up, and its top-left corner.
    fn source_at(&self, game: &FreeCell, pos: Pos2) -> Option<(Source, Pos2)> {
        let piles = (0..CELLS)
            .map(|cell| (Source::Cell(cell), self.cells[cell]))
            .chain(
                (0..FOUNDATIONS).map(|index| (Source::Foundation(index), self.foundations[index])),
            );
        let pile = piles
            .filter(|(_, rect)| rect.contains(pos))
            .map(|(source, rect)| (source, rect.min));
        let column = (0..COLUMNS).find_map(|column| {
            // Search from the top card down, because later cards are drawn over earlier ones.
            let rects = self.column_cards(game, column);
            let index = rects.iter().rposition(|rect| rect.contains(pos))?;
            Some((Source::Column { column, index }, rects[index].min))
        });
        pile.chain(column)
            .find(|&(source, _)| game.cards_at(source).is_ok())
    }

    /// The pile a card dropped at `pos` would land on.
    fn target_at(&self, game: &FreeCell, pos: Pos2) -> Option<Target> {
        if let Some(cell) = self.cells.iter().position(|rect| rect.contains(pos)) {
            return Some(Target::Cell(cell));
        }
        if let Some(index) = self.foundations.iter().position(|rect| rect.contains(pos)) {
            return Some(Target::Foundation(index));
        }
        (0..COLUMNS)
            .find(|&column| {
                let base = self.columns[column];
                let last = self.column_cards(game, column).last().copied();
                base.union(last.unwrap_or(base)).contains(pos)
            })
            .map(Target::Column)
    }
}

/// A way to win, as a plan of moves.
type WinPlan = Plan<Table, (Source, Target)>;

/// Hints, read from a way to win that is worked out on a background thread (it can take
/// a moment) and kept while the player follows it. Not saved.
#[derive(Debug, Default)]
struct Hints {
    request: HintRequest,
    plan: Option<WinPlan>,
    planning: Option<Background<Option<WinPlan>>>,
    /// The last search found no way to win from where it started.
    no_win: bool,
}

impl Hints {
    /// The Hint button: it starts a search when the current plan does not cover `game`.
    fn button(&mut self, ui: &mut Ui, game: &FreeCell) {
        let enabled = !game.is_won() && self.planning.is_none();
        if self.request.button(ui, enabled, game.moves()) && self.next_move(game).is_none() {
            let game = game.clone();
            self.no_win = false;
            self.planning = Some(Background::spawn(move || game.plan()));
        }
    }

    /// Take the search result once it is ready; keep the window drawing until then.
    fn poll(&mut self, ui: &Ui) {
        let Some(planning) = self.planning.take() else {
            return;
        };
        match planning.try_finish() {
            Ok(plan) => {
                // A search that panicked counts as finding nothing.
                self.plan = plan.flatten();
                self.no_win = self.plan.is_none();
            }
            Err(still_running) => {
                self.planning = Some(still_running);
                ui.ctx().request_repaint();
            }
        }
    }

    /// The plan's move from where `game` stands.
    fn next_move(&self, game: &FreeCell) -> Option<(Source, Target)> {
        self.plan.as_ref()?.next_move(game.table())
    }

    /// Whether the player asked for a hint since the last move.
    fn asked(&self, game: &FreeCell) -> bool {
        self.request.showing(game.moves())
    }
}

/// The FreeCell game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct FreeCellGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: FreeCell,
    /// The deal number typed into the toolbar, played when the player asks for it.
    chosen_deal: u32,
    /// Why the last move was refused, shown in the status bar until the next move.
    #[serde(skip)]
    refusal: Option<MoveError>,
    drag: Option<Drag<Source>>,
    auto_complete: Pacer,
    layout: Option<TableLayout>,
    /// Cards sliding to where they were moved. Not saved.
    #[serde(skip)]
    slides: CardSlides,
    #[serde(skip)]
    hints: Hints,
}

impl FreeCellGame {
    /// Start deal number `deal`.
    #[must_use]
    pub fn new(deal: u32) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: FreeCell::new(deal),
            chosen_deal: deal,
            refusal: None,
            drag: None,
            auto_complete: Pacer::default(),
            layout: None,
            slides: CardSlides::default(),
            hints: Hints::default(),
        }
    }

    /// A random deal number from 1 to [`MAX_DEAL`].
    #[must_use]
    pub fn random_deal() -> u32 {
        // The remainder is below MAX_DEAL, so it fits in a u32.
        #[allow(clippy::cast_possible_truncation)]
        let offset = (random_seed() % u64::from(MAX_DEAL)) as u32;
        offset + 1
    }

    fn try_move(&mut self, source: Source, target: Target) {
        self.refusal = on_ok(self.game.move_cards(source, target), Cue::Card).err();
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let label = ui.label("Deal #").id;
            ui.add(DragValue::new(&mut self.chosen_deal).range(1..=MAX_DEAL))
                .labelled_by(label);
            let is_new = self.chosen_deal != self.game.deal();
            if ui
                .add_enabled(is_new, egui::Button::new("Play deal"))
                .clicked()
            {
                *self = Self::new(self.chosen_deal);
            }
            ui.separator();
            self.hints.button(ui, &self.game);
        });
        ui.separator();
    }

    /// Frame the cards of the hinted move and where they go.
    fn paint_hint(&self, ui: &Ui, layout: &TableLayout) {
        let Some((source, target)) = self
            .hints
            .next_move(&self.game)
            .filter(|_| self.hints.asked(&self.game))
        else {
            return;
        };
        let moving = match source {
            Source::Cell(index) => Some(layout.cells[index]),
            Source::Foundation(index) => Some(layout.foundations[index]),
            Source::Column { column, index } => layout
                .column_cards(&self.game, column)
                .get(index..)
                .and_then(|run| Some(run.first()?.union(*run.last()?))),
        };
        let landing = match target {
            Target::Cell(index) => layout.cells[index],
            Target::Foundation(index) => layout.foundations[index],
            Target::Column(column) => layout
                .column_cards(&self.game, column)
                .last()
                .copied()
                .unwrap_or(layout.columns[column]),
        };
        for rect in moving.into_iter().chain([landing]) {
            paint_hint(ui.painter(), rect);
        }
    }

    /// The spots the keyboard cursor visits: free cells, foundations and every card.
    fn targets(&self, layout: &TableLayout) -> Vec<Pos2> {
        let mut targets: Vec<Pos2> = layout
            .cells
            .iter()
            .chain(&layout.foundations)
            .map(Rect::center)
            .collect();
        for column in 0..COLUMNS {
            targets.extend(column_spots(&layout.column_cards(&self.game, column), 0));
        }
        targets
    }

    /// What keyboard spot `index` (as [`Self::targets`] lists them) shows, for screen
    /// readers.
    fn spot_name(&self, index: usize) -> String {
        let game = &self.game;
        let slot = |kind: &str, number: usize, card: Option<&Card>| match card {
            Some(card) => format!("{kind} {}: {card}", number + 1),
            None => format!("{kind} {}: empty", number + 1),
        };
        if let Some(cell) = game.cells().get(index) {
            return slot("Free cell", index, cell.as_ref());
        }
        let index = index - CELLS;
        if let Some(top) = game.foundations().get(index) {
            return slot("Foundation", index, top.as_ref());
        }
        let columns = game.columns().iter().map(|column| (column.as_slice(), 0));
        column_spot_name(columns, index - FOUNDATIONS).unwrap_or_default()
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
        {
            self.try_move(drag.source, target);
        }
        if let Some(Press { pos, .. }) = press
            && let Some((source, _)) = layout.source_at(&self.game, pos)
        {
            match self.game.best_target(source) {
                Some(target) => self.try_move(source, target),
                // Explain why a long run will not move, the rule new players trip over.
                None => {
                    self.refusal = (0..COLUMNS)
                        .map(|column| self.game.check_move(source, Target::Column(column)))
                        .find_map(|result| match result {
                            Err(error @ MoveError::TooManyCards { .. }) => Some(error),
                            _ => None,
                        });
                }
            }
        }
    }

    fn paint(&mut self, ui: &Ui, layout: &TableLayout, cursor: Option<Pos2>) {
        let painter = ui.painter();
        let slot_color = ui.visuals().weak_text_color();
        let dragged = self.drag.map(|drag| drag.source);
        self.slides.begin(ui.max_rect());

        for (cell, card) in self.game.cells().iter().enumerate() {
            match card {
                Some(card) if dragged != Some(Source::Cell(cell)) => {
                    self.slides.face(ui, *card, layout.cells[cell]);
                }
                _ => paint_empty_slot(painter, layout.cells[cell], slot_color),
            }
        }

        for (index, top) in self.game.foundations().iter().enumerate() {
            match top {
                // A dragged foundation card shows the empty slot; the card below is implied.
                Some(card) if dragged != Some(Source::Foundation(index)) => {
                    self.slides.face(ui, *card, layout.foundations[index]);
                }
                _ => paint_empty_slot(painter, layout.foundations[index], slot_color),
            }
        }

        for (column, cards) in self.game.columns().iter().enumerate() {
            if cards.is_empty() {
                paint_empty_slot(painter, layout.columns[column], slot_color);
            }
            let lifted_from = match dragged {
                Some(Source::Column {
                    column: from,
                    index,
                }) if from == column => index,
                _ => cards.len(),
            };
            for (rect, card) in layout
                .column_cards(&self.game, column)
                .iter()
                .zip(&cards[..lifted_from])
            {
                self.slides.face(ui, *card, *rect);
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

impl Game for FreeCellGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.is_won().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(Self::random_deal());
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
        let deal = self.game.deal();
        let moves = self.game.moves();
        let asked = self.hints.asked(&self.game);
        Cow::Owned(match (self.game.is_won(), self.refusal) {
            (true, _) => format!("Deal #{deal} solved in {moves} moves"),
            (false, Some(refusal)) => format!("Deal #{deal}: {refusal}"),
            (false, None) if asked && self.hints.planning.is_some() => {
                format!("Deal #{deal}: looking for a way to win...")
            }
            (false, None) if asked && self.hints.no_win => {
                format!("Deal #{deal}: no way to win was found from here")
            }
            (false, None) => format!("Deal #{deal}    Moves: {moves}"),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.hints.poll(ui);
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area);
        let response = ui.allocate_rect(area, Sense::click_and_drag());
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let targets = self.targets(&layout);
        let press = self.cursor.press(ui, &response, &targets);
        self.handle_input(&response, &layout, pointer, press);
        if self.drag.is_none()
            && self.game.can_auto_complete()
            && self.auto_complete.ready(ui, AUTO_COMPLETE_INTERVAL)
            && self.game.auto_complete_step()
        {
            sound::cue(Cue::Card);
        }
        self.paint(ui, &layout, pointer);
        self.paint_hint(ui, &layout);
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

    fn harness(game: FreeCellGame) -> Harness<'static, FreeCellGame> {
        Harness::builder()
            .with_size([900.0, 700.0])
            .build_ui_state(|ui, game: &mut FreeCellGame| game.ui(ui), game)
    }

    fn layout(harness: &Harness<'_, FreeCellGame>) -> TableLayout {
        harness
            .state()
            .layout
            .clone()
            .expect("laid out after the first frame")
    }

    fn click(harness: &mut Harness<'_, FreeCellGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn layout_puts_cells_left_foundations_right_and_columns_below() {
        let layout = TableLayout::new(Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0)));

        assert!(layout.cells[CELLS - 1].right() < layout.foundations[0].left());
        assert!(layout.columns[0].top() > layout.cells[0].bottom());
    }

    #[test]
    fn clicking_a_column_top_moves_it_somewhere_legal() {
        let mut harness = harness(FreeCellGame::new(1));
        harness.run();
        let top = *layout(&harness)
            .column_cards(&harness.state().game, 0)
            .last()
            .expect("column 0 has cards");

        click(&mut harness, top.center());

        let game = &harness.state().game;
        assert_eq!(game.moves(), 1);
        assert_eq!(game.columns()[0].len(), 6);
    }

    #[test]
    fn dragging_a_card_to_a_free_cell_moves_it() {
        let mut harness = harness(FreeCellGame::new(2));
        harness.run();
        let table = layout(&harness);
        let start = table.column_cards(&harness.state().game, 3)[6].center();
        let end = table.cells[1].center();

        harness.hover_at(start);
        harness.drag_at(start);
        harness.run();
        harness.hover_at(end);
        harness.run();
        harness.drop_at(end);
        harness.run();

        let game = &harness.state().game;
        assert!(game.cells()[1].is_some());
        assert_eq!(game.columns()[3].len(), 6);
    }

    #[test]
    fn new_game_and_undo_reset_the_refusal() {
        let mut game = FreeCellGame::new(9);
        game.refusal = Some(MoveError::NotAllowed);

        game.undo();
        assert_eq!(game.refusal, None);

        game.new_game();
        assert!((1..=MAX_DEAL).contains(&game.game.deal()));
        assert_eq!(game.chosen_deal, game.game.deal());
        assert!(!game.can_undo());
    }

    #[test]
    fn hint_searches_in_the_background_then_frames_a_move() {
        let mut harness = harness(FreeCellGame::new(1));
        harness.run();

        harness.get_by_label("Hint").click();
        // Fixed steps: the window keeps repainting while the search runs.
        harness.run_steps(2);
        for _ in 0..5000 {
            if harness.state().hints.planning.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        let state = harness.state();
        assert!(state.hints.asked(&state.game));
        let (source, target) = state.hints.next_move(&state.game).expect("deal 1 is won");
        harness.state_mut().try_move(source, target);
        harness.run();
        let state = harness.state();
        assert!(!state.hints.asked(&state.game), "hidden after the move");
        assert!(
            state.hints.next_move(&state.game).is_some(),
            "the plan goes on"
        );
    }

    #[test]
    fn status_names_the_deal() {
        let game = FreeCellGame::new(1234);

        assert_eq!(game.status(), "Deal #1234    Moves: 0");
    }
}
