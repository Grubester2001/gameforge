//! Chess board: click to move, promotion choice, move list, PGN copy and the computer.

use std::borrow::Cow;

use eframe::egui::{Pos2, Rect, Sense, Ui, UiBuilder, pos2};
use gameforge_core::chess::{BLACK, Chess, Move, Outcome, WHITE};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::Opponent;
use super::chess_board::{BoardView, MovePicker, describe_cell, paint_board, square_at};
use super::computer::Match;
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats;

const MAX_CELL: f32 = 80.0;
/// Width of the move list beside the board.
const PANEL_WIDTH: f32 = 190.0;
const PLAYER_NAMES: [&str; 2] = ["White", "Black"];

/// The Chess game as hosted by the launcher. The player has White.
#[derive(Debug, Serialize, Deserialize)]
pub struct ChessGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Chess>,
    /// The piece picked up and any promotion waiting for its piece. `flatten` stores its
    /// fields beside this struct's, as they were saved before the picker was shared.
    #[serde(flatten)]
    picker: MovePicker,
    layout: Option<GridLayout>,
}

impl ChessGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Chess::new(), opponent, seed),
            picker: MovePicker::default(),
            layout: None,
        }
    }

    fn chess(&self) -> &Chess {
        self.game.position()
    }

    /// The moves the person may make now: none while the computer thinks.
    fn legal(&self) -> Vec<Move> {
        if self.game.awaiting_human() {
            self.chess().position().legal_moves()
        } else {
            Vec::new()
        }
    }

    /// Handle a click on `square`: pick up a piece, or move the picked-up one there.
    fn click(&mut self, square: u8) {
        let legal = self.legal();
        // `Position` is `Copy`, so this copies it and frees `self` for the picker.
        let position = *self.chess().position();
        if let Some(mv) = self.picker.click(&position, &legal, square) {
            self.game.play_human(mv);
        }
    }

    /// What the board shows now, with `targets` for the picked-up piece.
    fn view<'a>(&'a self, ui: &Ui, targets: &'a [Move]) -> BoardView<'a> {
        let chess = self.game.shown();
        BoardView {
            position: chess.position(),
            last: chess.moves().last().copied(),
            selected: self.picker.selected(),
            targets,
            hint: self.game.hint(),
            flipped: self.flipped(),
            gliding: self.game.motion(ui).map(|(mv, t)| (*mv, t)),
        }
    }

    fn player_name(&self, color: u8) -> Cow<'static, str> {
        match self.game.opponent().computer() {
            Some(difficulty) if color == BLACK => {
                Cow::Owned(format!("Computer ({})", difficulty.name()))
            }
            Some(_) => Cow::Borrowed("You"),
            None => Cow::Borrowed(PLAYER_NAMES[usize::from(color)]),
        }
    }

    /// Whether the board is shown from Black's side: for the player of Black over the
    /// network.
    fn flipped(&self) -> bool {
        self.game.local_side() == Some(BLACK)
    }

    /// The numbered move list, whose moves show earlier positions, and the PGN button.
    fn move_list(&mut self, ui: &mut Ui) {
        ui.strong("Moves");
        let chess = self.chess();
        if ui
            .button("Copy PGN")
            .on_hover_text("Copy the game in PGN, the standard chess game format")
            .clicked()
        {
            let pgn = chess.pgn(&self.player_name(WHITE), &self.player_name(BLACK));
            ui.ctx().copy_text(pgn);
        }
        ui.separator();
        self.game
            .move_list(ui, |chess, _| Cow::Borrowed(chess.san_moves()));
    }
}

impl Game for ChessGame {
    fn outcome(&self) -> Option<stats::Outcome> {
        self.game.outcome()
    }

    fn opponent(&self) -> Option<Opponent> {
        Some(self.game.opponent())
    }

    fn new_game(&mut self) {
        // A network game carries on with the same connection.
        let lan = self.game.take_lan();
        *self = Self::new(random_seed(), self.game.opponent().after(self.outcome()));
        self.game.resume_lan(lan);
    }

    fn wants_restart(&self) -> bool {
        self.game.restart_requested()
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        self.game.undo();
        self.picker.clear();
    }

