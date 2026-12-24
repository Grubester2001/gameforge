//! Tic-Tac-Toe board: opponent picker, painting, clicks and the computer's replies.

use std::borrow::Cow;

use eframe::egui::{Color32, Sense, Stroke, Ui, pos2};
use gameforge_core::ai::best_move;
use gameforge_core::random_seed;
use gameforge_core::tictactoe::{Mark, TicTacToe};
use rand::SeedableRng;
use rand::rngs::StdRng;

use super::{Opponent, opponent_picker};
use crate::game::Game;
use crate::grid::GridLayout;

const MAX_CELL: f32 = 140.0;
const X_COLOR: Color32 = Color32::from_rgb(66, 135, 245);
const O_COLOR: Color32 = Color32::from_rgb(240, 120, 60);
const WIN_COLOR: Color32 = Color32::from_rgb(240, 196, 64);

/// The Tic-Tac-Toe game as hosted by the launcher. The player is X and moves first.
#[derive(Debug)]
pub struct TicTacToeGame {
    board: TicTacToe,
    /// Positions before each of the player's turns, for undo.
    history: Vec<TicTacToe>,
    opponent: Opponent,
    rng: StdRng,
    layout: Option<GridLayout>,
}

impl TicTacToeGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            board: TicTacToe::new(),
            history: Vec::new(),
            opponent,
            rng: StdRng::seed_from_u64(seed),
            layout: None,
        }
    }

    fn play_square(&mut self, square: usize) {
        let before = self.board;
        if self.board.place(square).is_err() {
            return;
        }
        self.history.push(before);
        if let Opponent::Computer(difficulty) = self.opponent {
            let (depth, random_chance) = TicTacToe::ai_settings(difficulty);
            if let Some(reply) = best_move(&self.board, depth, random_chance, &mut self.rng) {
                // `best_move` only returns legal squares.
                let _ = self.board.place(reply);
            }
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let cell = layout.cell_rect(0, 0).width();
        let grid = Stroke::new(cell * 0.03, ui.visuals().weak_text_color());
        let board = layout.rect();
        for line in 1..3 {
            let x = layout.cell_rect(line, 0).left();
            let y = layout.cell_rect(0, line).top();
            painter.line_segment([pos2(x, board.top()), pos2(x, board.bottom())], grid);
            painter.line_segment([pos2(board.left(), y), pos2(board.right(), y)], grid);
        }

        let mark_stroke = cell * 0.09;
        for (square, mark) in self.board.squares().iter().enumerate() {
            let rect = layout.cell_rect(square % 3, square / 3).shrink(cell * 0.22);
            match mark {
                Some(Mark::X) => {
                    let stroke = Stroke::new(mark_stroke, X_COLOR);
                    painter.line_segment([rect.left_top(), rect.right_bottom()], stroke);
                    painter.line_segment([rect.right_top(), rect.left_bottom()], stroke);
                }
                Some(Mark::O) => {
                    let stroke = Stroke::new(mark_stroke, O_COLOR);
                    painter.circle_stroke(rect.center(), rect.width() / 2.0, stroke);
                }
                None => {}
            }
        }

        if let Some([first, _, last]) = self.board.winning_line() {
            let center = |square: usize| layout.cell_rect(square % 3, square / 3).center();
            painter.line_segment(
                [center(first), center(last)],
                Stroke::new(mark_stroke * 0.8, WIN_COLOR),
            );
        }
    }
}

impl Game for TicTacToeGame {
    fn new_game(&mut self) {
        *self = Self::new(random_seed(), self.opponent);
    }

    fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.board = previous;
        }
    }

    fn status(&self) -> Cow<'_, str> {
        let against_computer = matches!(self.opponent, Opponent::Computer(_));
        Cow::Borrowed(match (self.board.winner(), self.board.is_over()) {
            (Some(Mark::X), _) if against_computer => "You win!",
            (Some(Mark::O), _) if against_computer => "The computer wins",
            (Some(Mark::X), _) => "X wins!",
            (Some(Mark::O), _) => "O wins!",
            (None, true) => "Draw",
            (None, false) if against_computer => "Your turn (X)",
            (None, false) => match self.board.to_move() {
                Mark::X => "X to move",
                Mark::O => "O to move",
            },
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = opponent_picker(ui, self.opponent) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let layout = GridLayout::fit(area, 3, 3, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if response.clicked()
            && let Some((x, y)) = response
                .interact_pointer_pos()
                .and_then(|p| layout.cell_at(p))
        {
            self.play_square(y * 3 + x);
        }
        self.paint(ui, &layout);
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, TicTacToeGame> {
        Harness::builder().with_size([600.0, 500.0]).build_ui_state(
            |ui, game: &mut TicTacToeGame| game.ui(ui),
            TicTacToeGame::new(3, opponent),
        )
    }

    fn click_square(harness: &mut Harness<'_, TicTacToeGame>, square: usize) {
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(square % 3, square / 3)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn computer_replies_after_each_click() {
        let mut harness = harness(Opponent::Computer(Difficulty::Hard));
        harness.run();

        click_square(&mut harness, 4);

        let marks = harness.state().board.squares().iter().flatten().count();
        assert_eq!(marks, 2);
        assert_eq!(harness.state().status(), "Your turn (X)");
    }

    #[test]
    fn two_players_alternate_and_undo_steps_back_one_move() {
        let mut harness = harness(Opponent::Human);
        harness.run();

        click_square(&mut harness, 0);
        click_square(&mut harness, 4);
        assert_eq!(harness.state().board.squares()[4], Some(Mark::O));
        harness.state_mut().undo();

        assert_eq!(harness.state().board.squares()[4], None);
        assert_eq!(harness.state().status(), "O to move");
    }

    #[test]
    fn undo_against_the_computer_restores_the_players_turn() {
        let mut game = TicTacToeGame::new(1, Opponent::Computer(Difficulty::Easy));
        game.play_square(0);

        game.undo();

        assert_eq!(game.board, TicTacToe::new());
        assert!(!game.can_undo());
    }
}
