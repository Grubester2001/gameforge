//! Connect Four board: opponent picker, falling discs, and a computer that thinks on a
//! background thread.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Pos2, Sense, Stroke, Ui, pos2};
use gameforge_core::connect_four::{COLUMNS, ConnectFour, ROWS};
use gameforge_core::random_seed;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};

use super::computer::Thinking;
use super::{Opponent, opponent_picker};
use crate::game::Game;
use crate::grid::GridLayout;

const MAX_CELL: f32 = 80.0;
/// Seconds a disc takes to fall the full height of the board.
const FALL_SECONDS: f64 = 0.35;
const BOARD_COLOR: Color32 = Color32::from_rgb(30, 80, 170);
const DISC_COLORS: [Color32; 2] = [
    Color32::from_rgb(229, 57, 53),
    Color32::from_rgb(240, 196, 64),
];
const PLAYER_NAMES: [&str; 2] = ["Red", "Yellow"];
const WIN_COLOR: Color32 = Color32::WHITE;

/// The most recent disc, drawn falling into place.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Falling {
    column: usize,
    row: usize,
    /// `ui.input().time` when it was dropped.
    started: f64,
}

/// The Connect Four game as hosted by the launcher. The player is Red and moves first.
#[derive(Debug)]
pub struct ConnectFourGame {
    board: ConnectFour,
    /// Positions before each of the player's drops, for undo.
    history: Vec<ConnectFour>,
    opponent: Opponent,
    rng: StdRng,
    thinking: Option<Thinking<usize>>,
    falling: Option<Falling>,
    layout: Option<GridLayout>,
}

impl ConnectFourGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            board: ConnectFour::new(),
            history: Vec::new(),
            opponent,
            rng: StdRng::seed_from_u64(seed),
            thinking: None,
            falling: None,
            layout: None,
        }
    }

    fn drop_in(&mut self, column: usize, now: f64) -> bool {
        let Ok(row) = self.board.drop_disc(column) else {
            return false;
        };
        self.falling = Some(Falling {
            column,
            row,
            started: now,
        });
        true
    }

    /// The player drops a disc; against the computer, its reply starts searching.
    fn player_drop(&mut self, column: usize, now: f64) {
        if self.thinking.is_some() {
            return;
        }
        let before = self.board;
        if !self.drop_in(column, now) {
            return;
        }
        self.history.push(before);
        if let Opponent::Computer(difficulty) = self.opponent
            && !self.board.is_over()
        {
            let settings = ConnectFour::ai_settings(difficulty);
            self.thinking = Some(Thinking::start(self.board, settings, self.rng.random()));
        }
    }

    /// Play the computer's move once its search is done and the last disc has landed.
    fn collect_reply(&mut self, now: f64) {
        if self.is_falling(now) {
            return;
        }
        if let Some(thinking) = self.thinking.take() {
            match thinking.try_finish() {
                Ok(Some(column)) => {
                    self.drop_in(column, now);
                }
                Ok(None) => {}
                Err(still_running) => self.thinking = Some(still_running),
            }
        }
    }

    fn is_falling(&self, now: f64) -> bool {
        self.falling
            .is_some_and(|disc| now - disc.started < FALL_SECONDS)
    }

    /// Where the disc at `column`, `row` is drawn now; the falling disc drops with
    /// gravity from above the board.
    fn disc_center(&self, layout: &GridLayout, column: usize, row: usize, now: f64) -> Pos2 {
        // Board row 0 is the bottom; layout row 0 is the strip above the board.
        let resting = layout.cell_rect(column, ROWS - row).center();
        match self.falling {
            Some(disc) if disc.column == column && disc.row == row => {
                let progress = ((now - disc.started) / FALL_SECONDS).clamp(0.0, 1.0);
                // Accelerating fall: distance grows with the square of time.
                #[allow(clippy::cast_possible_truncation)] // 0.0 to 1.0
                let eased = (progress * progress) as f32;
                let start = layout.cell_rect(column, 0).center().y;
                pos2(resting.x, start + (resting.y - start) * eased)
            }
            Some(_) | None => resting,
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout, hover_column: Option<usize>, now: f64) {
        let painter = ui.painter();
        let cell = layout.cell_rect(0, 0).width();
        let radius = cell * 0.4;
        let board_rect = layout.rect().with_min_y(layout.cell_rect(0, 1).top());

        // Preview disc above the column under the cursor.
        if let Some(column) = hover_column
            && self.awaiting_player()
        {
            let color = DISC_COLORS[usize::from(self.board.to_move())].gamma_multiply(0.6);
            painter.circle_filled(layout.cell_rect(column, 0).center(), radius, color);
        }
        // The board, then its empty holes, then the discs on top.
        painter.rect_filled(board_rect, CornerRadius::same(8), BOARD_COLOR);
        let hole = ui.visuals().extreme_bg_color;
        for column in 0..COLUMNS {
            for row in 0..ROWS {
                let center = layout.cell_rect(column, ROWS - row).center();
                painter.circle_filled(center, radius, hole);
            }
        }
        for column in 0..COLUMNS {
            for row in 0..ROWS {
                if let Some(player) = self.board.disc(column, row) {
                    let center = self.disc_center(layout, column, row, now);
                    painter.circle_filled(center, radius, DISC_COLORS[usize::from(player)]);
                }
            }
        }
        if let Some(line) = self.board.winning_line()
            && !self.is_falling(now)
        {
            let ring = Stroke::new(cell * 0.06, WIN_COLOR);
            for (column, row) in line {
                let center = layout.cell_rect(column, ROWS - row).center();
                painter.circle_stroke(center, radius * 0.75, ring);
            }
        }
    }

    /// Whether the player may drop a disc now.
    fn awaiting_player(&self) -> bool {
        !self.board.is_over()
            && self.thinking.is_none()
            && match self.opponent {
                Opponent::Computer(_) => self.board.to_move() == 0,
                Opponent::Human => true,
            }
    }
}

