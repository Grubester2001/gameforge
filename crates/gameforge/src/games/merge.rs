//! Number Merge board: size picker, score, tiles colored by value, arrow keys, WASD and
//! swipes, and a hint arrow.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Key, Pos2, Role, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, ecolor::HsvaGamma, vec2,
};
use gameforge_core::merge::{Direction, NumberMerge, SIZES, TARGET};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::{HINT_COLOR, HintRequest};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::label_region;
use crate::stats::Outcome;

const MAX_CELL: f32 = 110.0;

/// How far, in points, a drag must travel to count as a swipe.
const SWIPE_DISTANCE: f32 = 24.0;

/// The keys that slide tiles: arrows, and W A S D for players who prefer them.
const KEYS: [(Key, Direction); 8] = [
    (Key::ArrowUp, Direction::Up),
    (Key::ArrowDown, Direction::Down),
    (Key::ArrowLeft, Direction::Left),
    (Key::ArrowRight, Direction::Right),
    (Key::W, Direction::Up),
    (Key::S, Direction::Down),
    (Key::A, Direction::Left),
    (Key::D, Direction::Right),
];

/// The screen offset of one step toward `direction`.
const fn unit(direction: Direction) -> Vec2 {
    match direction {
        Direction::Up => vec2(0.0, -1.0),
        Direction::Down => vec2(0.0, 1.0),
        Direction::Left => vec2(-1.0, 0.0),
        Direction::Right => vec2(1.0, 0.0),
    }
}

/// The direction of a drag, or `None` when it was too short to be a swipe.
fn swipe(delta: Vec2) -> Option<Direction> {
    if delta.length() < SWIPE_DISTANCE {
        return None;
    }
    Some(if delta.x.abs() > delta.y.abs() {
        if delta.x > 0.0 {
            Direction::Right
        } else {
            Direction::Left
        }
    } else if delta.y > 0.0 {
        Direction::Down
    } else {
        Direction::Up
    })
}

/// A tile's fill: hues step from cool blue for small tiles toward warm gold at the target,
/// and stay gold beyond it.
fn tile_fill(exponent: u8) -> Color32 {
    let step = f32::from(exponent.min(TARGET) - 1) / f32::from(TARGET - 1);
    // Hue climbs from 0.60 (blue) through violet and red, wrapping past 1, to 0.12 (gold).
    let hue = (0.60 + step * 0.52).rem_euclid(1.0);
    HsvaGamma {
        h: hue,
        s: 0.6 + step * 0.3,
        v: 0.42 + step * 0.2,
        a: 1.0,
    }
    .into()
}

/// The number a tile shows: 2 to the `exponent`.
fn tile_value(exponent: u8) -> u64 {
    1 << exponent
}

/// Number Merge as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct MergeGame {
    puzzle: NumberMerge,
    #[serde(skip)]
    hint: HintRequest,
    /// Where the current drag began. Not saved.
    #[serde(skip)]
    swipe_start: Option<Pos2>,
    layout: Option<GridLayout>,
}

impl MergeGame {
    /// Start a `size` x `size` game placed by `seed`.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        Self {
            puzzle: NumberMerge::new(size, seed),
            hint: HintRequest::default(),
            swipe_start: None,
            layout: None,
        }
    }

    /// The direction the hint points, once the player has asked and until they move.
    fn hinted(&self) -> Option<Direction> {
        self.hint
            .showing(self.puzzle.moves())
            .then(|| self.puzzle.hint())
            .flatten()
    }

    /// Restart on a `size` board, keeping the best score.
    fn restart(&mut self, size: usize) {
        self.puzzle.restart(size, random_seed());
        self.hint = HintRequest::default();
    }

    fn handle_keys(&mut self, ui: &Ui) {
        let pressed = ui.input(|input| {
            KEYS.into_iter()
                .find(|&(key, _)| input.key_pressed(key))
                .map(|(_, direction)| direction)
        });
        if let Some(direction) = pressed {
            self.puzzle.slide(direction);
        }
    }

    fn paint_tiles(&self, ui: &Ui, layout: &GridLayout) {
        let size = self.puzzle.size();
        let painter = ui.painter();
        let visuals = ui.visuals();
        let empty_fill = visuals.faint_bg_color;
        let spawned_edge = Stroke::new(2.0, visuals.strong_text_color());
        for (position, &exponent) in self.puzzle.tiles().iter().enumerate() {
            let rect = layout.cell_rect(position % size, position / size);
            label_region(ui, rect, ("square", position), || {
                let what = match exponent {
                    0 => Cow::Borrowed("empty"),
                    _ => Cow::Owned(tile_value(exponent).to_string()),
                };
                let text = format!("{}: {what}", layout.place_name(position));
                WidgetInfo::labeled(Role::Cell, true, text)
            });
            let inner = rect.shrink(rect.width() * 0.05);
            let radius = CornerRadius::same(6);
            if exponent == 0 {
                painter.rect_filled(inner, radius, empty_fill);
                continue;
            }
            painter.rect_filled(inner, radius, tile_fill(exponent));
            if self.puzzle.spawned() == Some(position) {
                painter.rect_stroke(inner, radius, spawned_edge, StrokeKind::Inside);
            }
            let label = tile_value(exponent).to_string();
            // Exact: a label is at most a few digits long.
            #[allow(clippy::cast_precision_loss)]
            let digits = label.len().max(2) as f32;
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(rect.width() * 0.8 / digits),
                Color32::WHITE,
            );
        }
    }

    /// Draw the hint as a broad arrow across the board.
    fn paint_hint(&self, ui: &Ui, layout: &GridLayout) {
        let Some(direction) = self.hinted() else {
            return;
        };
        let rect = layout.rect();
        let reach = unit(direction) * rect.width().min(rect.height()) * 0.3;
        let origin: Pos2 = rect.center() - reach;
        let stroke = Stroke::new(rect.width() * 0.025, HINT_COLOR);
        ui.painter().arrow(origin, reach * 2.0, stroke);
    }
}

