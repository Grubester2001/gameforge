//! Lights Out board: a 5x5 grid of lights toggled by clicking.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Sense, Stroke, StrokeKind, Ui};
use gameforge_core::lights_out::{LightsOut, SIZE};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::{HintRequest, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 90.0;
const LIGHT_ON: Color32 = Color32::from_rgb(240, 196, 64);

/// The Lights Out game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct LightsOutGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: LightsOut,
    #[serde(skip)]
    hint: HintRequest,
    layout: Option<GridLayout>,
}

impl LightsOutGame {
    /// Start the puzzle chosen by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: LightsOut::new(seed),
            hint: HintRequest::default(),
            layout: None,
        }
    }
}

impl Game for LightsOutGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.is_solved().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        self.game.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        Cow::Owned(if self.game.is_solved() {
            format!("Solved in {} presses", self.game.presses())
        } else {
            format!("Presses: {}", self.game.presses())
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.hint
            .button(ui, !self.game.is_solved(), self.game.presses());
        ui.separator();
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), SIZE, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|p| layout.cell_at(p))
        {
            self.game.press(x, y);
        }

        let painter = ui.painter();
        let off = ui.visuals().extreme_bg_color;
        let edge = Stroke::new(1.0, ui.visuals().weak_text_color());
        for y in 0..SIZE {
            for x in 0..SIZE {
                let rect = layout.cell_rect(x, y);
                let fill = if self.game.is_on(x, y) { LIGHT_ON } else { off };
                let light = rect.shrink(rect.width() * 0.08);
                painter.rect(light, CornerRadius::same(8), fill, edge, StrokeKind::Inside);
            }
        }
        if let Some((x, y)) = self
            .game
            .hint()
            .filter(|_| self.hint.showing(self.game.presses()))
        {
            paint_hint(painter, layout.cell_rect(x, y));
        }
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                let on = self.game.is_on(index % SIZE, index / SIZE);
                format!(
                    "{}: {}",
                    layout.place_name(index),
                    if on { "on" } else { "off" }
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

    #[test]
    fn clicking_a_light_presses_it_and_undo_reverts() {
        let mut harness = Harness::builder().with_size([600.0, 500.0]).build_ui_state(
            |ui, game: &mut LightsOutGame| game.ui(ui),
            LightsOutGame::new(2),
        );
        harness.run();
        let before: Vec<bool> = (0..SIZE)
            .map(|x| harness.state().game.is_on(x, 0))
            .collect();
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(1, 0)
            .center();

        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();

        let game = &harness.state().game;
        assert_eq!(game.presses(), 1);
        assert_ne!(game.is_on(1, 0), before[1]);
        harness.state_mut().undo();
        assert_eq!(harness.state().game.presses(), 0);
    }

    #[test]
    fn hint_shows_a_light_of_the_solution_until_the_next_press() {
        let mut harness = Harness::builder().with_size([600.0, 500.0]).build_ui_state(
            |ui, game: &mut LightsOutGame| game.ui(ui),
            LightsOutGame::new(2),
        );
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();

        assert!(harness.state().hint.showing(0));
        let (x, y) = harness
            .state()
            .game
            .hint()
            .expect("an unsolved puzzle has a hint");
        harness.state_mut().game.press(x, y);
        harness.run();
        assert!(!harness.state().hint.showing(harness.state().game.presses()));
    }
}
