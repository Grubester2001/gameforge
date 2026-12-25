//! Mancala board: two rows of pits between the stores, with the computer or a second player.

use std::borrow::Cow;
use std::f32::consts::PI;

use eframe::egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use gameforge_core::mancala::{Mancala, PITS, Sowing};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::Match;
use super::{Opponent, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

const MAX_CELL: f32 = 90.0;
/// Board columns: a store at each end and six pits between.
const COLUMNS: usize = PITS + 2;
const BOARD_COLOR: Color32 = Color32::from_rgb(120, 78, 44);
const HOLE_COLOR: Color32 = Color32::from_rgb(78, 48, 26);
const SEED_COLOR: Color32 = Color32::from_rgb(232, 214, 160);
const PLAYABLE_COLOR: Color32 = Color32::from_rgb(255, 210, 90);
const LAST_COLOR: Color32 = Color32::from_rgb(229, 57, 53);
const PLAYER_NAMES: [&str; 2] = ["South", "North"];
/// Seeds drawn as dots in one hole; the count is always written out as well.
const MAX_DRAWN_SEEDS: u8 = 24;

/// Board column of `player`'s pit `pit`. Sowing runs left to right along the bottom row
/// (player 0) and right to left along the top row (player 1).
const fn pit_column(player: u8, pit: usize) -> usize {
    if player == 0 { pit + 1 } else { PITS - pit }
}

/// The pit at a board column and row, as `(player, pit)`; `None` for the stores.
fn pit_at(column: usize, row: usize) -> Option<(u8, usize)> {
    (1..=PITS).contains(&column).then(|| {
        if row == 1 {
            (0, column - 1)
        } else {
            (1, PITS - column)
        }
    })
}

/// The Mancala game as hosted by the launcher. The player sits South and moves first.
#[derive(Debug, Serialize, Deserialize)]
pub struct MancalaGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Match<Mancala>,
    /// The most recent sowing and who made it, for highlighting and the status line.
    last: Option<(u8, Sowing)>,
    layout: Option<GridLayout>,
}

impl MancalaGame {
    /// Start a game against `opponent`, with `seed` driving the computer's choices.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Match::new(Mancala::new(), opponent, seed),
            last: None,
            layout: None,
        }
    }

    fn board(&self) -> &Mancala {
        self.game.position()
    }

    /// Note `pit` being sown from `before`, the position it was played in.
    fn record(&mut self, before: Mancala, pit: u8) {
        let mut copy = before;
        if let Ok(sowing) = copy.sow(pit) {
            self.last = Some((before.to_move(), sowing));
        }
    }

    fn sow(&mut self, pit: u8) {
        let before = *self.board();
        if self.game.play_human(pit) {
            self.record(before, pit);
        }
    }

    /// Screen rectangle of ring index `hole` (0 to 13); a store spans both rows.
    fn hole_rect(layout: &GridLayout, hole: usize) -> Rect {
        let player = u8::from(hole > PITS);
        let offset = hole - usize::from(player) * (PITS + 1);
        if offset == PITS {
            // Stores fill both rows: player 0's on the right, player 1's on the left.
            let column = if player == 0 { COLUMNS - 1 } else { 0 };
            layout
                .cell_rect(column, 0)
                .union(layout.cell_rect(column, 1))
        } else {
            layout.cell_rect(pit_column(player, offset), usize::from(player == 0))
        }
    }

    /// Seeds in ring index `hole`.
    fn seeds(&self, hole: usize) -> u8 {
        let player = u8::from(hole > PITS);
        let offset = hole - usize::from(player) * (PITS + 1);
        if offset == PITS {
            self.board().store(player)
        } else {
            self.board().pit(player, offset)
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout, hovered: Option<(u8, usize)>) {
        let painter = ui.painter();
        let cell = layout.cell_rect(0, 0).width();
        painter.rect_filled(layout.rect(), CornerRadius::same(12), BOARD_COLOR);
        let mover = self.board().to_move();
        let playable = self.game.awaiting_human();
        for hole in 0..2 * (PITS + 1) {
            let rect = Self::hole_rect(layout, hole).shrink(cell * 0.08);
            let seeds = self.seeds(hole);
            let player = u8::from(hole > PITS);
            let offset = hole - usize::from(player) * (PITS + 1);
            let is_pit = offset < PITS;
            let movable = playable && is_pit && player == mover && seeds > 0;
            let outline = if movable && hovered == Some((player, offset)) {
                Stroke::new(3.0, PLAYABLE_COLOR)
            } else if movable {
                Stroke::new(1.5, PLAYABLE_COLOR.gamma_multiply(0.6))
            } else {
                Stroke::NONE
            };
            painter.rect(
                rect,
                // egui caps the radius at half the shorter side, so this rounds fully.
                CornerRadius::same(u8::MAX),
                HOLE_COLOR,
                outline,
                eframe::egui::StrokeKind::Inside,
            );
            if is_pit && player == mover && self.game.hint() == u8::try_from(offset).ok() {
                paint_hint(painter, rect);
            }
            Self::paint_seeds(painter, rect, seeds, cell);
            painter.text(
                rect.center_bottom() - vec2(0.0, cell * 0.04),
                Align2::CENTER_BOTTOM,
                seeds.to_string(),
                FontId::proportional(cell * 0.2),
                Color32::WHITE,
            );
            if self
                .last
                .is_some_and(|(_, sowing)| sowing.last_hole == hole)
            {
                painter.circle_filled(
                    rect.center_top() + vec2(0.0, cell * 0.1),
                    cell * 0.05,
                    LAST_COLOR,
                );
            }
        }
    }

    /// Seeds as dots in a sunflower pattern: each seed turns by the golden angle and steps
    /// outward, which packs any count evenly without a lookup table.
    fn paint_seeds(painter: &eframe::egui::Painter, rect: Rect, seeds: u8, cell: f32) {
        const GOLDEN_ANGLE: f32 = PI * (3.0 - 2.236_068);
        let center = rect.center() - vec2(0.0, cell * 0.06);
        let spacing = cell * 0.055;
        for seed in 0..seeds.min(MAX_DRAWN_SEEDS) {
            let index = f32::from(seed);
            let radius = spacing * (index + 0.5).sqrt();
            let angle = index * GOLDEN_ANGLE;
            let pos = Pos2::new(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            );
            painter.circle_filled(pos, cell * 0.04, SEED_COLOR);
        }
    }

    fn name(&self, player: u8) -> &'static str {
        self.game.side_name(player, PLAYER_NAMES)
    }
}