    fn status(&self) -> Cow<'_, str> {
        let chess = self.chess();
        if let Some(outcome) = chess.outcome() {
            return Cow::Owned(match outcome {
                Outcome::Checkmate { winner } if self.game.local_side().is_some() => {
                    let name = self.game.side_name(winner, PLAYER_NAMES);
                    if name == "You" {
                        "Checkmate: you win!".to_owned()
                    } else {
                        format!("Checkmate: {} wins.", name.to_lowercase())
                    }
                }
                other => other.to_string(),
            });
        }
        let check = if chess.position().in_check() {
            "Check! "
        } else {
            ""
        };
        Cow::Owned(format!("{check}{}", self.game.turn_status(PLAYER_NAMES)))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(random_seed(), opponent);
        }
        let legal = self.legal();
        if let Some(mv) = self.picker.promotion_bar(ui, &legal) {
            self.game.play_human(mv);
        }
        ui.separator();

        if self.game.poll_computer().is_some() {
            self.picker.clear();
        }
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        let area = ui.available_rect_before_wrap();
        let board_area = Rect::from_min_max(area.min, pos2(area.max.x - PANEL_WIDTH, area.max.y));
        let layout = GridLayout::fit(board_area, 8, 8, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some(square) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            .and_then(|(column, row)| square_at(column, row, self.flipped()))
        {
            self.click(square);
        }
        if self.game.is_reviewing() {
            // A piece picked up before looking back cannot move from an earlier position.
            self.picker.clear();
        }
        let legal = self.legal();
        let targets = self.picker.targets(&legal);
        paint_board(ui, &layout, &self.view(ui, &targets));
        let panel = Rect::from_min_max(
            Pos2::new(layout.rect().max.x + 16.0, layout.rect().min.y),
            Pos2::new(area.max.x, layout.rect().max.y),
        );
        ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| self.move_list(ui));
        let view = self.view(ui, &targets);
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                describe_cell(&view, index)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::ai::Difficulty;

    use super::*;
    use crate::games::chess_board::cell_of;

    fn harness(game: ChessGame) -> Harness<'static, ChessGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 760.0])
            .build_ui_state(|ui, game: &mut ChessGame| game.ui(ui), game);
        harness.run_steps(2);
        harness
    }

    fn click_square(harness: &mut Harness<'_, ChessGame>, name: &str) {
        let bytes = name.as_bytes();
        let square = (bytes[1] - b'1') * 8 + (bytes[0] - b'a');
        let (column, row) = cell_of(square, false);
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(column, row)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn clicking_a_pawn_and_a_target_plays_the_move() {
        let mut harness = harness(ChessGame::new(1, Opponent::Human));

        click_square(&mut harness, "e2");
        assert!(harness.state().picker.selected().is_some());
        click_square(&mut harness, "e4");

        assert_eq!(harness.state().chess().san_moves(), ["e4"]);
        assert!(harness.state().status().starts_with("Black to move"));
        harness.get_by_label("Copy PGN");
    }

    #[test]
    fn promotion_asks_for_the_piece() {
        let chess = Chess::from_fen("8/4P3/8/8/8/8/k7/4K3 w - - 0 1").expect("valid");
        let mut game = ChessGame::new(1, Opponent::Human);
        game.game = Match::new(chess, Opponent::Human, 1);
        let mut harness = harness(game);

        click_square(&mut harness, "e7");
        click_square(&mut harness, "e8");
        harness.get_by_label("Knight").click();
        harness.run_steps(2);

        assert_eq!(harness.state().chess().san_moves(), ["e8=N"]);
    }

    #[test]
    fn computer_replies_and_undo_takes_both_back() {
        let mut harness = harness(ChessGame::new(3, Opponent::Computer(Difficulty::Easy)));

        click_square(&mut harness, "d2");
        click_square(&mut harness, "d4");
        for _ in 0..3000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().chess().san_moves().len(), 2);
        assert!(harness.state().status().starts_with("Your turn"));
        harness.state_mut().undo();
        assert_eq!(*harness.state().chess(), Chess::new());
    }
}
