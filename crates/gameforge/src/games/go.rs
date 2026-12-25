//! Go board: stones on the line crossings, a Pass button, captures and a running count.

use std::borrow::Cow;

use eframe::egui::{Rect, Sense, Ui, UiBuilder, pos2};
use gameforge_core::go::{BLACK, Go, KOMI, PASS, POINTS, SIZE, WHITE, move_name, sgf};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::Opponent;
use super::computer::Match;
use super::go_board::{GoView, MAX_CELL, SIDE_NAMES, describe_point, paint_board};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Width kept to the right of the board for the move list.
const PANEL_WIDTH: f32 = 150.0;

/// The Go game as hosted by the launcher. The player is Black and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct GoGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Go>,
    last_move: Option<u8>,
    /// Who passed most recently, shown until the next stone.
    passed: Option<usize>,
    layout: Option<GridLayout>,
    /// The board as last drawn, to tell which stones a new move took. Not saved.
    #[serde(skip)]
    drawn: Option<Go>,
    /// Stones (point, side) the latest move took, fading away while it is animated.
    #[serde(skip)]
    captured: Vec<(usize, usize)>,
}

impl GoGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Go::new(), opponent, seed),
            last_move: None,
            passed: None,
            layout: None,
            drawn: None,
            captured: Vec::new(),
        }
    }

    fn board(&self) -> &Go {
        self.game.position()
    }

    /// Note that `side` just played `mv`.
    fn record(&mut self, side: usize, mv: u8) {
        if mv == PASS {
            self.passed = Some(side);
        } else {
            self.passed = None;
            self.last_move = Some(mv);
        }
    }

    /// Play `mv` for the person to move, if it is legal.
    fn play(&mut self, mv: u8) {
        let side = self.board().to_move();
        if self.game.play_human(mv) {
            self.record(side, mv);
        }
    }

    /// The name of `side` in messages: "You" for the person here, else as [`Match`] says.
    fn name(&self, side: usize) -> &'static str {
        // Sides are 0 and 1.
        self.game.side_name(u8::from(side != BLACK), SIDE_NAMES)
    }

    /// Remember the stones that left the board since it was last drawn, to fade them out.
    fn note_captures(&mut self) {
        let board = *self.board();
        if let Some(before) = self.drawn.filter(|before| *before != board) {
            self.captured = (0..POINTS)
                .filter(|&point| board.stone(point).is_none())
                .filter_map(|point| before.stone(point).map(|side| (point, side)))
                .collect();
        }
        self.drawn = Some(board);
    }

    /// Write the moves down for the move list; Go keeps no notation of its own.
    fn notation<'a>(_: &'a Go, moves: &'a [u8]) -> Cow<'a, [String]> {
        Cow::Owned(moves.iter().map(|&mv| move_name(mv)).collect())
    }

    /// What the board shows now.
    fn view(&self, ui: &Ui) -> GoView<'_> {
        GoView {
            board: self.game.shown(),
            // The last-move dot belongs to the game as it stands, not an earlier position.
            last: self.last_move.filter(|_| !self.game.is_reviewing()),
            hint: self.game.hint(),
            fading: (&self.captured, self.game.motion(ui).map(|(_, t)| t)),
            area: None,
        }
    }
}

