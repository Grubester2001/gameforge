//! Shogi against the computer, a friend or the network: the board with drops and the
//! promotion choice, the move list and the computer.

use std::borrow::Cow;

use eframe::egui::{Rect, Sense, Ui, UiBuilder, pos2, vec2};
use gameforge_core::ai::SearchGame;
use gameforge_core::random_seed;
use gameforge_core::shogi::{GOTE, Move, Outcome, SIZE, Shogi};
use serde::{Deserialize, Serialize};

use super::Opponent;
use super::computer::Match;
use super::shogi_board::{
    COLUMNS, MAX_CELL, MovePicker, PLAYER_NAMES, ShogiView, clicked, describe_cell, paint_board,
};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats;

const PANEL_WIDTH: f32 = 170.0;

/// The Shogi game as hosted by the launcher. The player is Sente, at the bottom.
#[derive(Debug, Serialize, Deserialize)]
pub struct ShogiGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Shogi>,
    /// The piece picked up and any promotion choice. Saves from before it existed have
    /// none.
    #[serde(default)]
    picker: MovePicker,
    layout: Option<GridLayout>,
}

impl ShogiGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Shogi::new(), opponent, seed),
            picker: MovePicker::default(),
            layout: None,
        }
    }

    fn shogi(&self) -> &Shogi {
        self.game.position()
    }

    /// The moves the player may make now: none while the computer or the other player
    /// moves.
    fn legal_moves(&self) -> Vec<Move> {
        if self.game.awaiting_human() {
            self.shogi().legal_moves()
        } else {
            Vec::new()
        }
    }

    /// Whether the board is shown from Gote's side: for the player of Gote over the
    /// network.
    fn flipped(&self) -> bool {
        self.game.local_side() == Some(GOTE)
    }

    /// What the board shows now, with `targets` for the picked-up piece and the piece
    /// gliding to its square, if one is.
    fn view<'a>(&'a self, targets: &'a [Move], gliding: Option<(u8, u8, f32)>) -> ShogiView<'a> {
        let shown = self.game.shown();
        ShogiView {
            position: shown.position(),
            last: shown.moves().last().copied(),
            selected: self.picker.selected(),
            targets,
            hint: self.game.hint(),
            flipped: self.flipped(),
            gliding,
        }
    }
}

impl Game for ShogiGame {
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
        let shogi = self.shogi();
        let won = |winner: u8| match self.game.side_name(winner, PLAYER_NAMES) {
            "You" => "you win".to_owned(),
            name => format!("{} wins", name.to_lowercase()),
        };
        if let Some(outcome) = shogi.outcome() {
            return Cow::Owned(match outcome {
                Outcome::Checkmate { winner } if self.game.local_side().is_some() => {
                    format!("Checkmate: {}!", won(winner))
                }
                Outcome::Checkmate { winner } => {
                    format!("Checkmate: {} wins!", PLAYER_NAMES[usize::from(winner)])
                }
                Outcome::PerpetualCheck { winner } if self.game.local_side().is_some() => {
                    format!("Perpetual check: {} by repetition.", won(winner))
                }
                Outcome::PerpetualCheck { winner } => format!(
                    "Perpetual check: {} wins by repetition.",
                    PLAYER_NAMES[usize::from(winner)]
                ),
                Outcome::Repetition => "Draw by fourfold repetition (sennichite).".to_owned(),
            });
        }
        let check = if shogi.position().in_check() {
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
        if let Some(mv) = self.picker.promotion_bar(ui) {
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
        let board_area = Rect::from_min_max(
            area.min + vec2(0.0, 14.0),
            pos2(area.max.x - PANEL_WIDTH, area.max.y),
        );
        let layout = GridLayout::fit(board_area, COLUMNS, SIZE, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let mover = self.shogi().position().side_to_move();
        if let Some(target) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .map(|press| press.pos)
            .and_then(|pos| layout.cell_at(pos))
            .and_then(|cell| clicked(cell, self.flipped(), mover))
        {
            let legal = self.legal_moves();
            // `Position` is `Copy`, so this copies it and frees `self` for the picker.
            let position = *self.shogi().position();
            if let Some(mv) = self.picker.click(&position, &legal, target) {
                self.game.play_human(mv);
            }
        }
        if self.game.is_reviewing() {
            // A piece picked up before looking back cannot move from an earlier position.
            self.picker.clear();
        }
        // A piece moved on the board glides there; a dropped piece simply appears.
        let gliding = self.game.motion(ui).and_then(|(mv, t)| match *mv {
            Move::Step { from, to, .. } => Some((from, to, t)),
            Move::Drop { .. } => None,
        });
        let targets = self.picker.targets(&self.legal_moves());
        let view = self.view(&targets, gliding);
        paint_board(ui, &layout, &view);
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                describe_cell(&view, index)
            });
        let panel = Rect::from_min_max(
            pos2(layout.rect().max.x + 20.0, layout.rect().min.y),
            pos2(area.max.x, layout.rect().max.y),
        );
        ui.scope_builder(UiBuilder::new().max_rect(panel), |ui| {
            ui.strong("Moves");
            ui.separator();
            self.game
                .move_list(ui, |shogi, _| Cow::Borrowed(shogi.notation()));
        });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::ai::Difficulty;
    use gameforge_core::shogi::{HAND_KINDS, Kind, SENTE};

    use super::*;
    use crate::games::shogi_board::{
        SENTE_HAND_COLUMN, Selection, hand_cell, hit, shown, square_cell,
    };

    fn harness(opponent: Opponent) -> Harness<'static, ShogiGame> {
        let mut harness = Harness::builder()
            .with_size([1000.0, 760.0])
            .build_ui_state(
                |ui, game: &mut ShogiGame| game.ui(ui),
                ShogiGame::new(2, opponent),
            );
        // The launcher installs the kanji font at startup; this harness has no launcher.
        crate::fonts::install(&harness.ctx);
        harness.run_steps(2);
        harness
    }

