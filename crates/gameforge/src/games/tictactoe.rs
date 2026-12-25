//! Tic-Tac-Toe board: opponent picker, painting, clicks and the computer's replies.

use std::borrow::Cow;

use eframe::egui::{Color32, Sense, Stroke, Ui, pos2};
use gameforge_core::random_seed;
use gameforge_core::tictactoe::{Mark, TicTacToe};
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 140.0;
const X_COLOR: Color32 = Color32::from_rgb(66, 135, 245);
const O_COLOR: Color32 = Color32::from_rgb(240, 120, 60);
const WIN_COLOR: Color32 = Color32::from_rgb(240, 196, 64);

/// The Tic-Tac-Toe game as hosted by the launcher. The player is X and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct TicTacToeGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<TicTacToe>,
    layout: Option<GridLayout>,
}

impl TicTacToeGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(TicTacToe::new(), opponent, seed),
            layout: None,
        }
    }

    fn board(&self) -> &TicTacToe {
        self.game.position()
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

        if let Some(square) = self.game.hint() {
            paint_hint(painter, layout.cell_rect(square % 3, square / 3));
        }

        let mark_stroke = cell * 0.09;
        for (square, mark) in self.board().squares().iter().enumerate() {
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

        if let Some([first, _, last]) = self.board().winning_line() {
            let center = |square: usize| layout.cell_rect(square % 3, square / 3).center();
            painter.line_segment(
                [center(first), center(last)],
                Stroke::new(mark_stroke * 0.8, WIN_COLOR),
            );
        }
    }
}

impl Game for TicTacToeGame {
    fn outcome(&self) -> Option<Outcome> {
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
    }

    fn status(&self) -> Cow<'_, str> {
        const NAMES: [&str; 2] = ["X", "O"];
        let board = self.board();
        // X is side 0 and moves first.
        let winner = board.winner().map(|mark| u8::from(mark == Mark::O));
        Cow::Owned(if board.is_over() {
            self.game.win_status(winner, NAMES)
        } else {
            self.game.turn_status(NAMES)
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.separator();
        self.game.poll_computer();
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        let area = ui.available_rect_before_wrap();
        let layout = GridLayout::fit(area, 3, 3, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|p| layout.cell_at(p))
        {
            self.game.play_human(y * 3 + x);
        }
        self.paint(ui, &layout);
        let hint = self.game.hint();
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |square| {
                let mark = self.board().squares()[square].map_or("empty", Mark::name);
                let hinted = if hint == Some(square) { ", hint" } else { "" };
                format!("{}: {mark}{hinted}", layout.place_name(square))
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::ai::Difficulty;

    use eframe::egui::Key;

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
        harness.run_steps(2);
        harness.drop_at(pos);
        // Fixed steps: the window keeps repainting while the computer thinks.
        harness.run_steps(2);
    }

    #[test]
    fn hint_marks_the_winning_square_until_a_move_is_made() {
        let mut harness = harness(Opponent::Human);
        harness.run();
        // X holds 0 and 1, so 2 wins at once.
        for square in [0, 3, 1, 4] {
            click_square(&mut harness, square);
        }

        harness.get_by_label("Hint").click();
        for _ in 0..1000 {
            if harness.state().game.hint().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().game.hint(), Some(2));
        click_square(&mut harness, 8);
        assert_eq!(harness.state().game.hint(), None);
    }

    #[test]
    fn screen_readers_hear_each_square_and_its_mark() {
        let mut harness = harness(Opponent::Human);
        harness.run();
        assert!(harness.query_by_label("Row 1, column 1: empty").is_some());

        click_square(&mut harness, 0);

        assert!(harness.query_by_label("Row 1, column 1: X").is_some());
        assert!(harness.query_by_label("Row 3, column 3: empty").is_some());
    }

    #[test]
    fn computer_replies_after_each_click() {
        let mut harness = harness(Opponent::Computer(Difficulty::Hard));
        harness.run();

        click_square(&mut harness, 4);
        // The reply is searched on another thread; draw frames until it arrives.
        for _ in 0..1000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        let marks = harness.state().board().squares().iter().flatten().count();
        assert_eq!(marks, 2);
        assert_eq!(harness.state().status(), "Your turn (X)");
    }

    #[test]
    fn two_players_alternate_and_undo_steps_back_one_move() {
        let mut harness = harness(Opponent::Human);
        harness.run();

        click_square(&mut harness, 0);
        click_square(&mut harness, 4);
        assert_eq!(harness.state().board().squares()[4], Some(Mark::O));
        harness.state_mut().undo();

        assert_eq!(harness.state().board().squares()[4], None);
        assert_eq!(harness.state().status(), "O to move");
    }

    #[test]
    fn undo_against_the_computer_restores_the_players_turn() {
        let mut game = TicTacToeGame::new(1, Opponent::Computer(Difficulty::Easy));
        game.game.play_human(0);

        game.undo();

        assert_eq!(*game.board(), TicTacToe::new());
        assert!(!game.can_undo());
    }

    #[test]
    fn arrow_keys_and_enter_place_a_mark() {
        let mut harness = harness(Opponent::Human);
        harness.run();

        // The first arrow shows the highlight on the top-left square; then right and down.
        for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowDown, Key::Enter] {
            harness.key_press(key);
            harness.run();
        }

        assert_eq!(harness.state().board().squares()[4], Some(Mark::X));
    }
}