impl Game for MergeGame {
    fn outcome(&self) -> Option<Outcome> {
        if self.puzzle.is_won() {
            Some(Outcome::Won)
        } else {
            (!self.puzzle.can_move()).then_some(Outcome::Lost)
        }
    }

    fn new_game(&mut self) {
        self.restart(self.puzzle.size());
    }

    fn can_undo(&self) -> bool {
        self.puzzle.can_undo()
    }

    fn undo(&mut self) {
        self.puzzle.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let score = self.puzzle.score();
        let best = self.puzzle.best();
        let state = if !self.puzzle.can_move() {
            "No moves left. "
        } else if self.puzzle.is_won() {
            "Reached 2048! "
        } else {
            ""
        };
        Cow::Owned(format!("{state}Score: {score}   Best: {best}"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for size in SIZES {
                let selected = self.puzzle.size() == size;
                if ui
                    .selectable_label(selected, format!("{size}x{size}"))
                    .clicked()
                    && !selected
                {
                    self.restart(size);
                }
            }
            ui.separator();
            self.hint
                .button(ui, self.puzzle.can_move(), self.puzzle.moves());
        });
        ui.separator();

        let size = self.puzzle.size();
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), size, size, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::drag());
        if response.drag_started() {
            // The swipe starts where the button went down, not where it first moved.
            self.swipe_start = ui.input(|input| input.pointer.press_origin());
        }
        if response.drag_stopped()
            && let (Some(start), Some(end)) =
                (self.swipe_start.take(), response.interact_pointer_pos())
            && let Some(direction) = swipe(end - start)
        {
            self.puzzle.slide(direction);
        }
        self.handle_keys(ui);

        self.paint_tiles(ui, &layout);
        self.paint_hint(ui, &layout);
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness() -> Harness<'static, MergeGame> {
        Harness::builder()
            .with_size([600.0, 560.0])
            .build_ui_state(|ui, game: &mut MergeGame| game.ui(ui), MergeGame::new(4, 3))
    }

    /// Press each slide key in turn until one moves a tile.
    fn press_until_moved(harness: &mut Harness<'static, MergeGame>, keys: &[Key]) {
        for &key in keys {
            harness.key_press(key);
            harness.run();
            if harness.state().puzzle.moves() > 0 {
                return;
            }
        }
        panic!("no key moved a tile");
    }

    #[test]
    fn arrow_keys_and_wasd_slide_tiles() {
        for keys in [
            [
                Key::ArrowLeft,
                Key::ArrowRight,
                Key::ArrowUp,
                Key::ArrowDown,
            ],
            [Key::A, Key::D, Key::W, Key::S],
        ] {
            let mut harness = harness();
            harness.run();

            press_until_moved(&mut harness, &keys);

            assert_eq!(harness.state().puzzle.moves(), 1);
        }
    }

    #[test]
    fn a_swipe_slides_tiles() {
        let mut harness = harness();
        harness.run();
        let rect = harness.state().layout.expect("laid out").rect();
        let before = harness.state().puzzle.tiles().to_vec();

        // Try swipes in each direction until one changes the board.
        for direction in [Direction::Left, Direction::Right, Direction::Up] {
            let start = rect.center();
            let end = start + unit(direction) * rect.width() * 0.3;
            harness.hover_at(start);
            harness.drag_at(start);
            harness.step();
            harness.hover_at(start.lerp(end, 0.5));
            harness.step();
            harness.hover_at(end);
            harness.step();
            harness.drop_at(end);
            harness.run();
            if harness.state().puzzle.moves() > 0 {
                break;
            }
        }

        assert_eq!(harness.state().puzzle.moves(), 1);
        assert_ne!(harness.state().puzzle.tiles(), before);
    }

    #[test]
    fn hint_shows_until_the_next_move() {
        let mut harness = harness();
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();
        let direction = harness.state().hinted().expect("a hint shows");
        assert!(harness.state_mut().puzzle.slide(direction));
        harness.run();

        assert_eq!(harness.state().hinted(), None);
    }

    #[test]
    fn short_drags_are_not_swipes() {
        assert_eq!(swipe(vec2(5.0, 3.0)), None);
        assert_eq!(swipe(vec2(-40.0, 10.0)), Some(Direction::Left));
        assert_eq!(swipe(vec2(10.0, 50.0)), Some(Direction::Down));
    }

    #[test]
    fn new_game_keeps_the_size_and_best_score() {
        let mut game = MergeGame::new(6, 1);
        while game.puzzle.score() == 0 {
            let direction = game.puzzle.hint().expect("a move exists");
            game.puzzle.slide(direction);
        }
        let best = game.puzzle.best();

        game.new_game();

        assert_eq!(game.puzzle.size(), 6);
        assert_eq!((game.puzzle.score(), game.puzzle.best()), (0, best));
        assert_eq!(game.outcome(), None);
    }

    #[test]
    fn tile_colors_differ_by_value_up_to_the_target() {
        let fills: Vec<Color32> = (1..=TARGET).map(tile_fill).collect();

        assert!(fills.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(tile_fill(TARGET + 3), tile_fill(TARGET));
    }
}
