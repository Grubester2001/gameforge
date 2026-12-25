//! Slitherlink board: dots at the cell corners, numbers in the cells, and edges the player
//! draws as lines or crosses out.

use std::borrow::Cow;

use eframe::egui::{Align2, Button, Color32, FontId, Pos2, Sense, Stroke, Ui, vec2};
use gameforge_core::random_seed;
use gameforge_core::slitherlink::{Mark, Slitherlink};
use serde::{Deserialize, Serialize};

use super::hints_used;
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 64.0;
const LINE_COLOR: Color32 = Color32::from_rgb(66, 135, 245);
const SOLVED_COLOR: Color32 = Color32::from_rgb(76, 175, 80);
const BROKEN_COLOR: Color32 = Color32::from_rgb(229, 57, 53);

/// The mark an edge gets when pressed: a click steps Empty, Line, Cross; the secondary
/// press (right-click or F) toggles a cross.
const fn next_mark(mark: Mark, secondary: bool) -> Mark {
    match (mark, secondary) {
        (Mark::Empty, false) => Mark::Line,
        (Mark::Line, false) | (Mark::Empty | Mark::Line, true) => Mark::Cross,
        (Mark::Cross, _) => Mark::Empty,
    }
}

/// The Slitherlink game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct SlitherlinkGame {
    /// The keyboard highlight on the edges.
    cursor: KeyCursor,
    puzzle: Slitherlink,
    hints: u32,
    layout: Option<GridLayout>,
}

impl SlitherlinkGame {
    /// Start a `size` x `size` puzzle chosen by `seed`.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            puzzle: Slitherlink::new(size, seed),
            hints: 0,
            layout: None,
        }
    }

    /// The screen position of corner `(column, row)` of the lattice.
    fn corner(layout: &GridLayout, (column, row): (usize, usize)) -> Pos2 {
        // Exact: corners number at most 11 a side.
        #[allow(clippy::cast_precision_loss)]
        let offset = vec2(column as f32, row as f32) * layout.cell();
        layout.rect().min + offset
    }

    /// The middle of every edge, in edge order: the keyboard's targets.
    fn midpoints(&self, layout: &GridLayout) -> Vec<Pos2> {
        let edges = self.puzzle.edges();
        (0..edges.count())
            .map(|edge| {
                let (from, to) = edges.ends(edge);
                Self::corner(layout, from).lerp(Self::corner(layout, to), 0.5)
            })
            .collect()
    }

    /// The edge nearest `pos`, if within a third of a cell of its middle.
    fn edge_at(midpoints: &[Pos2], pos: Pos2, cell: f32) -> Option<usize> {
        midpoints
            .iter()
            .enumerate()
            .map(|(edge, mid)| (edge, mid.distance(pos)))
            .filter(|&(_, distance)| distance <= cell / 3.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(edge, _)| edge)
    }

    fn press(&mut self, edge: usize, secondary: bool) {
        if self.puzzle.is_solved() {
            return;
        }
        let mark = next_mark(self.puzzle.mark(edge), secondary);
        // The edge came from the board's own list, so it exists.
        let _ = self.puzzle.set(edge, mark);
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout, midpoints: &[Pos2]) {
        let painter = ui.painter();
        let ink = ui.visuals().text_color();
        let cell = layout.cell();
        let size = self.puzzle.size();
        let solved = self.puzzle.is_solved();
        let font = FontId::proportional(cell * 0.5);
        for index in 0..size * size {
            if let Some(clue) = self.puzzle.clue(index) {
                let color = if self.puzzle.clue_broken(index) {
                    BROKEN_COLOR
                } else {
                    ink
                };
                let center = layout.cell_rect(index % size, index / size).center();
                painter.text(
                    center,
                    Align2::CENTER_CENTER,
                    clue.to_string(),
                    font.clone(),
                    color,
                );
            }
        }
        let edges = self.puzzle.edges();
        let line = Stroke::new(cell * 0.09, if solved { SOLVED_COLOR } else { LINE_COLOR });
        let cross = Stroke::new(1.5, ink.gamma_multiply(0.6));
        for (edge, &mid) in midpoints.iter().enumerate() {
            match self.puzzle.mark(edge) {
                Mark::Line => {
                    let (from, to) = edges.ends(edge);
                    painter
                        .line_segment([Self::corner(layout, from), Self::corner(layout, to)], line);
                }
                Mark::Cross => {
                    let arm = cell * 0.08;
                    painter.line_segment([mid - vec2(arm, arm), mid + vec2(arm, arm)], cross);
                    painter.line_segment([mid - vec2(arm, -arm), mid + vec2(arm, -arm)], cross);
                }
                Mark::Empty => {}
            }
        }
        for row in 0..=size {
            for column in 0..=size {
                painter.circle_filled(Self::corner(layout, (column, row)), cell * 0.06, ink);
            }
        }
    }
}

