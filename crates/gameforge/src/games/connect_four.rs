//! Connect Four board: opponent picker, falling discs, and a computer that thinks on a
//! background thread.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Painter, Pos2, Sense, Stroke, Ui, pos2};
use gameforge_core::connect_four::{COLUMNS, ConnectFour, ROWS};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, Tween, animation_seconds, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 80.0;
/// Seconds a disc takes to fall the full height of the board.
const FALL_SECONDS: f64 = 0.35;
const BOARD_COLOR: Color32 = Color32::from_rgb(30, 80, 170);
const DISC_COLORS: [Color32; 2] = [
    Color32::from_rgb(229, 57, 53),
    Color32::from_rgb(240, 196, 64),
];
const PLAYER_NAMES: [&str; 2] = ["Red", "Yellow"];
/// The inner ring on Yellow discs, so the two sides differ by more than colour.
const DISC_MARK: Color32 = Color32::from_rgb(150, 110, 20);

const WIN_COLOR: Color32 = Color32::WHITE;

/// Paint `player`'s disc at `center`, faded by `opacity` (1.0 is solid). Yellow discs carry
/// an inner ring so colourblind players can tell them from Red ones.
fn paint_disc(painter: &Painter, center: Pos2, radius: f32, player: u8, opacity: f32) {
    let player = usize::from(player);
    painter.circle_filled(center, radius, DISC_COLORS[player].gamma_multiply(opacity));
    if player == 1 {
        let ring = Stroke::new(radius * 0.12, DISC_MARK.gamma_multiply(opacity));
        painter.circle_stroke(center, radius * 0.45, ring);
    }
}

/// The most recent disc, drawn falling into place.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Falling {
    column: usize,
    row: usize,
    tween: Tween,
}

/// The Connect Four game as hosted by the launcher. The player is Red and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct ConnectFourGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<ConnectFour>,
    /// Not saved: a resumed game shows its discs at rest.
    #[serde(skip)]
    falling: Option<Falling>,
    /// How long a disc takes to fall: zero with animations turned off.
    fall_seconds: f64,
    layout: Option<GridLayout>,
}

impl ConnectFourGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(ConnectFour::new(), opponent, seed),
            falling: None,
            fall_seconds: FALL_SECONDS,
            layout: None,
        }
    }

    fn board(&self) -> &ConnectFour {
        self.game.position()
    }

    /// Start the newest disc in `column` falling from above the board.
    fn start_fall(&mut self, column: usize, now: f64) {
        // The new disc is the top one in its column.
        let row = (0..ROWS)
            .rev()
            .find(|&row| self.board().disc(column, row).is_some());
        self.falling = row
            .zip(Tween::new(now, self.fall_seconds))
            .map(|(row, tween)| Falling { column, row, tween });
    }

    /// The player drops a disc; against the computer, its reply starts searching.
    fn player_drop(&mut self, column: usize, now: f64) {
        if self.game.play_human(column) {
            self.start_fall(column, now);
        }
    }

    /// Play the computer's move once its search is done and the last disc has landed.
    fn collect_reply(&mut self, now: f64) {
        if !self.is_falling(now)
            && let Some(column) = self.game.poll_computer()
        {
            self.start_fall(column, now);
        }
    }

    fn is_falling(&self, now: f64) -> bool {
        self.falling.is_some_and(|disc| disc.tween.is_running(now))
    }

    /// Where the disc at `column`, `row` is drawn now; the falling disc drops with
    /// gravity from above the board.
    fn disc_center(&self, layout: &GridLayout, column: usize, row: usize, now: f64) -> Pos2 {
        // Board row 0 is the bottom; layout row 0 is the strip above the board.
        let resting = layout.cell_rect(column, ROWS - row).center();
        match self.falling {
            Some(disc) if disc.column == column && disc.row == row => {
                let progress = disc.tween.progress(now);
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
            && self.game.awaiting_human()
        {
            let center = layout.cell_rect(column, 0).center();
            paint_disc(painter, center, radius, self.board().to_move(), 0.6);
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
                if let Some(player) = self.board().disc(column, row) {
                    let center = self.disc_center(layout, column, row, now);
                    paint_disc(painter, center, radius, player, 1.0);
                }
            }
        }
        if let Some(column) = self.game.hint() {
            let column_rect = layout
                .cell_rect(column, 0)
                .union(layout.cell_rect(column, ROWS));
            paint_hint(painter, column_rect);
        }
        if let Some(line) = self.board().winning_line()
            && !self.is_falling(now)
        {
            let ring = Stroke::new(cell * 0.06, WIN_COLOR);
            for (column, row) in line {
                let center = layout.cell_rect(column, ROWS - row).center();
                painter.circle_stroke(center, radius * 0.75, ring);
            }
        }
    }
}

impl Game for ConnectFourGame {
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

    /// Take back the player's last drop, and the computer's reply to it.
    fn undo(&mut self) {
        self.game.undo();
        self.falling = None;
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

        let now = ui.input(|input| input.time);
        self.fall_seconds = animation_seconds(ui, FALL_SECONDS);
        self.collect_reply(now);
        // One strip above the board for the preview disc, then the six rows.
        let layout = GridLayout::fit(ui.available_rect_before_wrap(), COLUMNS, ROWS + 1, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let hover_column = response
            .hover_pos()
            .and_then(|pos| layout.cell_at(pos))
            .map(|(column, _)| column);
        if let Some((column, _)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
        {
            self.player_drop(column, now);
        }
        if self.game.is_thinking() || self.is_falling(now) {
            ui.ctx().request_repaint();
        }
        self.paint(ui, &layout, hover_column, now);
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                let (column, from_top) = (index % COLUMNS, index / COLUMNS);
                if from_top == 0 {
                    return format!("Column {}: drop a disc here", column + 1);
                }
                let row = ROWS - from_top;
                let disc = self
                    .board()
                    .disc(column, row)
                    .map_or("empty", |player| PLAYER_NAMES[usize::from(player)]);
                format!(
                    "Column {}, row {} from the bottom: {disc}",
                    column + 1,
                    row + 1
                )
            });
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
            if !harness.state().game.is_thinking() && harness.state().falling.is_some() {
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

        let board = *harness.state().board();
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
            .filter(|&(column, row)| harness.state().board().disc(column, row).is_some())
            .count();
        assert_eq!(discs, 2);
        assert_eq!(harness.state().status(), "Your turn (Red)");
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), ConnectFour::new());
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

    #[test]
    fn with_animations_off_a_disc_lands_at_once() {
        let mut game = ConnectFourGame::new(1, Opponent::Human);
        game.fall_seconds = 0.0;

        game.player_drop(2, 10.0);

        assert!(!game.is_falling(10.0));
    }
}
