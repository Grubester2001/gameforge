//! Gomoku board: place stones on the crossings of a 15 x 15 grid until someone makes five
//! in a row.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Pos2, Sense, Stroke, Ui};
use gameforge_core::gomoku::{Gomoku, POINTS, SIZE};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 48.0;
const BOARD_COLOR: Color32 = Color32::from_rgb(214, 170, 96);
const LINE_COLOR: Color32 = Color32::from_rgb(60, 40, 20);
const STONE_COLORS: [Color32; 2] = [
    Color32::from_rgb(25, 25, 28),
    Color32::from_rgb(240, 240, 235),
];
const PLAYER_NAMES: [&str; 2] = ["Black", "White"];
const LAST_MOVE_COLOR: Color32 = Color32::from_rgb(229, 57, 53);
const WIN_COLOR: Color32 = Color32::from_rgb(66, 135, 245);
/// The marked points of a 15 x 15 board, as (column, row).
const STAR_POINTS: [(usize, usize); 5] = [(3, 3), (11, 3), (7, 7), (3, 11), (11, 11)];

/// The Gomoku game as hosted by the launcher. The player is Black and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct GomokuGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Gomoku>,
    layout: Option<GridLayout>,
}

impl GomokuGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Gomoku::new(), opponent, seed),
            layout: None,
        }
    }

    fn board(&self) -> &Gomoku {
        self.game.position()
    }

    /// Place a stone on `point` if it is the player's turn and the point is empty.
    fn click(&mut self, point: u8) {
        if self.board().stone(usize::from(point)).is_none() {
            self.game.play_human(point);
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let cell = layout.cell();
        painter.rect_filled(layout.rect(), CornerRadius::same(4), BOARD_COLOR);
        let center =
            |point: usize| -> Pos2 { layout.cell_rect(point % SIZE, point / SIZE).center() };
        // Lines run from the first point to the last, so stones sit on the crossings.
        let line = Stroke::new(1.0, LINE_COLOR);
        for index in 0..SIZE {
            let row_start = index * SIZE;
            painter.line_segment([center(row_start), center(row_start + SIZE - 1)], line);
            painter.line_segment([center(index), center(POINTS - SIZE + index)], line);
        }
        for (column, row) in STAR_POINTS {
            painter.circle_filled(center(row * SIZE + column), cell * 0.1, LINE_COLOR);
        }
        let board = self.board();
        for point in 0..POINTS {
            if let Some(owner) = board.stone(point) {
                let at = center(point);
                painter.circle_filled(at, cell * 0.45, STONE_COLORS[usize::from(owner)]);
                painter.circle_stroke(at, cell * 0.45, Stroke::new(1.0, STONE_COLORS[0]));
            }
        }
        if let Some(point) = self.game.hint() {
            let point = usize::from(point);
            paint_hint(painter, layout.cell_rect(point % SIZE, point / SIZE));
        }
        if let Some(&point) = self.game.played().last() {
            painter.circle_filled(center(usize::from(point)), cell * 0.1, LAST_MOVE_COLOR);
        }
        let ring = Stroke::new(cell * 0.08, WIN_COLOR);
        for point in board.winning_points() {
            painter.circle_stroke(center(usize::from(point)), cell * 0.36, ring);
        }
    }
}

impl Game for GomokuGame {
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

    /// Take back the player's last stone, and the computer's reply to it.
    fn undo(&mut self) {
        self.game.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        Cow::Owned(match (board.winner(), board.is_over()) {
            (None, true) => "Draw: the board is full".to_owned(),
            (winner @ Some(_), _) => self.game.win_status(winner, PLAYER_NAMES),
            (None, false) => self.game.turn_status(PLAYER_NAMES),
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

        let layout = GridLayout::fit(ui.available_rect_before_wrap(), SIZE, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let centers = layout.centers();
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &centers)
            .and_then(|press| layout.cell_at(press.pos))
            && let Ok(point) = u8::try_from(y * SIZE + x)
        {
            self.click(point);
        }
        self.paint(ui, &layout);
        let hint = self.game.hint();
        self.cursor.paint(ui, &centers, layout.cell(), |point| {
            let stone = self
                .board()
                .stone(point)
                .map_or("empty", |owner| PLAYER_NAMES[usize::from(owner)]);
            let hinted = if hint.map(usize::from) == Some(point) {
                ", hint"
            } else {
                ""
            };
            format!("{}: {stone}{hinted}", layout.place_name(point))
        });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, GomokuGame> {
        let mut harness = Harness::builder().with_size([760.0, 800.0]).build_ui_state(
            |ui, game: &mut GomokuGame| game.ui(ui),
            GomokuGame::new(5, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_point(harness: &mut Harness<'_, GomokuGame>, point: usize) {
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(point % SIZE, point / SIZE)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn players_alternate_and_an_occupied_point_is_refused() {
        let mut harness = harness(Opponent::Human);

        click_point(&mut harness, 112);
        click_point(&mut harness, 112);
        click_point(&mut harness, 113);

        let board = harness.state().board();
        assert_eq!(board.stone(112), Some(0));
        assert_eq!(board.stone(113), Some(1));
        assert_eq!(harness.state().status(), "Black to move");
    }

    #[test]
    fn five_in_a_row_wins() {
        let mut harness = harness(Opponent::Human);

        for step in 0..5 {
            click_point(&mut harness, 7 * SIZE + step);
            if step < 4 {
                click_point(&mut harness, 9 * SIZE + step);
            }
        }

        assert_eq!(harness.state().board().winner(), Some(0));
        assert_eq!(harness.state().board().winning_points().len(), 5);
    }

    #[test]
    fn computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_point(&mut harness, 112);
        for _ in 0..600 {
            harness.step();
            if harness.state().board().to_move() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert_eq!(harness.state().game.played().len(), 2);
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), Gomoku::new());
    }
}