impl Game for SlitherlinkGame {
    fn outcome(&self) -> Option<Outcome> {
        self.puzzle.is_solved().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(self.puzzle.size(), random_seed());
    }

    fn can_undo(&self) -> bool {
        self.puzzle.can_undo()
    }

    fn undo(&mut self) {
        self.puzzle.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let size = self.puzzle.size();
        let hints = hints_used(self.hints);
        Cow::Owned(if self.puzzle.is_solved() {
            format!("{size}x{size} loop closed{hints}!")
        } else {
            format!("{size}x{size}: draw one loop that meets every number{hints}")
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for size in Slitherlink::SIZES {
                let selected = self.puzzle.size() == size;
                if ui
                    .selectable_label(selected, format!("{size}x{size}"))
                    .clicked()
                    && !selected
                {
                    *self = Self::new(size, random_seed());
                }
            }
            ui.separator();
            let hint = ui.add_enabled(!self.puzzle.is_solved(), Button::new("Hint"));
            if hint
                .on_hover_text("Draw one missing line, or cross out a wrong one")
                .clicked()
                && self.puzzle.hint().is_some()
            {
                self.hints += 1;
            }
        });
        ui.separator();
        // Half a cell of margin all round, so the outer edges can be clicked.
        let size = self.puzzle.size();
        let area = ui.available_rect_before_wrap();
        let margin = GridLayout::fit(area, size + 1, size + 1, MAX_CELL).cell() / 2.0;
        let layout = GridLayout::fit(area.shrink(margin), size, size, MAX_CELL);
        let response = ui.allocate_rect(layout.rect().expand(margin), Sense::click());
        let midpoints = self.midpoints(&layout);
        if let Some(press) = self.cursor.press(ui, &response, &midpoints)
            && let Some(edge) = Self::edge_at(&midpoints, press.pos, layout.cell())
        {
            self.press(edge, press.secondary);
        }
        self.paint(ui, &layout, &midpoints);
        self.cursor
            .paint(ui, &midpoints, layout.cell() * 0.5, |edge| {
                let ((column, row), (end_column, end_row)) = self.puzzle.edges().ends(edge);
                let kind = if row == end_row { "Across" } else { "Down" };
                let mark = match self.puzzle.mark(edge) {
                    Mark::Empty => "empty",
                    Mark::Line => "line",
                    Mark::Cross => "crossed out",
                };
                format!(
                    "{kind} edge from corner {}, {} to {}, {}: {mark}",
                    column + 1,
                    row + 1,
                    end_column + 1,
                    end_row + 1
                )
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(size: usize) -> Harness<'static, SlitherlinkGame> {
        let mut harness = Harness::builder().with_size([700.0, 760.0]).build_ui_state(
            |ui, game: &mut SlitherlinkGame| game.ui(ui),
            SlitherlinkGame::new(size, 4),
        );
        harness.run();
        harness
    }

    fn click_edge(harness: &mut Harness<'_, SlitherlinkGame>, edge: usize) {
        let layout = harness.state().layout.expect("laid out");
        let pos = harness.state().midpoints(&layout)[edge];
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn clicks_cycle_an_edge_through_line_cross_and_empty() {
        let mut harness = harness(5);

        click_edge(&mut harness, 0);
        assert_eq!(harness.state().puzzle.mark(0), Mark::Line);
        click_edge(&mut harness, 0);
        assert_eq!(harness.state().puzzle.mark(0), Mark::Cross);
        click_edge(&mut harness, 0);
        assert_eq!(harness.state().puzzle.mark(0), Mark::Empty);
        // The last edge, on the far right, can be reached too.
        let last = harness.state().puzzle.edges().count() - 1;
        click_edge(&mut harness, last);
        assert_eq!(harness.state().puzzle.mark(last), Mark::Line);
    }

    #[test]
    fn the_secondary_press_crosses_out() {
        assert_eq!(next_mark(Mark::Empty, true), Mark::Cross);
        assert_eq!(next_mark(Mark::Line, true), Mark::Cross);
        assert_eq!(next_mark(Mark::Cross, true), Mark::Empty);
    }

    #[test]
    fn hints_close_the_loop() {
        let mut harness = harness(5);

        while !harness.state().puzzle.is_solved() {
            harness.get_by_label("Hint").click();
            harness.run();
        }

        assert!(harness.state().status().contains("closed"));
        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
    }
}