impl Game for GoGame {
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
        self.passed = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        let state = if board.is_over() {
            let margin = board.score().abs();
            match self.name(board.leader()) {
                "You" => format!("You win by {margin}!"),
                name => format!("{name} wins by {margin}"),
            }
        } else {
            self.game.turn_status(SIDE_NAMES)
        };
        let pass = self
            .passed
            .filter(|_| !board.is_over())
            .map(|side| format!("{} passed. ", self.name(side)))
            .unwrap_or_default();
        let [black, white] = board.areas();
        Cow::Owned(format!(
            "{pass}{state}    Area: Black {black} : {white} + {KOMI} White    \
             Captured: Black {} : {} White",
            board.captures(BLACK),
            board.captures(1 - BLACK),
        ))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.game.awaiting_human(),
                    eframe::egui::Button::new(if self.game.hint() == Some(PASS) {
                        "Pass (hint)"
                    } else {
                        "Pass"
                    }),
                )
                .clicked()
            {
                self.play(PASS);
            }
        });
        ui.separator();

        // The computer, or the network opponent, moves for the side to move.
        let mover = self.board().to_move();
        if let Some(mv) = self.game.poll_computer() {
            self.record(mover, mv);
        }
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        let area = ui.available_rect_before_wrap();
        let board_area = Rect::from_min_max(area.min, pos2(area.max.x - PANEL_WIDTH, area.max.y));
        let layout = GridLayout::fit(board_area, SIZE, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some((x, y)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            && let Ok(point) = u8::try_from(y * SIZE + x)
        {
            self.play(point);
        }
        self.note_captures();
        paint_board(ui, &layout, &self.view(ui));
        let panel = Rect::from_min_max(
            pos2(layout.rect().max.x + 16.0, layout.rect().min.y),
            pos2(area.max.x, layout.rect().max.y),
        );
        ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| {
            ui.strong("Moves");
            if ui
                .button("Copy SGF")
                .on_hover_text("Copy the game in SGF, the file format Go programs share")
                .clicked()
            {
                let [black, white] = [BLACK, WHITE]
                    .map(|side| self.game.side_name(u8::from(side != BLACK), SIDE_NAMES));
                ui.ctx().copy_text(sgf(self.game.played(), black, white));
            }
            ui.separator();
            self.game.move_list(ui, Self::notation);
        });
        let view = self.view(ui);
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |point| {
                describe_point(&view, point)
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

    fn harness(opponent: Opponent) -> Harness<'static, GoGame> {
        let mut harness = Harness::builder().with_size([700.0, 700.0]).build_ui_state(
            |ui, game: &mut GoGame| game.ui(ui),
            GoGame::new(4, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_point(harness: &mut Harness<'_, GoGame>, point: usize) {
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

    fn wait_for_computer(harness: &mut Harness<'_, GoGame>) {
        for _ in 0..5000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }
    }

    #[test]
    fn clicking_a_point_places_a_stone_and_passes_the_turn() {
        let mut harness = harness(Opponent::Human);

        click_point(&mut harness, 40);

        let state = harness.state();
        assert_eq!(state.board().stone(40), Some(BLACK));
        assert_eq!(state.last_move, Some(40));
        assert!(state.status().starts_with("White to move"));
    }

    #[test]
    fn copy_sgf_puts_the_game_on_the_clipboard() {
        let mut harness = harness(Opponent::Human);
        click_point(&mut harness, 40);

        harness.get_by_label("Copy SGF").click();
        harness.run_steps(1);

        let copied = harness
            .output()
            .platform_output
            .commands
            .iter()
            .find_map(|command| match command {
                eframe::egui::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
            .expect("the game was copied");
        assert!(copied.starts_with("(;FF[4]GM[1]"), "{copied}");
        assert!(copied.ends_with(";B[ee])"), "{copied}");
    }

    #[test]
    fn clicking_an_earlier_move_shows_that_position_until_back_to_the_game() {
        let mut harness = harness(Opponent::Human);
        click_point(&mut harness, 40);
        click_point(&mut harness, 41);

        // Move names are padded to line up; the board point reads "E5: Black".
        harness.get_by_label(&format!("{:<7}", "E5")).click();
        harness.run_steps(2);

        assert_eq!(harness.state().game.shown().stone(41), None);
        assert!(!harness.state().game.awaiting_human());
        harness.get_by_label("Back to the game").click();
        harness.run_steps(2);
        assert_eq!(harness.state().game.shown().stone(41), Some(1 - BLACK));
        assert!(harness.state().game.awaiting_human());
    }

    #[test]
    fn stones_that_leave_the_board_are_noted_to_fade() {
        let mut game = GoGame::new(1, Opponent::Human);
        let mut before = Go::new();
        before.place(40).expect("the centre is open");
        game.drawn = Some(before);

        game.note_captures();

        assert_eq!(game.captured, [(40, BLACK)]);
        assert_eq!(game.drawn, Some(Go::new()));
    }

    #[test]
    fn clicking_a_stone_does_nothing() {
        let mut harness = harness(Opponent::Human);
        click_point(&mut harness, 40);

        click_point(&mut harness, 40);

        assert_eq!(harness.state().board().to_move(), 1 - BLACK);
    }

    #[test]
    fn two_passes_end_the_game_with_white_ahead_on_komi() {
        let mut harness = harness(Opponent::Human);

        harness.get_by_label("Pass").click();
        harness.run_steps(2);
        assert!(
            harness
                .state()
                .status()
                .starts_with("Black passed. White to move")
        );
        harness.get_by_label("Pass").click();
        harness.run_steps(2);

        let state = harness.state();
        assert!(state.board().is_over());
        assert!(state.status().starts_with("White wins by 7.5"));
    }

    #[test]
    fn the_computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_point(&mut harness, 40);
        wait_for_computer(&mut harness);

        assert_eq!(harness.state().board().to_move(), BLACK);
        assert!(harness.state().status().starts_with("Your turn"));
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), Go::new());
    }
}
