//! Memory Match board: size and player pickers, face-down cards and painted pictures.

use std::borrow::Cow;
use std::time::Duration;

use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, vec2,
};
use gameforge_core::memory::{BoardSize, Flip, MemoryMatch};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::paint_card_back;
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::sound::{self, Cue};
use crate::stats::Outcome;
use crate::stopwatch::Stopwatch;

/// Largest card side in points.
const MAX_CELL: f32 = 110.0;
/// Seconds a mismatched pair stays face up.
const MISMATCH_SECONDS: f64 = 1.0;
/// Picture colors; with 8 shapes they make the 32 pictures. They come from the Okabe-Ito
/// palette and differ in brightness too, so colourblind players can tell them apart.
const PICTURE_COLORS: [Color32; 4] = [
    Color32::from_rgb(213, 94, 0),
    Color32::from_rgb(0, 114, 178),
    Color32::from_rgb(0, 158, 115),
    Color32::from_rgb(240, 228, 66),
];
/// Names of [`PICTURE_COLORS`], for screen readers.
const COLOR_NAMES: [&str; 4] = ["orange", "blue", "green", "yellow"];
/// Names of the eight shapes `paint_picture` draws, for screen readers.
const SHAPE_NAMES: [&str; 8] = [
    "circle",
    "square",
    "triangle",
    "diamond",
    "hexagon",
    "ring",
    "upside-down triangle",
    "two dots",
];
/// Border color of a found pair in a two-player game, by player.
const PLAYER_COLORS: [Color32; 2] = [
    Color32::from_rgb(66, 135, 245),
    Color32::from_rgb(255, 143, 0),
];

/// The Memory Match game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct MemoryGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: MemoryMatch,
    stopwatch: Stopwatch,
    /// `ui.input().time` when the showing mismatch was turned over. Not saved, being UI
    /// time; a resumed game shows a waiting mismatch afresh.
    #[serde(skip)]
    mismatch_at: Option<f64>,
    layout: Option<GridLayout>,
}

impl MemoryGame {
    /// Deal a game of `size` for `players` (1 or 2), laid out by `seed`.
    #[must_use]
    pub fn new(size: BoardSize, players: u8, seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: MemoryMatch::new(size, players, seed),
            stopwatch: Stopwatch::default(),
            mismatch_at: None,
            layout: None,
        }
    }

    fn pickers(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (size, players) = (self.game.size(), self.game.players());
            for option in BoardSize::ALL {
                if ui.selectable_label(size == option, option.name()).clicked() && size != option {
                    *self = Self::new(option, players, random_seed());
                }
            }
            ui.separator();
            for (count, label) in [(1, "1 player"), (2, "2 players")] {
                if ui.selectable_label(players == count, label).clicked() && players != count {
                    *self = Self::new(size, count, random_seed());
                }
            }
        });
        ui.separator();
    }

    /// Turn a showing mismatch back over once it has been seen long enough.
    fn expire_mismatch(&mut self, now: f64) {
        if let Some(shown_at) = self.mismatch_at {
            let remaining = MISMATCH_SECONDS - (now - shown_at);
            if remaining <= 0.0 || !self.game.has_mismatch() {
                self.game.hide_mismatch();
                self.mismatch_at = None;
            }
        }
    }

    fn paint(&self, painter: &Painter, layout: &GridLayout, ui: &Ui) {
        let side = self.game.size().side();
        let face_fill = ui.visuals().extreme_bg_color;
        let edge = Stroke::new(1.0, ui.visuals().weak_text_color());
        for index in 0..side * side {
            let cell = layout.cell_rect(index % side, index / side);
            let rect = cell.shrink(cell.width() * 0.05);
            let Some(picture) = self.game.visible_picture(index) else {
                paint_card_back(painter, rect);
                continue;
            };
            let border = match self.game.found_by(index) {
                Some(player) if self.game.players() == 2 => {
                    Stroke::new(3.0, PLAYER_COLORS[usize::from(player)])
                }
                Some(_) | None => edge,
            };
            let rounding = CornerRadius::same(6);
            painter.rect(rect, rounding, face_fill, border, StrokeKind::Inside);
            let found = self.game.found_by(index).is_some();
            paint_picture(painter, rect.shrink(rect.width() * 0.2), picture, found);
        }
    }
}

