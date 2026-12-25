//! 15 Puzzle board: size picker, numbered tiles, clicks and arrow keys.

use std::borrow::Cow;

use eframe::egui::{Align2, CornerRadius, FontId, Key, Sense, Stroke, StrokeKind, Ui};
use gameforge_core::random_seed;
use gameforge_core::sliding::{Direction, SlidingPuzzle};
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::grid::GridLayout;
use crate::stats::Outcome;

const MAX_CELL: f32 = 100.0;

/// The sliding-tile puzzle as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct SlidingGame {
    puzzle: SlidingPuzzle,
    layout: Option<GridLayout>,
}

impl SlidingGame {
    /// Start a shuffled `size` x `size` puzzle chosen by `seed`.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        Self {
            puzzle: SlidingPuzzle::new(size, seed),
            layout: None,
        }
    }

    fn handle_keys(&mut self, ui: &Ui) {
        let pressed = ui.input(|input| {
            [
                (Key::ArrowUp, Direction::Up),
                (Key::ArrowDown, Direction::Down),
                (Key::ArrowLeft, Direction::Left),
                (Key::ArrowRight, Direction::Right),
            ]
            .into_iter()
            .find(|&(key, _)| input.key_pressed(key))
        });
        if let Some((_, direction)) = pressed {
            self.puzzle.slide_direction(direction);
        }
    }
}

impl Game for SlidingGame {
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
        Cow::Owned(if self.puzzle.is_solved() {
            format!("Solved in {} moves", self.puzzle.moves())
        } else {
            format!("Moves: {}", self.puzzle.moves())
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for size in SlidingPuzzle::MIN_SIZE..=SlidingPuzzle::MAX_SIZE {
                let selected = self.puzzle.size() == size;
                let label = format!("{size}x{size}");
                if ui.selectable_label(selected, label).clicked() && !selected {
                    *self = Self::new(size, random_seed());
                }
            }
        });
        ui.separator();

        let size = self.puzzle.size();
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), size, size, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if response.clicked()
            && let Some((x, y)) = response
                .interact_pointer_pos()
                .and_then(|p| layout.cell_at(p))
        {
            self.puzzle.slide(y * size + x);
        }
        self.handle_keys(ui);

        let painter = ui.painter();
        let visuals = ui.visuals();
        let tile_fill = visuals.selection.bg_fill;
        let text = visuals.strong_text_color();
        let edge = Stroke::new(1.0, visuals.weak_text_color());
        for (position, &tile) in self.puzzle.tiles().iter().enumerate() {
            if tile == 0 {
                continue;
            }
            let rect = layout.cell_rect(position % size, position / size);
            let inner = rect.shrink(rect.width() * 0.04);
            painter.rect(
                inner,
                CornerRadius::same(6),
                tile_fill,
                edge,
                StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                tile.to_string(),
                FontId::proportional(rect.width() * 0.4),
                text,
            );
        }
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    fn harness() -> Harness<'static, SlidingGame> {
        Harness::builder().with_size([600.0, 500.0]).build_ui_state(
            |ui, game: &mut SlidingGame| game.ui(ui),
            SlidingGame::new(4, 3),
        )
    }

    #[test]
    fn clicking_a_tile_next_to_the_gap_slides_it() {
        let mut harness = harness();
        harness.run();
        let size = 4;
        let gap = harness
            .state()
            .puzzle
            .tiles()
            .iter()
            .position(|&t| t == 0)
            .expect("gap");
        // The tile left of the gap, or right of it in the first column.
        let neighbor = if gap % size > 0 { gap - 1 } else { gap + 1 };
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(neighbor % size, neighbor / size)
            .center();

        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();

        assert_eq!(harness.state().puzzle.moves(), 1);
        assert_eq!(harness.state().puzzle.tiles()[neighbor], 0);
    }

    #[test]
    fn arrow_keys_slide_tiles() {
        let mut harness = harness();
        harness.run();

        // From any gap position, at least one of these two directions can move a tile.
        harness.key_press(Key::ArrowLeft);
        harness.run();
        harness.key_press(Key::ArrowRight);
        harness.run();

        assert!(harness.state().puzzle.moves() >= 1);
    }

    #[test]
    fn new_game_keeps_the_size() {
        let mut game = SlidingGame::new(5, 1);

        game.new_game();

        assert_eq!(game.puzzle.size(), 5);
        assert_eq!(game.puzzle.moves(), 0);
    }
}
