//! Word Search board: the letter grid on the left, the word list on the right. Drag from a
//! word's first letter to its last, or click the two ends one after the other.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};
use gameforge_core::random_seed;
use gameforge_core::word_search::{Cell, Size, WordSearch};
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::{HintRequest, convex_shape, paint_hint};
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Translucent colours for found words, used in turn.
const MARKERS: [Color32; 6] = [
    Color32::from_rgba_unmultiplied_const(229, 57, 53, 80),
    Color32::from_rgba_unmultiplied_const(67, 160, 71, 80),
    Color32::from_rgba_unmultiplied_const(66, 135, 245, 80),
    Color32::from_rgba_unmultiplied_const(240, 196, 64, 80),
    Color32::from_rgba_unmultiplied_const(142, 68, 173, 80),
    Color32::from_rgba_unmultiplied_const(255, 143, 0, 80),
];
/// The selection being made.
const SELECTING: Color32 = Color32::from_rgba_unmultiplied_const(150, 150, 150, 70);
/// Points on each rounded end of a band.
const CAP_POINTS: usize = 10;

/// Screen positions of the board, computed fresh each frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct BoardLayout {
    grid: Rect,
    cell: f32,
    list: Rect,
}

impl BoardLayout {
    fn new(area: Rect, side: usize) -> Self {
        let extent = area.height().min(area.width() * 0.68);
        #[allow(clippy::cast_precision_loss)] // at most 16 cells
        let cell = extent / side as f32;
        let grid = Rect::from_min_size(area.left_top(), vec2(extent, extent));
        let list = Rect::from_min_max(pos2(grid.right() + cell, area.top()), area.right_bottom());
        Self { grid, cell, list }
    }

    /// The cell under `pos`, if it is on the grid.
    fn cell_at(&self, pos: Pos2, side: usize) -> Option<Cell> {
        if !self.grid.contains(pos) {
            return None;
        }
        let offset = (pos - self.grid.left_top()) / self.cell;
        // The position is inside the grid, so both values are 0 or more.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cell = (offset.y as usize, offset.x as usize);
        (cell.0 < side && cell.1 < side).then_some(cell)
    }

    fn center(&self, (row, column): Cell) -> Pos2 {
        #[allow(clippy::cast_precision_loss)] // at most 16 cells
        let offset = vec2(column as f32 + 0.5, row as f32 + 0.5) * self.cell;
        self.grid.left_top() + offset
    }
}

/// Paint a rounded band over the letters from `from` to `to`, as one translucent shape so
/// no part of it is painted twice.
fn paint_band(painter: &Painter, layout: &BoardLayout, (from, to): (Cell, Cell), color: Color32) {
    let (start, end) = (layout.center(from), layout.center(to));
    let radius = layout.cell * 0.4;
    // The angle the band runs at; a single cell has none, so pick across.
    let along = (end - start).angle();
    let half_turn = std::f32::consts::PI;
    // A half circle around each end, facing away from the other end, makes a capsule.
    let cap = |center: Pos2, facing: f32| {
        (0..=CAP_POINTS).map(move |index| {
            #[allow(clippy::cast_precision_loss)] // a handful of points
            let angle = facing - half_turn / 2.0 + half_turn * index as f32 / CAP_POINTS as f32;
            center + Vec2::angled(angle) * radius
        })
    };
    let points = cap(end, along)
        .chain(cap(start, along + half_turn))
        .collect();
    painter.add(convex_shape(points, color, Stroke::NONE));
}

/// The Word Search game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct WordSearchGame {
    puzzle: WordSearch,
    size: Size,
    /// The first letter of a selection being dragged or clicked.
    anchor: Option<Cell>,
    /// The cell under the pointer while selecting.
    hover: Option<Cell>,
    /// What the last selection did, for the status bar. Not saved: it describes a
    /// moment, not the game.
    #[serde(skip)]
    last: Option<Result<&'static str, ()>>,
    /// The keyboard highlight on the grid.
    cursor: KeyCursor,
    layout: Option<BoardLayout>,
    /// Shows the hint until the next word is found.
    #[serde(skip)]
    hint: HintRequest,
}

