//! Block Drop screen: the well with its falling shape and landing outline, and the next
//! shape beside it.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Key, Rect, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, vec2,
};
use gameforge_core::block_drop::{BlockDrop, COLUMNS, Finish, ROWS, Shape, TARGET_LINES, preview};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::arcade::{self, ArcadeClock};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::label_region;
use crate::sound::{self, Cue};
use crate::stats::Outcome;

/// Largest square size, in points.
const MAX_CELL: f32 = 32.0;
/// The width of the side panel showing the next shape, in squares.
const SIDE_COLUMNS: usize = 5;

/// What each key does to the falling shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Left,
    Right,
    Clockwise,
    Counterclockwise,
    SoftDrop,
    HardDrop,
}

/// The keys of each action.
const KEYS: [(Key, Action); 11] = [
    (Key::ArrowLeft, Action::Left),
    (Key::A, Action::Left),
    (Key::ArrowRight, Action::Right),
    (Key::D, Action::Right),
    (Key::ArrowUp, Action::Clockwise),
    (Key::W, Action::Clockwise),
    (Key::X, Action::Clockwise),
    (Key::Z, Action::Counterclockwise),
    (Key::ArrowDown, Action::SoftDrop),
    (Key::S, Action::SoftDrop),
    (Key::Space, Action::HardDrop),
];

/// A color for each shape, in the order of [`Shape::ALL`].
const fn shape_color(shape: Shape) -> Color32 {
    match shape {
        Shape::I => Color32::from_rgb(0, 172, 193),
        Shape::O => Color32::from_rgb(253, 216, 53),
        Shape::T => Color32::from_rgb(142, 36, 170),
        Shape::S => Color32::from_rgb(67, 160, 71),
        Shape::Z => Color32::from_rgb(229, 57, 53),
        Shape::J => Color32::from_rgb(30, 136, 229),
        Shape::L => Color32::from_rgb(251, 140, 0),
    }
}

/// Block Drop as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct BlockDropGame {
    game: BlockDrop,
    clock: ArcadeClock,
}

impl BlockDropGame {
    /// Start a game whose shapes are shuffled by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            game: BlockDrop::new(seed),
            clock: ArcadeClock::default(),
        }
    }

    /// Apply each key pressed this frame; any of them also starts or resumes play.
    fn handle_keys(&mut self, ui: &Ui) {
        if self.game.finish().is_some() {
            return;
        }
        // Enter drops too, for game controllers (whose A button stands for it).
        let actions = KEYS
            .into_iter()
            .chain([(Key::Enter, Action::HardDrop)])
            .filter(|&(key, _)| arcade::pressed(ui, &[key]));
        for (_, action) in actions {
            self.clock.run();
            let landed = self.apply(action);
            self.landed(landed);
        }
    }

    /// Do `action` to the falling shape.
    ///
    /// # Returns
    ///
    /// The rows cleared when it set the shape in place. A slide or turn that does not fit
    /// does nothing.
    fn apply(&mut self, action: Action) -> Option<u32> {
        match action {
            Action::Left | Action::Right => {
                self.game.shift(if action == Action::Left { -1 } else { 1 });
            }
            Action::Clockwise | Action::Counterclockwise => {
                self.game.rotate(action == Action::Clockwise);
            }
            Action::SoftDrop => return self.game.soft_drop(),
            Action::HardDrop => return Some(self.game.hard_drop()),
        }
        None
    }

    /// Run the falls due this frame.
    fn advance(&mut self, ui: &Ui) {
        for _ in 0..self.clock.steps(ui, self.game.fall_seconds()) {
            let landed = self.game.fall();
            self.landed(landed);
        }
    }

    /// Sound a shape setting in place, and stop the clock when the game ends.
    fn landed(&mut self, landed: Option<u32>) {
        if landed.is_some() {
            sound::cue(Cue::Piece);
        }
        if self.game.finish().is_some() {
            self.clock.pause();
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        painter.rect_filled(layout.rect(), 2, ui.visuals().extreme_bg_color);
        let round = CornerRadius::same(3);
        let square = |column: usize, row: usize| layout.cell_rect(column, row).shrink(1.0);
        for (index, filled) in self.game.well().iter().enumerate() {
            if let Some(shape) = filled {
                painter.rect_filled(
                    square(index % COLUMNS, index / COLUMNS),
                    round,
                    shape_color(*shape),
                );
            }
        }
        if self.game.finish().is_some() {
            return;
        }
        let piece = self.game.piece();
        let color = shape_color(piece.shape());
        let in_well = |(column, row): (i8, i8)| {
            Some((usize::try_from(column).ok()?, usize::try_from(row).ok()?))
        };
        let outline = Stroke::new(2.0, color);
        for (column, row) in self.game.ghost().squares().filter_map(in_well) {
            painter.rect_stroke(square(column, row), round, outline, StrokeKind::Inside);
        }
        for (column, row) in piece.squares().filter_map(in_well) {
            painter.rect_filled(square(column, row), round, color);
        }
    }

    /// Draw "Next" and the next shape at the top left of `area`, squares of `cell` points.
    fn paint_next(&self, ui: &Ui, area: Rect, cell: f32) {
        let painter = ui.painter();
        let next = self.game.next();
        painter.text(
            area.left_top(),
            Align2::LEFT_TOP,
            "Next",
            FontId::proportional(cell * 0.6),
            ui.visuals().text_color(),
        );
        let origin = area.left_top() + vec2(0.0, cell);
        for (column, row) in preview(next) {
            let min = origin + vec2(f32::from(column), f32::from(row)) * cell;
            let rect = Rect::from_min_size(min, vec2(cell, cell)).shrink(1.0);
            painter.rect_filled(rect, CornerRadius::same(3), shape_color(next));
        }
    }

    /// What a screen reader hears for the well.
    fn describe(&self) -> String {
        let heights = (0..COLUMNS).map(|column| {
            (0..ROWS)
                .find(|&row| self.game.well()[row * COLUMNS + column].is_some())
                .map_or(0, |row| ROWS - row)
        });
        let heights: Vec<String> = heights.map(|height| height.to_string()).collect();
        format!(
            "Falling {:?} shape, next {:?}. Column heights: {}",
            self.game.piece().shape(),
            self.game.next(),
            heights.join(", "),
        )
    }
}

