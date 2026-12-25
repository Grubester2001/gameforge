//! User interfaces of the playable games, one module per game, plus controls they share.

pub mod backgammon;
pub mod blackjack;
pub mod checkers;
pub mod chess;
pub mod code_breaker;
pub mod computer;
pub mod connect_four;
pub mod crazy_eights;
pub mod dots_and_boxes;
pub mod entry_board;
pub mod five_dice;
pub mod freecell;
pub mod go;
pub mod go_fish;
pub mod hangman;
pub mod hanoi;
pub mod hearts;
pub mod klondike;
pub mod lights_out;
pub mod mancala;
pub mod math_sudoku;
pub mod memory;
pub mod minesweeper;
pub mod nonogram;
pub mod poker;
pub mod reversi;
pub mod sea_battle;
pub mod shogi;
pub mod sliding;
pub mod spider;
pub mod sudoku;
pub mod tictactoe;
pub mod tile_pairs;
pub mod war;
pub mod word_guess;
pub mod word_search;

use std::time::Duration;

use eframe::egui::{Color32, Event, Pos2, ScrollArea, Shape, Stroke, Ui};
use gameforge_core::ai::Difficulty;
use serde::{Deserialize, Serialize};

/// The on-screen keyboard of the word games, in the familiar typewriter rows.
pub const KEY_ROWS: [&str; 3] = ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];

/// Size of one on-screen key, in points.
pub const KEY_SIZE: f32 = 38.0;

/// Space to leave on the left of an on-screen keyboard row `keys` keys wide (counting a
/// wide key as `keys` more), so the row is centred.
#[must_use]
pub fn key_row_indent(ui: &Ui, keys: f32) -> f32 {
    let width = keys * (KEY_SIZE + ui.spacing().item_spacing.x);
    ((ui.available_width() - width) / 2.0).max(0.0)
}

/// Letters typed on the real keyboard this frame, as they were typed.
#[must_use]
pub fn typed_letters(ui: &Ui) -> Vec<char> {
    ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Text(text) => Some(text.chars()),
                _ => None,
            })
            .flatten()
            .filter(char::is_ascii_alphabetic)
            .collect()
    })
}

/// How long an animation of `seconds` should run: zero when animations are turned off in
/// Settings, which sets egui's own animation time to zero.
#[must_use]
pub fn animation_seconds(ui: &Ui, seconds: f64) -> f64 {
    if ui.style().animation_time > 0.0 {
        seconds
    } else {
        0.0
    }
}

/// A short animation that started at a moment of UI time (`ui.input(|i| i.time)`).
///
/// Never saved with a game: UI time starts from zero each time the app opens, so a saved
/// start time would mean nothing in the next session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    started: f64,
    seconds: f64,
}

impl Tween {
    /// An animation starting at `now` that lasts `seconds`, or `None` for no animation
    /// (when `seconds` is zero, such as with animations turned off).
    #[must_use]
    pub fn new(now: f64, seconds: f64) -> Option<Self> {
        (seconds > 0.0).then_some(Self {
            started: now,
            seconds,
        })
    }

    /// How far along it is at `now`, from 0.0 at the start to 1.0 once finished.
    #[must_use]
    pub fn progress(self, now: f64) -> f64 {
        ((now - self.started) / self.seconds).clamp(0.0, 1.0)
    }

    /// Whether it is still playing at `now`.
    #[must_use]
    pub fn is_running(self, now: f64) -> bool {
        now - self.started < self.seconds
    }
}

/// Spaces out automatic actions, such as auto-complete, auto-play and computer turns, so a
/// person can follow them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Pacer {
    /// When the last action ran, in seconds of UI time. Not saved: UI time starts from
    /// zero each time the app opens, so a resumed game paces from the start of the session.
    #[serde(skip)]
    last: f64,
}

impl Pacer {
    /// Whether `interval` seconds have passed since the last action. When they have, the
    /// caller should act now and the clock restarts. Either way the screen keeps repainting
    /// until the next action is due.
    ///
    /// # Arguments
    ///
    /// * `ui` - Supplies the clock and schedules the repaint.
    /// * `interval` - Seconds between actions.
    pub fn ready(&mut self, ui: &Ui, interval: f64) -> bool {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(interval));
        let now = ui.input(|input| input.time);
        if now - self.last < interval {
            return false;
        }
        self.last = now;
        true
    }

    /// Restart the clock, so the next action waits a full interval from now. Call it while
    /// no automatic action is due, such as during your own turn.
    pub fn hold(&mut self, ui: &Ui) {
        self.last = ui.input(|input| input.time);
    }
}

/// Who the player faces in a two-player game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Opponent {
    /// The computer, at a difficulty level.
    Computer(Difficulty),
    /// A second person taking turns at the same computer.
    Human,
    /// A second person on another computer of the local network.
    Lan,
}

impl Default for Opponent {
    fn default() -> Self {
        Self::Computer(Difficulty::default())
    }
}

/// A row of buttons for choosing the opponent: three computer levels, two players at this
/// computer and, when `with_lan` is set, two players over the local network.
///
/// # Returns
///
/// The newly chosen opponent when the player picks a different one, otherwise `None`.
pub fn opponent_picker(ui: &mut Ui, current: Opponent, with_lan: bool) -> Option<Opponent> {
    let options = Difficulty::ALL
        .map(|difficulty| (Opponent::Computer(difficulty), difficulty.name()))
        .into_iter()
        .chain([(Opponent::Human, "2 players")])
        .chain(with_lan.then_some((Opponent::Lan, "LAN")));
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.weak("Opponent:");
        for (option, label) in options {
            if ui.selectable_label(current == option, label).clicked() && current != option {
                chosen = Some(option);
            }
        }
    });
    chosen
}

/// The moves of a game as a numbered list, two to a line (the first player's move, then
/// the reply), scrolled to the latest.
pub fn numbered_moves(ui: &mut Ui, moves: &[String]) {
    ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| {
        for (index, pair) in moves.chunks(2).enumerate() {
            let reply = pair.get(1).map_or("", String::as_str);
            ui.monospace(format!("{:>3}. {:<8}{reply}", index + 1, pair[0]));
        }
    });
}

/// A filled convex polygon from points in either winding order. egui fills convex
/// polygons whose points run clockwise on screen (y grows downward), which is a positive
/// signed area, so points running the other way are reversed.
pub fn convex_shape(mut points: Vec<Pos2>, fill: Color32, stroke: Stroke) -> Shape {
    let doubled_area: f32 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if doubled_area < 0.0 {
        points.reverse();
    }
    Shape::convex_polygon(points, fill, stroke)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_pacer_forgets_the_old_sessions_clock() {
        let pacer = Pacer { last: 900.0 };

        let saved = ron::to_string(&pacer).expect("a pacer saves");
        let resumed: Pacer = ron::from_str(&saved).expect("and loads back");

        // Kept, 900 s would hold off the next action until the new session reached it.
        assert_eq!(resumed, Pacer::default());
    }
}