impl WordSearchGame {
    /// Start a puzzle of `size` generated from `seed`.
    #[must_use]
    pub fn new(size: Size, seed: u64) -> Self {
        Self {
            puzzle: WordSearch::new(size, seed),
            size,
            anchor: None,
            hover: None,
            last: None,
            cursor: KeyCursor::default(),
            layout: None,
            hint: HintRequest::default(),
        }
    }

    /// Words found so far, as a count for [`HintRequest`]; there are at most 16.
    fn found(&self) -> u32 {
        u32::try_from(self.puzzle.found_count()).unwrap_or(u32::MAX)
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for size in Size::ALL {
                let label = format!("{}: {side} x {side}", size.name(), side = size.side());
                if ui.selectable_label(self.size == size, label).clicked() && self.size != size {
                    *self = Self::new(size, random_seed());
                }
            }
            ui.separator();
            let found = self.found();
            self.hint.button(ui, !self.puzzle.is_solved(), found);
        });
        ui.separator();
    }

    /// Finish a selection from the anchor to `end`.
    fn select(&mut self, end: Cell) {
        let Some(start) = self.anchor.take() else {
            return;
        };
        self.last = Some(
            self.puzzle
                .select(start, end)
                .map(|index| self.puzzle.words()[index].word)
                .ok_or(()),
        );
    }

    /// The middle of every letter, row by row, for keyboard play.
    fn targets(&self, layout: &BoardLayout) -> Vec<Pos2> {
        let side = self.puzzle.side();
        (0..side)
            .flat_map(|row| (0..side).map(move |column| layout.center((row, column))))
            .collect()
    }

    fn handle_input(&mut self, ui: &Ui, response: &Response, layout: &BoardLayout) {
        if self.puzzle.is_solved() {
            self.anchor = None;
            return;
        }
        let side = self.puzzle.side();
        let cell_at = |pos: Option<Pos2>| pos.and_then(|pos| layout.cell_at(pos, side));
        let targets = self.targets(layout);
        // The keyboard highlight, once shown, leads the selection instead of the mouse.
        self.hover = cell_at(self.cursor.spot(&targets).or(response.hover_pos())).or(self.hover);
        if response.drag_started() {
            // The drag starts where the button went down, not where it first moved.
            self.anchor = cell_at(response.ctx.input(|input| input.pointer.press_origin()));
        }
        if response.drag_stopped()
            && let Some(end) = cell_at(response.interact_pointer_pos()).or(self.hover)
        {
            self.select(end);
        }
        if let Some(press) = self.cursor.press(ui, response, &targets)
            && let Some(cell) = cell_at(Some(press.pos))
        {
            // Two clicks make a selection: the first marks the start, the second the end.
            if self.anchor.is_some() {
                self.select(cell);
            } else {
                self.anchor = Some(cell);
            }
        }
    }

    fn paint(&self, ui: &Ui, layout: &BoardLayout) {
        let painter = ui.painter();
        let visuals = ui.visuals();
        painter.rect_stroke(
            layout.grid,
            4.0,
            Stroke::new(1.0, visuals.weak_text_color()),
            StrokeKind::Outside,
        );
        let mut marker = MARKERS.iter().cycle();
        for index in 0..self.puzzle.words().len() {
            if let (Some(line), Some(&color)) = (self.puzzle.found(index), marker.next()) {
                paint_band(painter, layout, line, color);
            }
        }
        if let Some(anchor) = self.anchor {
            let end = self
                .hover
                .filter(|&hover| WordSearch::is_line(anchor, hover))
                .unwrap_or(anchor);
            paint_band(painter, layout, (anchor, end), SELECTING);
        }
        let font = FontId::monospace(layout.cell * 0.55);
        let side = self.puzzle.side();
        for row in 0..side {
            for column in 0..side {
                painter.text(
                    layout.center((row, column)),
                    Align2::CENTER_CENTER,
                    self.puzzle.letter((row, column)),
                    font.clone(),
                    visuals.text_color(),
                );
            }
        }
        self.paint_list(painter, ui, layout);
    }

    /// The theme, then the words in two columns, found ones struck through.
    fn paint_list(&self, painter: &Painter, ui: &Ui, layout: &BoardLayout) {
        let visuals = ui.visuals();
        let size = (layout.list.width() / 14.0).clamp(14.0, 22.0);
        let heading = FontId::proportional(size * 1.2);
        painter.text(
            layout.list.left_top(),
            Align2::LEFT_TOP,
            format!("Theme: {}", self.puzzle.theme()),
            heading.clone(),
            visuals.text_color(),
        );
        let font = FontId::proportional(size);
        let top = layout.list.top() + heading.size * 2.0;
        let column_width = layout.list.width() / 2.0;
        let rows = self.puzzle.words().len().div_ceil(2);
        for (index, placement) in self.puzzle.words().iter().enumerate() {
            #[allow(clippy::cast_precision_loss)] // at most 16 words
            let pos = pos2(
                layout.list.left() + (index / rows) as f32 * column_width,
                top + (index % rows) as f32 * size * 1.6,
            );
            let found = self.puzzle.found(index).is_some();
            let color = if found {
                visuals.weak_text_color()
            } else {
                visuals.text_color()
            };
            let text = painter.text(pos, Align2::LEFT_TOP, placement.word, font.clone(), color);
            if found {
                painter.line_segment(
                    [text.left_center(), text.right_center()],
                    Stroke::new(2.0, color),
                );
            }
        }
    }
}

