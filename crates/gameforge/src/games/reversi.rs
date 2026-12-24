//! Reversi board: opponent picker, legal-move hints, automatic passes and the computer.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Sense, Stroke, Ui};
use gameforge_core::random_seed;
use gameforge_core::reversi::{PASS, Reversi, SIZE};

use super::computer::Match;
use super::{Opponent, opponent_picker};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 70.0;
const BOARD_COLOR: Color32 = Color32::from_rgb(34, 120, 70);
const LINE_COLOR: Color32 = Color32::from_rgb(20, 70, 40);
const DISC_COLORS: [Color32; 2] = [
    Color32::from_rgb(25, 25, 28),
    Color32::from_rgb(240, 240, 235),
];
const PLAYER_NAMES: [&str; 2] = ["Dark", "Light"];
const LAST_MOVE_COLOR: Color32 = Color32::from_rgb(229, 57, 53);

/// The Reversi game as hosted by the launcher. The player is Dark and moves first.
#[derive(Debug)]
pub struct ReversiGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Reversi>,
    last_move: Option<u8>,
    /// Who passed most recently, shown until the next placement.
    passed: Option<u8>,
    layout: Option<GridLayout>,
}

impl ReversiGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Reversi::new(), opponent, seed, Reversi::ai_settings),
            last_move: None,
            passed: None,
            layout: None,
        }
    }

    fn board(&self) -> &Reversi {
        self.game.position()
    }

    /// Note a move just made by `player`.
    fn record(&mut self, player: u8, mv: u8) {
        if mv == PASS {
            self.passed = Some(player);
        } else {
            self.passed = None;
            self.last_move = Some(mv);
        }
    }

    /// A person to move with no legal placement passes automatically.
    fn auto_pass(&mut self) {
        if self.game.awaiting_human() && self.board().must_pass() {
            let player = self.board().to_move();
            if self.game.play_human(PASS) {
                self.record(player, PASS);
            }
        }
    }

    fn place(&mut self, square: u8) {
        let player = self.board().to_move();
        if self.game.play_human(square) {
            self.record(player, square);
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let cell = layout.cell_rect(0, 0).width();
        painter.rect_filled(layout.rect(), CornerRadius::same(4), BOARD_COLOR);
        let line = Stroke::new(1.0, LINE_COLOR);
        let hints = if self.game.awaiting_human() {
            self.board().legal_squares()
        } else {
            0
        };
        for square in 0..64u8 {
            let rect = layout.cell_rect(usize::from(square) % SIZE, usize::from(square) / SIZE);
            painter.rect_stroke(rect, 0.0, line, eframe::egui::StrokeKind::Inside);
            if let Some(player) = self.board().disc(square) {
                let color = DISC_COLORS[usize::from(player)];
                let outline = Stroke::new(1.0, DISC_COLORS[usize::from(1 - player)]);
                painter.circle(rect.center(), cell * 0.4, color, outline);
            } else if hints & (1 << square) != 0 {
                let hint = DISC_COLORS[usize::from(self.board().to_move())].gamma_multiply(0.45);
                painter.circle_filled(rect.center(), cell * 0.12, hint);
            }
            if self.last_move == Some(square) {
                painter.circle_filled(rect.center(), cell * 0.07, LAST_MOVE_COLOR);
            }
        }
    }
}

impl Game for ReversiGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.outcome()
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed(), self.game.opponent());
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        self.game.undo();
        self.last_move = None;
        self.passed = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        let [dark, light] = board.counts();
        let against_computer = matches!(self.game.opponent(), Opponent::Computer(_));
        let name = |player: u8| {
            if against_computer {
                ["You", "The computer"][usize::from(player)]
            } else {
                PLAYER_NAMES[usize::from(player)]
            }
        };
        let state = if board.is_over() {
            match board.winner() {
                Some(0) if against_computer => "You win!".to_owned(),
                Some(player) => format!("{} wins!", name(player)),
                None => "Draw".to_owned(),
            }
        } else if self.game.is_thinking() {
            "The computer is thinking...".to_owned()
        } else if against_computer {
            "Your turn (Dark)".to_owned()
        } else {
            format!("{} to move", PLAYER_NAMES[usize::from(board.to_move())])
        };
        let pass = self
            .passed
            .map(|player| format!("{} had no move and passed. ", name(player)))
            .unwrap_or_default();
        Cow::Owned(format!("{pass}{state}    Dark {dark} : {light} Light"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = opponent_picker(ui, self.game.opponent()) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.separator();

        if let Some(mv) = self.game.poll_computer() {
            // The computer plays side 1.
            self.record(1, mv);
        }
        self.auto_pass();
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        let layout = GridLayout::fit(ui.available_rect_before_wrap(), SIZE, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            && let Ok(square) = u8::try_from(y * SIZE + x)
        {
            self.place(square);
        }
        self.paint(ui, &layout);
        self.cursor.paint(ui, &layout.centers(), layout.cell());
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, ReversiGame> {
        let mut harness = Harness::builder().with_size([700.0, 640.0]).build_ui_state(
            |ui, game: &mut ReversiGame| game.ui(ui),
            ReversiGame::new(4, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_square(harness: &mut Harness<'_, ReversiGame>, square: u8) {
        let index = usize::from(square);
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(index % SIZE, index / SIZE)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn clicking_a_legal_square_flips_and_passes_the_turn() {
        let mut harness = harness(Opponent::Human);

        click_square(&mut harness, 19); // row 2, column 3

        let state = harness.state();
        assert_eq!(state.board().counts(), [4, 1]);
        assert_eq!(state.last_move, Some(19));
        assert!(state.status().starts_with("Light to move"));
    }

    #[test]
    fn illegal_clicks_do_nothing() {
        let mut harness = harness(Opponent::Human);

        click_square(&mut harness, 0);

        assert_eq!(*harness.state().board(), Reversi::new());
        assert!(!harness.state().can_undo());
    }

    #[test]
    fn computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_square(&mut harness, 19);
        for _ in 0..1000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().board().to_move(), 0);
        assert!(harness.state().status().starts_with("Your turn"));
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), Reversi::new());
    }

    #[test]
    fn passes_are_reported() {
        let mut game = ReversiGame::new(1, Opponent::Human);

        game.record(1, PASS);

        assert!(game.status().starts_with("Light had no move and passed."));
    }
}
