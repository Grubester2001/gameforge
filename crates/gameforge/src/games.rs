//! User interfaces of the playable games, one module per game, plus controls they share.

pub mod backgammon;
pub mod checkers;
pub mod chess;
pub mod code_breaker;
pub mod computer;
pub mod connect_four;
pub mod dots_and_boxes;
pub mod entry_board;
pub mod freecell;
pub mod hanoi;
pub mod klondike;
pub mod lights_out;
pub mod mancala;
pub mod math_sudoku;
pub mod memory;
pub mod minesweeper;
pub mod nonogram;
pub mod reversi;
pub mod shogi;
pub mod sliding;
pub mod spider;
pub mod sudoku;
pub mod tictactoe;
pub mod war;

use eframe::egui::{Color32, Pos2, ScrollArea, Shape, Stroke, Ui};
use gameforge_core::ai::Difficulty;

/// Who the player faces in a two-player game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opponent {
    /// The computer, at a difficulty level.
    Computer(Difficulty),
    /// A second person taking turns at the same computer.
    Human,
}

impl Default for Opponent {
    fn default() -> Self {
        Self::Computer(Difficulty::default())
    }
}

/// A row of buttons for choosing the opponent: three computer levels or two players.
///
/// # Returns
///
/// The newly chosen opponent when the player picks a different one, otherwise `None`.
pub fn opponent_picker(ui: &mut Ui, current: Opponent) -> Option<Opponent> {
    let options = Difficulty::ALL
        .map(|difficulty| (Opponent::Computer(difficulty), difficulty.name()))
        .into_iter()
        .chain([(Opponent::Human, "2 players")]);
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