impl Game for WordSearchGame {
    fn outcome(&self) -> Option<Outcome> {
        self.puzzle.is_solved().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(self.size, random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        let total = self.puzzle.words().len();
        let found = self.puzzle.found_count();
        if self.puzzle.is_solved() {
            return Cow::Owned(format!("Solved! You found all {total} words"));
        }
        let progress = format!("{found} of {total} words found");
        Cow::Owned(match (self.anchor, self.last) {
            (Some(_), _) => format!("{progress}. Now click or release on the last letter"),
            (None, Some(Ok(word))) => format!("Found {word}! {progress}"),
            (None, Some(Err(()))) => format!("That is not a word on the list. {progress}"),
            (None, None) => {
                format!("{progress}. Drag from a word's first letter to its last")
            }
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = BoardLayout::new(area, self.puzzle.side());
        let response = ui.allocate_rect(layout.grid, Sense::click_and_drag());
        self.handle_input(ui, &response, &layout);
        self.paint(ui, &layout);
        let hint = self
            .puzzle
            .hint()
            .filter(|_| self.hint.showing(self.found()));
        if let Some(start) = hint {
            let rect = Rect::from_center_size(layout.center(start), Vec2::splat(layout.cell));
            paint_hint(ui.painter(), rect);
        }
        let side = self.puzzle.side();
        self.cursor
            .paint(ui, &self.targets(&layout), layout.cell, |index| {
                let cell = (index / side, index % side);
                let start = if self.anchor == Some(cell) {
                    ", selection starts here"
                } else {
                    ""
                };
                let hinted = if hint == Some(cell) {
                    ", hint: a word starts here"
                } else {
                    ""
                };
                format!(
                    "Row {}, column {}: {}{start}{hinted}",
                    cell.0 + 1,
                    cell.1 + 1,
                    self.puzzle.letter(cell)
                )
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use eframe::egui::Key;

    use super::*;

    fn harness(game: WordSearchGame) -> Harness<'static, WordSearchGame> {
        Harness::builder()
            .with_size([1000.0, 650.0])
            .build_ui_state(|ui, game: &mut WordSearchGame| game.ui(ui), game)
    }

    fn click(harness: &mut Harness<'_, WordSearchGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    fn layout(harness: &Harness<'_, WordSearchGame>) -> BoardLayout {
        harness.state().layout.expect("laid out")
    }

    #[test]
    fn hint_shows_until_the_next_word_is_found() {
        let mut harness = harness(WordSearchGame::new(Size::Small, 4));
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();
        assert!(harness.state().hint.showing(0));
        let first = harness.state().puzzle.words()[0];
        harness.state_mut().puzzle.select(first.start, first.end);
        harness.run();

        assert!(!harness.state().hint.showing(harness.state().found()));
    }

    #[test]
    fn layout_fits_the_grid_and_the_list_side_by_side() {
        let layout = BoardLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 600.0)), 16);

        assert!(layout.grid.right() < layout.list.left());
        assert_eq!(layout.cell_at(layout.center((15, 3)), 16), Some((15, 3)));
        assert_eq!(layout.cell_at(layout.list.center(), 16), None);
    }

    #[test]
    fn clicking_both_ends_finds_a_word() {
        let mut harness = harness(WordSearchGame::new(Size::Small, 4));
        harness.step();
        let table = layout(&harness);
        let word = harness.state().puzzle.words()[2];

        click(&mut harness, table.center(word.start));
        assert!(harness.state().status().contains("last letter"));
        click(&mut harness, table.center(word.end));

        assert!(harness.state().puzzle.found(2).is_some());
        assert!(
            harness
                .state()
                .status()
                .starts_with(&format!("Found {}", word.word))
        );
    }

    #[test]
    fn dragging_across_a_word_backward_finds_it() {
        let mut harness = harness(WordSearchGame::new(Size::Medium, 8));
        harness.step();
        let table = layout(&harness);
        let word = harness.state().puzzle.words()[0];
        let (start, end) = (table.center(word.end), table.center(word.start));

        harness.hover_at(start);
        harness.drag_at(start);
        harness.step();
        harness.hover_at(start + (end - start) * 0.5);
        harness.step();
        harness.hover_at(end);
        harness.step();
        harness.drop_at(end);
        harness.step();

        assert!(harness.state().puzzle.found(0).is_some());
    }

    #[test]
    fn a_wrong_selection_is_explained() {
        let mut game = WordSearchGame::new(Size::Small, 4);
        game.anchor = Some((0, 0));

        game.select((1, 2));

        assert!(game.status().starts_with("That is not a word on the list"));
        assert_eq!(game.anchor, None);
    }

    #[test]
    fn finding_every_word_solves_the_puzzle_and_sizes_restart() {
        let mut harness = harness(WordSearchGame::new(Size::Small, 6));
        let words = harness.state().puzzle.words().to_vec();
        for word in words {
            harness.state_mut().anchor = Some(word.start);
            harness.state_mut().select(word.end);
        }
        harness.step();
        assert_eq!(harness.state().status(), "Solved! You found all 8 words");

        harness.get_by_label("Large: 16 x 16").click();
        harness.step();

        assert_eq!(harness.state().puzzle.side(), 16);
        assert_eq!(harness.state().puzzle.found_count(), 0);
    }

    /// Move the keyboard highlight from cell `from` to cell `to` with arrow keys.
    fn walk(harness: &mut Harness<'_, WordSearchGame>, from: Cell, to: Cell) {
        let steps = |start: usize, end: usize, back: Key, ahead: Key| {
            let key = if end < start { back } else { ahead };
            std::iter::repeat_n(key, start.abs_diff(end))
        };
        let keys = steps(from.0, to.0, Key::ArrowUp, Key::ArrowDown).chain(steps(
            from.1,
            to.1,
            Key::ArrowLeft,
            Key::ArrowRight,
        ));
        for key in keys {
            harness.key_press(key);
            harness.run();
        }
    }

    #[test]
    fn arrow_keys_and_enter_find_a_word() {
        let mut harness = harness(WordSearchGame::new(Size::Small, 4));
        harness.run();
        let word = harness.state().puzzle.words()[2];

        // The first arrow shows the highlight on the top-left letter without moving it.
        harness.key_press(Key::ArrowDown);
        walk(&mut harness, (0, 0), word.start);
        harness.key_press(Key::Enter);
        walk(&mut harness, word.start, word.end);
        harness.key_press(Key::Enter);
        harness.run();

        assert!(harness.state().puzzle.found(2).is_some());
    }
}