/// Draw picture `picture` (0 to 31): shape `picture % 8` in color `picture / 8`.
/// Found pairs are drawn faded so the cards still in play stand out.
fn paint_picture(painter: &Painter, rect: Rect, picture: u8, faded: bool) {
    let color = PICTURE_COLORS[usize::from(picture / 8) % PICTURE_COLORS.len()];
    let color = if faded {
        color.gamma_multiply(0.45)
    } else {
        color
    };
    let (center, radius) = (rect.center(), rect.width() / 2.0);
    let polygon = |corners: usize, turn: f32| {
        // Regular polygon with `corners` points, rotated by `turn` of a full circle.
        #[allow(clippy::cast_precision_loss)] // at most 6 corners
        let points = (0..corners)
            .map(|corner| {
                let angle = std::f32::consts::TAU * (corner as f32 / corners as f32 + turn);
                center + radius * vec2(angle.cos(), angle.sin())
            })
            .collect();
        Shape::convex_polygon(points, color, Stroke::NONE)
    };
    let shape = match picture % 8 {
        0 => Shape::circle_filled(center, radius, color),
        1 => Shape::rect_filled(rect.shrink(radius * 0.15), 0.0, color),
        2 => polygon(3, -0.25),
        3 => polygon(4, 0.0),
        4 => polygon(6, 0.0),
        5 => Shape::circle_stroke(center, radius * 0.8, Stroke::new(radius * 0.3, color)),
        6 => polygon(3, 0.25),
        _ => Shape::Vec(two_dots(center, radius, color)),
    };
    painter.add(shape);
}

fn two_dots(center: Pos2, radius: f32, color: Color32) -> Vec<Shape> {
    let offset = vec2(radius * 0.5, 0.0);
    [center - offset, center + offset]
        .map(|dot| Shape::circle_filled(dot, radius * 0.45, color))
        .to_vec()
}

