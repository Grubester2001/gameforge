//! User interfaces of the playable games, one module per game, plus controls they share.

pub mod backgammon;
pub mod checkers;
pub mod chess;
pub mod code_breaker;
pub mod computer;
pub mod connect_four;
pub mod dots_and_boxes;
pub mod entry_board;
pub mod hanoi;
pub mod klondike;
pub mod lights_out;
pub mod mancala;
pub mod math_sudoku;
pub mod memory;
pub mod minesweeper;
pub mod nonogram;
pub mod reversi;
pub mod sliding;
pub mod sudoku;
pub mod tictactoe;

use eframe::egui::Ui;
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