impl Game for BlockDropGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.finish().map(|finish| match finish {
            Finish::Won => Outcome::Won,
            Finish::ToppedOut => Outcome::Lost,
        })
    }

    fn new_game(&mut self) {
        self.game.restart(random_seed());
        self.clock.pause();
    }

    fn status(&self) -> Cow<'_, str> {
        let (lines, score, best) = (self.game.lines(), self.game.score(), self.game.best());
        let level = self.game.level();
        Cow::Owned(match self.game.finish() {
            Some(Finish::Won) => format!("{TARGET_LINES} lines cleared! You win with {score}"),
            Some(Finish::ToppedOut) => {
                format!("Topped out after {lines} lines with {score}   Best: {best}")
            }
            None if !self.clock.is_running() => {
                format!("Paused: press P or a game key   Lines: {lines} of {TARGET_LINES}")
            }
            None => format!(
                "Lines: {lines} of {TARGET_LINES}   Level {level}   Score: {score}   Best: {best}"
            ),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.clock.pause_button(ui, self.game.finish().is_none());
        });
        ui.separator();
        self.handle_keys(ui);
        self.advance(ui);
        let area = ui.available_rect_before_wrap();
        // Lay out the well and the side panel together, then split off the panel.
        let both = GridLayout::fit(area, COLUMNS + SIDE_COLUMNS, ROWS, MAX_CELL);
        let cell = both.cell();
        let well_rect =
            Rect::from_min_max(both.rect().min, both.cell_rect(COLUMNS - 1, ROWS - 1).max);
        let well = GridLayout::fit(well_rect, COLUMNS, ROWS, MAX_CELL);
        ui.allocate_rect(both.rect(), Sense::hover());
        label_region(ui, well.rect(), "block_well", || {
            WidgetInfo::labeled(Role::Image, true, self.describe())
        });
        self.paint(ui, &well);
        let side = Rect::from_min_max(
            well.rect().right_top() + vec2(cell, 0.0),
            both.rect().right_bottom(),
        );
        self.paint_next(ui, side, cell);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    fn harness() -> Harness<'static, BlockDropGame> {
        Harness::builder()
            .with_step_dt(1.0 / 60.0)
            .with_size([800.0, 720.0])
            .build_ui_state(
                |ui, game: &mut BlockDropGame| game.ui(ui),
                BlockDropGame::new(1),
            )
    }

    #[test]
    fn a_new_game_waits_until_a_key_is_pressed() {
        let mut harness = harness();
        let start = harness.state().game.piece();

        harness.run_steps(120);

        assert_eq!(harness.state().game.piece(), start);
        assert!(harness.state().status().starts_with("Paused"));
    }

    #[test]
    fn keys_slide_turn_and_drop_the_shape() {
        let mut harness = harness();
        let before = harness.state().game.piece();

        harness.key_press(Key::ArrowLeft);
        harness.step();
        let slid = harness.state().game.piece();
        assert_ne!(slid, before);

        harness.key_press(Key::Space);
        harness.step();

        assert_eq!(harness.state().game.well().iter().flatten().count(), 4);
        assert!(harness.state().game.score() > 0);
    }

    #[test]
    fn time_makes_the_shape_fall_while_playing() {
        let mut harness = harness();
        harness.key_press(Key::ArrowRight);
        harness.step();
        let row_of = |game: &BlockDropGame| game.game.piece().squares().map(|(_, row)| row).max();
        let before = row_of(harness.state());

        // A second and a half at level 1 is at least one fall.
        harness.run_steps(90);

        assert!(row_of(harness.state()) > before);
    }

    #[test]
    fn topping_out_loses_and_a_saved_game_resumes_paused() -> anyhow::Result<()> {
        let mut game = BlockDropGame::new(2);
        while game.game.finish().is_none() {
            game.game.hard_drop();
        }
        assert_eq!(game.outcome(), Some(Outcome::Lost));
        assert!(game.status().starts_with("Topped out"));

        game.new_game();
        game.clock.run();
        let resumed: BlockDropGame = ron::from_str(&ron::to_string(&game)?)?;

        assert_eq!(resumed.outcome(), None);
        assert!(!resumed.clock.is_running());
        Ok(())
    }
}
