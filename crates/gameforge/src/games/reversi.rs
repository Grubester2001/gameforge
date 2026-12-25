//! Reversi board: opponent picker, legal-move hints, automatic passes and the computer.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Painter, Rect, Sense, Shape, Stroke, Ui, vec2};
use gameforge_core::random_seed;
use gameforge_core::reversi::{PASS, Reversi, SIZE};
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, Tween, animation_seconds, paint_hint};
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
/// Seconds a captured disc takes to turn over.
const FLIP_SECONDS: f64 = 0.3;

/// The discs the last move captured, turning over.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Flip {
    /// Bit `square` is set for each captured disc.
    squares: u64,
    tween: Tween,
}

/// Bit `square` set for each of `player`'s discs.
fn discs_of(board: &Reversi, player: u8) -> u64 {
    (0..64u8)
        .filter(|&square| board.disc(square) == Some(player))
        .fold(0, |mask, square| mask | 1 << square)
}

/// The Reversi game as hosted by the launcher. The player is Dark and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct ReversiGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Reversi>,
    last_move: Option<u8>,
    /// Discs captured by the last move, while they turn over. Not saved: a resumed game
    /// shows its discs at rest.
    #[serde(skip)]
    flip: Option<Flip>,
    /// How long a disc takes to turn over: zero with animations turned off.
    flip_seconds: f64,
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
            game: Match::new(Reversi::new(), opponent, seed),
            last_move: None,
            flip: None,
            flip_seconds: FLIP_SECONDS,
            passed: None,
            layout: None,
        }
    }

    fn board(&self) -> &Reversi {
        self.game.position()
    }

    /// Note a move just made by `player`, given the opponent's discs before it (`before`)
    /// and the time (`now`), so the captured discs can turn over.
    fn record(&mut self, player: u8, mv: u8, before: u64, now: f64) {
        if mv == PASS {
            self.passed = Some(player);
        } else {
            self.passed = None;
            self.last_move = Some(mv);
            let squares = before & discs_of(self.board(), player);
            self.flip = Tween::new(now, self.flip_seconds).map(|tween| Flip { squares, tween });
        }
    }

    /// A person to move with no legal placement passes automatically.
    fn auto_pass(&mut self) {
        if self.game.awaiting_human() && self.board().must_pass() {
            let player = self.board().to_move();
            if self.game.play_human(PASS) {
                self.record(player, PASS, 0, 0.0);
            }
        }
    }

    fn place(&mut self, square: u8, now: f64) {
        let player = self.board().to_move();
        let before = discs_of(self.board(), 1 - player);
        if self.game.play_human(square) {
            self.record(player, square, before, now);
        }
    }

    /// Paint `player`'s disc in `rect`, or one still turning over to `player` at `now`.
    fn paint_disc(&self, painter: &Painter, rect: Rect, square: u8, player: u8, now: f64) {
        let radius = rect.width() * 0.4;
        // Turning over: the disc narrows to an edge, then widens showing its new side.
        let progress = self
            .flip
            .filter(|flip| flip.squares & (1 << square) != 0)
            .map_or(1.0, |flip| flip.tween.progress(now));
        let shown = if progress < 0.5 { 1 - player } else { player };
        #[allow(clippy::cast_possible_truncation)] // a cosine, from -1.0 to 1.0
        let width = (progress * std::f64::consts::PI).cos().abs() as f32;
        let size = vec2(radius * width.max(0.05), radius);
        let outline = Stroke::new(1.0, DISC_COLORS[usize::from(1 - shown)]);
        painter.add(Shape::ellipse_filled(
            rect.center(),
            size,
            DISC_COLORS[usize::from(shown)],
        ));
        painter.add(Shape::ellipse_stroke(rect.center(), size, outline));
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout, now: f64) {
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
                self.paint_disc(painter, rect, square, player, now);
            } else if hints & (1 << square) != 0 {
                let hint = DISC_COLORS[usize::from(self.board().to_move())].gamma_multiply(0.45);
                painter.circle_filled(rect.center(), cell * 0.12, hint);
            }
            if self.game.hint() == Some(square) {
                paint_hint(painter, rect);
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
        self.last_move = None;
        self.flip = None;
        self.passed = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        let [dark, light] = board.counts();
        let state = if board.is_over() {
            self.game.win_status(board.winner(), PLAYER_NAMES)
        } else {
            self.game.turn_status(PLAYER_NAMES)
        };
        let pass = self
            .passed
            .map(|player| {
                let name = self.game.side_name(player, PLAYER_NAMES);
                format!("{name} had no move and passed. ")
            })
            .unwrap_or_default();
        Cow::Owned(format!("{pass}{state}    Dark {dark} : {light} Light"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.separator();

        let now = ui.input(|input| input.time);
        self.flip_seconds = animation_seconds(ui, FLIP_SECONDS);
        // The computer, or the network opponent, moves for the side to move.
        let mover = self.board().to_move();
        let before = discs_of(self.board(), 1 - mover);
        if let Some(mv) = self.game.poll_computer() {
            self.record(mover, mv, before, now);
        }
        self.auto_pass();
        let flipping = self.flip.is_some_and(|flip| flip.tween.is_running(now));
        if self.game.is_thinking() || flipping {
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
            self.place(square, now);
        }
        self.paint(ui, &layout, now);
        let board = self.board();
        let legal = if self.game.awaiting_human() {
            board.legal_squares()
        } else {
            0
        };
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                // A board has 64 squares, so the index fits in a u8.
                let square = u8::try_from(index).unwrap_or(u8::MAX);
                let what = match board.disc(square) {
                    Some(player) => PLAYER_NAMES[usize::from(player)],
                    None if legal & (1 << square) != 0 => "empty, you may play here",
                    None => "empty",
                };
                format!("{}: {what}", layout.place_name(index))
            });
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

        game.record(1, PASS, 0, 0.0);

        assert!(game.status().starts_with("Light had no move and passed."));
    }

    #[test]
    fn a_move_turns_over_the_captured_discs_unless_animations_are_off() {
        let mut game = ReversiGame::new(1, Opponent::Human);
        // Dark at 19 captures the Light disc at 27.
        game.place(19, 5.0);

        let flip = game.flip.expect("discs turning over");
        assert_eq!(flip.squares, 1 << 27);
        assert!(flip.tween.is_running(5.1) && !flip.tween.is_running(6.0));

        game.flip_seconds = 0.0;
        game.place(18, 7.0);
        assert_eq!(game.flip, None);
    }
}