impl Game for MemoryGame {
    fn outcome(&self) -> Option<Outcome> {
        // Two players at the screen have no single winner to credit.
        (self.game.players() == 1 && self.game.is_over()).then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(self.game.size(), self.game.players(), random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        let [first, second] = self.game.scores();
        let turns = self.game.turns();
        Cow::Owned(match (self.game.players(), self.game.is_over()) {
            (1, false) => {
                let pairs = self.game.size().side().pow(2) / 2;
                let seconds = self.stopwatch.seconds();
                format!("Turns: {turns}    Pairs: {first} of {pairs}    Time: {seconds} s")
            }
            (1, true) => format!(
                "All pairs found in {turns} turns and {} s",
                self.stopwatch.seconds()
            ),
            (_, false) => format!(
                "Player 1: {first}    Player 2: {second}    Player {} to play",
                self.game.current_player() + 1
            ),
            (_, true) if first == second => format!("A tie, {first} pairs each"),
            (_, true) => {
                let winner = if first > second { 1 } else { 2 };
                let (high, low) = (first.max(second), first.min(second));
                format!("Player {winner} wins, {high} pairs to {low}")
            }
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.pickers(ui);
        let now = ui.input(|input| input.time);
        if self.game.has_mismatch() {
            // Only a resumed game has a mismatch showing with no time it was shown at.
            self.mismatch_at.get_or_insert(now);
        }
        self.expire_mismatch(now);
        if self.mismatch_at.is_some() {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(MISMATCH_SECONDS));
        }

        let side = self.game.size().side();
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), side, side, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
        {
            match self.game.flip(y * side + x) {
                Flip::Mismatch => {
                    sound::cue(Cue::Card);
                    self.mismatch_at = Some(now);
                }
                Flip::First | Flip::Match => {
                    sound::cue(Cue::Card);
                    self.mismatch_at = None;
                }
                Flip::Ignored => {}
            }
        }
        let started = self.game.turns() > 0 || self.game.has_mismatch();
        let solo = self.game.players() == 1;
        self.stopwatch
            .update(ui, solo && started && !self.game.is_over());
        self.paint(ui.painter(), &layout, ui);
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                let place = layout.place_name(index);
                let Some(picture) = self.game.visible_picture(index) else {
                    return format!("{place}: face down");
                };
                let picture = usize::from(picture);
                let color = COLOR_NAMES[picture / 8 % COLOR_NAMES.len()];
                let shape = SHAPE_NAMES[picture % 8];
                let found = if self.game.found_by(index).is_some() {
                    ", matched"
                } else {
                    ""
                };
                format!("{place}: {color} {shape}{found}")
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(players: u8) -> Harness<'static, MemoryGame> {
        let mut harness = Harness::builder().with_size([700.0, 600.0]).build_ui_state(
            |ui, game: &mut MemoryGame| game.ui(ui),
            MemoryGame::new(BoardSize::Small, players, 6),
        );
        harness.run();
        harness
    }

    fn click_card(harness: &mut Harness<'_, MemoryGame>, index: usize) {
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(index % 4, index / 4)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    /// Two cards with different pictures.
    fn mismatched_pair(game: &MemoryGame) -> (usize, usize) {
        let mut probe = game.game.clone();
        probe.flip(0);
        let other = (1..16)
            .find(|&index| {
                let mut trial = probe.clone();
                trial.flip(index) == Flip::Mismatch
            })
            .expect("some card differs from card 0");
        (0, other)
    }

    #[test]
    fn clicking_two_different_cards_passes_the_turn() {
        let mut harness = harness(2);
        let (first, second) = mismatched_pair(harness.state());

        click_card(&mut harness, first);
        click_card(&mut harness, second);

        let state = harness.state();
        assert!(state.game.has_mismatch());
        assert_eq!(state.game.current_player(), 1);
        assert!(state.status().contains("Player 2 to play"));
    }

    #[test]
    fn a_resumed_mismatch_still_turns_back() {
        let mut game = MemoryGame::new(BoardSize::Small, 1, 6);
        let (first, second) = mismatched_pair(&game);
        game.game.flip(first);
        game.game.flip(second);
        game.mismatch_at = Some(500.0);
        let saved = ron::to_string(&game).expect("the game saves");
        let resumed: MemoryGame = ron::from_str(&saved).expect("and loads back");
        assert_eq!(
            resumed.mismatch_at, None,
            "the old session's time is not kept"
        );

        let mut harness = Harness::new_ui_state(|ui, game: &mut MemoryGame| game.ui(ui), resumed);
        // One frame: the harness clock moves on a large step each frame.
        harness.step();
        assert!(harness.state().game.has_mismatch(), "shown afresh");
        harness.state_mut().expire_mismatch(MISMATCH_SECONDS + 1.0);

        assert!(!harness.state().game.has_mismatch());
    }

    #[test]
    fn mismatch_turns_back_after_a_second() {
        let mut game = MemoryGame::new(BoardSize::Small, 1, 6);
        let (first, second) = mismatched_pair(&game);
        game.game.flip(first);
        game.game.flip(second);
        game.mismatch_at = Some(10.0);

        game.expire_mismatch(10.5);
        assert!(game.game.has_mismatch());
        game.expire_mismatch(11.1);

        assert!(!game.game.has_mismatch());
        assert_eq!(game.mismatch_at, None);
    }

    #[test]
    fn pickers_redeal_at_the_chosen_size_and_players() {
        let mut harness = harness(1);

        harness.get_by_label("8x8").click();
        harness.run();
        harness.get_by_label("2 players").click();
        harness.run();

        let game = &harness.state().game;
        assert_eq!((game.size(), game.players()), (BoardSize::Large, 2));
    }

    #[test]
    fn solo_status_counts_turns_and_pairs() {
        let game = MemoryGame::new(BoardSize::Medium, 1, 1);

        assert_eq!(game.status(), "Turns: 0    Pairs: 0 of 18    Time: 0 s");
    }
}