impl Game for ConnectFourGame {
    fn new_game(&mut self) {
        *self = Self::new(random_seed(), self.opponent);
    }

    fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the player's last drop, and the computer's reply to it.
    fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.board = previous;
            self.thinking = None;
            self.falling = None;
        }
    }

    fn status(&self) -> Cow<'_, str> {
        let against_computer = matches!(self.opponent, Opponent::Computer(_));
        Cow::Owned(match (self.board.winner(), self.board.is_over()) {
            (Some(0), _) if against_computer => "You win!".to_owned(),
            (Some(_), _) if against_computer => "The computer wins".to_owned(),
            (Some(player), _) => format!("{} wins!", PLAYER_NAMES[usize::from(player)]),
            (None, true) => "Draw: the board is full".to_owned(),
            (None, false) if self.thinking.is_some() => "The computer is thinking...".to_owned(),
            (None, false) if against_computer => "Your turn (Red)".to_owned(),
            (None, false) => format!(
                "{} to move",
                PLAYER_NAMES[usize::from(self.board.to_move())]
            ),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = opponent_picker(ui, self.opponent) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.separator();

        let now = ui.input(|input| input.time);
        self.collect_reply(now);
        // One strip above the board for the preview disc, then the six rows.
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), COLUMNS, ROWS + 1, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let hover_column = response
            .hover_pos()
            .and_then(|pos| layout.cell_at(pos))
            .map(|(column, _)| column);
        if response.clicked()
            && self.awaiting_player()
            && let Some((column, _)) = response
                .interact_pointer_pos()
                .and_then(|pos| layout.cell_at(pos))
        {
            self.player_drop(column, now);
        }
        if self.thinking.is_some() || self.is_falling(now) {
            ui.ctx().request_repaint();
        }
        self.paint(ui, &layout, hover_column, now);
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, ConnectFourGame> {
        let mut harness = Harness::builder().with_size([700.0, 640.0]).build_ui_state(
            |ui, game: &mut ConnectFourGame| game.ui(ui),
            ConnectFourGame::new(3, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_column(harness: &mut Harness<'_, ConnectFourGame>, column: usize) {
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(column, 3)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    /// Step frames until the computer has replied and the last disc has landed.
    fn settle(harness: &mut Harness<'_, ConnectFourGame>) {
        for _ in 0..600 {
            harness.step();
            if harness.state().thinking.is_none() && harness.state().falling.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        harness.run_steps(40);
    }

    #[test]
    fn two_players_alternate_colors() {
        let mut harness = harness(Opponent::Human);

        click_column(&mut harness, 3);
        click_column(&mut harness, 3);

        let board = harness.state().board;
        assert_eq!(board.disc(3, 0), Some(0));
        assert_eq!(board.disc(3, 1), Some(1));
        assert_eq!(harness.state().status(), "Red to move");
    }

    #[test]
    fn computer_replies_and_undo_takes_back_both_discs() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_column(&mut harness, 0);
        settle(&mut harness);

        let discs = (0..COLUMNS)
            .flat_map(|column| (0..ROWS).map(move |row| (column, row)))
            .filter(|&(column, row)| harness.state().board.disc(column, row).is_some())
            .count();
        assert_eq!(discs, 2);
        assert_eq!(harness.state().status(), "Your turn (Red)");
        harness.state_mut().undo();
        assert_eq!(harness.state().board, ConnectFour::new());
    }

    #[test]
    fn falling_disc_ends_at_its_resting_place() {
        let mut game = ConnectFourGame::new(1, Opponent::Human);
        let layout = GridLayout::fit(
            eframe::egui::Rect::from_min_size(Pos2::ZERO, eframe::egui::vec2(700.0, 600.0)),
            COLUMNS,
            ROWS + 1,
            MAX_CELL,
        );
        game.player_drop(2, 10.0);

        let start = game.disc_center(&layout, 2, 0, 10.0);
        let landed = game.disc_center(&layout, 2, 0, 10.0 + FALL_SECONDS);

        assert_eq!(start, layout.cell_rect(2, 0).center());
        assert_eq!(landed, layout.cell_rect(2, ROWS).center());
        assert!(game.is_falling(10.1) && !game.is_falling(11.0));
    }
}