    fn click_cell(harness: &mut Harness<'_, ShogiGame>, (column, row): (usize, usize)) {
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
    fn clicking_a_pawn_and_its_target_plays_the_move() {
        let mut harness = harness(Opponent::Human);

        // Sente's pawn on 7g (row 6, column 2) to 7f.
        click_cell(&mut harness, square_cell(56));
        assert_eq!(
            harness.state().picker.selected(),
            Some(Selection::Board(56))
        );
        click_cell(&mut harness, square_cell(47));

        assert_eq!(harness.state().shogi().notation(), ["P-7f"]);
        assert!(harness.state().status().starts_with("Gote to move"));
    }

    #[test]
    fn a_bishop_trade_offers_promotion_and_then_a_drop() {
        let mut harness = harness(Opponent::Human);
        // 1. P-7f P-3d opens both bishops' diagonals; 2. Bx2b+ takes Gote's bishop.
        for (from, to) in [(56, 47), (24, 33)] {
            click_cell(&mut harness, square_cell(from));
            click_cell(&mut harness, square_cell(to));
        }
        click_cell(&mut harness, square_cell(64));
        click_cell(&mut harness, square_cell(16));
        assert_eq!(harness.state().picker.promotion(), Some((64, 16)));
        harness.get_by_label("Promote").click();
        harness.run_steps(2);
        assert_eq!(
            harness
                .state()
                .shogi()
                .notation()
                .last()
                .map(String::as_str),
            Some("Bx2b+")
        );

        // Gote's silver on 3a takes the horse back, so each side holds a bishop.
        click_cell(&mut harness, square_cell(6));
        click_cell(&mut harness, square_cell(16));
        let position = *harness.state().shogi().position();
        assert_eq!(position.in_hand(GOTE, Kind::Bishop), 1);
        assert_eq!(position.in_hand(SENTE, Kind::Bishop), 1);

        // Sente picks the bishop from hand and drops it on 5e.
        click_cell(&mut harness, hand_cell(SENTE, Kind::Bishop));
        assert_eq!(
            harness.state().picker.selected(),
            Some(Selection::Hand(Kind::Bishop))
        );
        click_cell(&mut harness, square_cell(40));
        assert_eq!(
            harness
                .state()
                .shogi()
                .notation()
                .last()
                .map(String::as_str),
            Some("B*5e")
        );
    }

    #[test]
    fn computer_replies_and_undo_takes_both_back() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_cell(&mut harness, square_cell(56));
        click_cell(&mut harness, square_cell(47));
        for _ in 0..3000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().shogi().moves().len(), 2);
        harness.state_mut().undo();
        assert_eq!(*harness.state().shogi(), Shogi::new());
    }

    #[test]
    fn gote_over_the_network_sees_the_board_turned_around() {
        let (_host, guest) = crate::lan::testing::connected_pair();
        let mut game = ShogiGame::new(1, Opponent::Lan);
        game.game.attach_lan(guest);

        assert!(game.flipped());
        // The top-left board cell on screen shows the bottom-right square, 1i.
        let (column, row) = shown(game.flipped(), (1, 0));
        assert_eq!(hit(column, row), Some(Selection::Board(80)));
        // Gote's own hand moves to the bottom right, where Sente's normally is.
        assert_eq!(
            shown(game.flipped(), hand_cell(GOTE, HAND_KINDS[0])).0,
            SENTE_HAND_COLUMN
        );
        assert!(game.status().starts_with("Waiting for your opponent"));
    }
}