impl Game for MancalaGame {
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
        self.last = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let board = self.board();
        let note = match self.last {
            Some((player, sowing)) if sowing.captured > 0 => {
                format!("{} captured {} seeds. ", self.name(player), sowing.captured)
            }
            Some((player, sowing)) if sowing.extra_turn && !board.is_over() => {
                format!("{} gets another turn. ", self.name(player))
            }
            _ => String::new(),
        };
        let state = if board.is_over() {
            self.game.win_status(board.winner(), PLAYER_NAMES)
        } else {
            self.game.turn_status(PLAYER_NAMES)
        };
        Cow::Owned(format!(
            "{note}{state}    Stores: {} {} : {} {}",
            PLAYER_NAMES[0],
            board.store(0),
            board.store(1),
            PLAYER_NAMES[1]
        ))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = self.game.controls(ui) {
            *self = Self::new(random_seed(), opponent);
        }
        ui.separator();

        let before = *self.board();
        if let Some(pit) = self.game.poll_computer() {
            self.record(before, pit);
        }
        if self.game.is_thinking() {
            ui.ctx().request_repaint();
        }

        let layout = GridLayout::fit(ui.available_rect_before_wrap(), COLUMNS, 2, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        let pit_under = |pos: Pos2| layout.cell_at(pos).and_then(|(x, y)| pit_at(x, y));
        let hovered = response.hover_pos().and_then(pit_under);
        if let Some((player, pit)) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .and_then(|press| pit_under(press.pos))
            && player == self.board().to_move()
            && let Ok(pit) = u8::try_from(pit)
        {
            self.sow(pit);
        }
        self.paint(ui, &layout, hovered);
        let hint = self.game.hint();
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                let (column, row) = (index % COLUMNS, index / COLUMNS);
                let Some((player, pit)) = pit_at(column, row) else {
                    let owner = u8::from(column == 0);
                    let seeds = self.board().store(owner);
                    return format!("{} store: {seeds} seeds", PLAYER_NAMES[usize::from(owner)]);
                };
                let seeds = self.board().pit(player, pit);
                let hinted = if player == self.board().to_move()
                    && hint.is_some_and(|hinted| usize::from(hinted) == pit)
                {
                    ", hint"
                } else {
                    ""
                };
                let name = PLAYER_NAMES[usize::from(player)];
                format!("{name} pit {}: {seeds} seeds{hinted}", pit + 1)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use gameforge_core::ai::Difficulty;

    use super::*;

    fn harness(opponent: Opponent) -> Harness<'static, MancalaGame> {
        let mut harness = Harness::builder().with_size([900.0, 400.0]).build_ui_state(
            |ui, game: &mut MancalaGame| game.ui(ui),
            MancalaGame::new(4, opponent),
        );
        harness.run_steps(2);
        harness
    }

    fn click_pit(harness: &mut Harness<'_, MancalaGame>, player: u8, pit: usize) {
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(pit_column(player, pit), usize::from(player == 0))
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn columns_and_pits_map_both_ways() {
        for player in 0..2 {
            for pit in 0..PITS {
                let row = usize::from(player == 0);
                assert_eq!(pit_at(pit_column(player, pit), row), Some((player, pit)));
            }
        }
        assert_eq!(pit_at(0, 0), None);
        assert_eq!(pit_at(COLUMNS - 1, 1), None);
    }

    #[test]
    fn sowing_into_the_store_announces_another_turn() {
        let mut harness = harness(Opponent::Human);

        click_pit(&mut harness, 0, 2);

        let state = harness.state();
        assert_eq!(state.board().store(0), 1);
        assert_eq!(state.board().to_move(), 0);
        assert!(
            state
                .status()
                .starts_with("South gets another turn. South to move")
        );
    }

    #[test]
    fn the_other_players_pits_and_empty_pits_do_nothing() {
        let mut harness = harness(Opponent::Human);

        click_pit(&mut harness, 1, 0);
        assert_eq!(*harness.state().board(), Mancala::new());

        click_pit(&mut harness, 0, 0);
        click_pit(&mut harness, 1, 0);
        click_pit(&mut harness, 0, 0);
        assert_eq!(harness.state().board().to_move(), 0, "pit 0 is empty");
    }

    #[test]
    fn computer_replies_and_undo_restores_the_start() {
        let mut harness = harness(Opponent::Computer(Difficulty::Easy));

        click_pit(&mut harness, 0, 0);
        for _ in 0..1000 {
            if !harness.state().game.is_thinking() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            harness.step();
        }

        assert_eq!(harness.state().board().to_move(), 0);
        assert!(harness.state().last.is_some_and(|(player, _)| player == 1));
        harness.state_mut().undo();
        assert_eq!(*harness.state().board(), Mancala::new());
        assert!(harness.state().status().starts_with("Your turn"));
    }
}
