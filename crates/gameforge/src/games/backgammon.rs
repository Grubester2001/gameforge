//! Backgammon board: dice, click-to-move checkers, the doubling cube and a running score,
//! against the computer, a second player here, or one on another computer of the network.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Button, Checkbox, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape,
    Stroke, Ui, vec2,
};
use gameforge_core::backgammon::{
    Backgammon, Board, CHECKERS, Outcome, Phase, Play, Spot, Step, WinKind,
};
use gameforge_core::random_seed;
use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};

use super::computer::refuse_network;
use super::{Opponent, Pacer, REPLY_SECONDS, opponent_picker, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::lan::{self, Lan, Message};
use crate::sound::{Cue, on_ok};
use crate::stats;

const MAX_CELL: f32 = 46.0;
/// Board columns: 12 points, the bar between the two halves, and the bear-off tray.
const COLUMNS: usize = 14;
const BAR_COLUMN: usize = 6;
const TRAY_COLUMN: usize = 13;
/// Board rows: six for each half and one in the middle for the dice.
const ROWS: usize = 13;
const MIDDLE_ROW: usize = 6;
/// Checkers drawn in one stack before the rest are shown as a number.
const STACK: u8 = 5;
const BOARD_COLOR: Color32 = Color32::from_rgb(46, 92, 60);
const BAR_COLOR: Color32 = Color32::from_rgb(92, 60, 36);
const POINT_COLORS: [Color32; 2] = [
    Color32::from_rgb(214, 190, 140),
    Color32::from_rgb(150, 56, 46),
];
const CHECKER_COLORS: [Color32; 2] = [
    Color32::from_rgb(240, 238, 230),
    Color32::from_rgb(32, 32, 36),
];
const SELECTED_COLOR: Color32 = Color32::from_rgb(255, 210, 90);
const TARGET_COLOR: Color32 = Color32::from_rgb(90, 200, 255);
const PLAYER_NAMES: [&str; 2] = ["White", "Black"];
/// The side the computer plays.
const COMPUTER: u8 = 1;
/// The side the host of a network game plays; the guest plays the other.
const HOST: u8 = 0;
/// The number of action codes before the steps; see [`Action::encode`].
const STEPS: u32 = 6;

/// Board column of `point`, and whether it is in the top half. White's home board is the
/// bottom right, so point 0 sits at the bottom right and point 23 at the top right.
const fn point_column(point: usize) -> (usize, bool) {
    match point {
        0..=5 => (12 - point, false),
        6..=11 => (11 - point, false),
        12..=17 => (point - 12, true),
        _ => (point - 11, true),
    }
}

/// The point at a board column and row, if any.
fn point_at(column: usize, row: usize) -> Option<usize> {
    let top = row < MIDDLE_ROW;
    if row == MIDDLE_ROW || column == BAR_COLUMN || column >= TRAY_COLUMN {
        return None;
    }
    Some(match (top, column < BAR_COLUMN) {
        (true, true) => 12 + column,
        (true, false) => column + 11,
        (false, true) => 11 - column,
        (false, false) => 12 - column,
    })
}

/// Point number as `player` counts it: 1 is their bear-off end, 24 the far end.
fn point_label(player: u8, point: u8) -> u8 {
    if player == 0 { point + 1 } else { 24 - point }
}

/// A play in standard notation, such as "bar/22 13/7".
fn notation(player: u8, steps: &[Step]) -> String {
    let spot = |spot: Spot| match spot {
        Spot::Bar => "bar".to_owned(),
        Spot::Point(point) => point_label(player, point).to_string(),
        Spot::Off => "off".to_owned(),
    };
    if steps.is_empty() {
        return "no move".to_owned();
    }
    steps
        .iter()
        .map(|step| format!("{}/{}", spot(step.from), spot(step.to)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The part of the board belonging to `spot`: a point's half column, or the whole bar or
/// tray column.
fn spot_rect(layout: &GridLayout, spot: Spot) -> Rect {
    match spot {
        Spot::Bar => column_rect(layout, BAR_COLUMN),
        Spot::Off => column_rect(layout, TRAY_COLUMN),
        Spot::Point(point) => {
            let (column, top) = point_column(usize::from(point));
            let (first, last) = if top {
                (0, MIDDLE_ROW - 1)
            } else {
                (MIDDLE_ROW + 1, ROWS - 1)
            };
            layout
                .cell_rect(column, first)
                .union(layout.cell_rect(column, last))
        }
    }
}

/// A whole board column, top to bottom.
fn column_rect(layout: &GridLayout, column: usize) -> Rect {
    layout
        .cell_rect(column, 0)
        .union(layout.cell_rect(column, ROWS - 1))
}

/// What to highlight: where the selected checker can go, and which checkers can move.
struct Marks {
    targets: Vec<Spot>,
    sources: Vec<Spot>,
}

/// One thing a player does: the unit a network game sends to the other computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Roll,
    Double,
    /// Answer a double: accept it (`true`) or decline it.
    Answer(bool),
    /// Take back the last step of this turn.
    Undo,
    /// End the turn once its steps are taken.
    Done,
    Step(Step),
}

impl Action {
    /// The action as a number for the network: a fixed code, or for a step [`STEPS`] plus
    /// its place in `game`'s legal steps. `None` for a step that is not legal now.
    fn encode(self, game: &Backgammon) -> Option<u32> {
        Some(match self {
            Self::Roll => 0,
            Self::Double => 1,
            Self::Answer(false) => 2,
            Self::Answer(true) => 3,
            Self::Undo => 4,
            Self::Done => 5,
            Self::Step(step) => {
                let index = game.legal_steps().iter().position(|legal| *legal == step)?;
                STEPS + u32::try_from(index).ok()?
            }
        })
    }

    /// The action `code` names in `game`, the reverse of [`Self::encode`]; `None` for a
    /// step number past the legal steps.
    fn decode(code: u32, game: &Backgammon) -> Option<Self> {
        Some(match code {
            0 => Self::Roll,
            1 => Self::Double,
            2 => Self::Answer(false),
            3 => Self::Answer(true),
            4 => Self::Undo,
            5 => Self::Done,
            _ => {
                let index = usize::try_from(code - STEPS).ok()?;
                Self::Step(*game.legal_steps().get(index)?)
            }
        })
    }
}

/// A network game: the connection, and how far the two computers have got.
///
/// Both computers roll the dice from the same seed, which the host picks for each game
/// and sends (a deal); after that each side sends its actions, numbered in one count
/// with the deals so a stray message shows up at once.
#[derive(Debug, Default)]
struct Network {
    lan: Lan,
    /// The number of the next deal or action, counted from connecting.
    ply: u32,
    /// Whether this game's seed is agreed: the host deals on connecting and for each new
    /// game, and the guest waits for it.
    dealt: bool,
}

/// The Backgammon game as hosted by the launcher. The player is White, except as the
/// guest of a network game.
#[derive(Debug, Serialize, Deserialize)]
pub struct BackgammonGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Backgammon,
    opponent: Opponent,
    #[serde(skip, default = "gameforge_core::fresh_rng")]
    rng: StdRng,
    selected: Option<Spot>,
    /// The computer's last turn: its dice and play, for the status line.
    computer_turn: Option<([u8; 2], Play)>,
    /// Spaces the computer's turn out from the person's last action. Games saved before
    /// it existed load with a fresh one.
    #[serde(default)]
    pacer: Pacer,
    /// Points won by each side over the games played in this session.
    score: [u32; 2],
    layout: Option<GridLayout>,
    /// The step Hint suggested, with the game as it stood then; shown until the game
    /// changes. Not saved.
    #[serde(skip)]
    hint: Option<(Step, Backgammon)>,
    /// The network game, when playing over the network. Such a game is never saved:
    /// writing one out fails, so the launcher keeps no copy of it.
    #[serde(serialize_with = "refuse_network", skip_deserializing)]
    network: Option<Network>,
}

impl BackgammonGame {
    /// Start a game against `opponent`, with the doubling cube if `cube` is set and `seed`
    /// driving the dice.
    #[must_use]
    pub fn new(seed: u64, opponent: Opponent, cube: bool) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        Self {
            cursor: KeyCursor::default(),
            game: Backgammon::new(cube, &mut rng),
            opponent,
            rng,
            selected: None,
            computer_turn: None,
            pacer: Pacer::default(),
            score: [0; 2],
            layout: None,
            hint: None,
            network: (opponent == Opponent::Lan).then(Network::default),
        }
    }

    /// Start over from `seed`, keeping the opponent, the cube setting, the session score
    /// and the network connection.
    fn restart(&mut self, seed: u64) {
        let network = self.network.take();
        let score = self.score;
        *self = Self::new(seed, self.opponent, self.game.cube_enabled());
        self.score = score;
        self.network = network;
    }

    /// The suggested step, while the game is as it was when Hint was pressed.
    fn shown_hint(&self) -> Option<Step> {
        self.hint
            .as_ref()
            .filter(|(_, then)| *then == self.game)
            .map(|&(step, _)| step)
    }

    fn against_computer(&self) -> bool {
        self.opponent.computer().is_some()
    }

    /// The side the person at this computer plays, when only one side is theirs: White
    /// against the computer, the side assigned once a network game is connected, and
    /// `None` when two people share this computer.
    fn local_side(&self) -> Option<u8> {
        match self.opponent {
            Opponent::Computer(_) | Opponent::Tournament(_) => Some(1 - COMPUTER),
            Opponent::Human => None,
            Opponent::Lan => self.network.as_ref().and_then(|network| {
                // `then` maps `true` to `Some`, so the side counts only once dealt.
                network.dealt.then(|| network.lan.local_side()).flatten()
            }),
        }
    }

    /// The side to act now: the mover, or the one answering a double.
    fn actor(&self) -> u8 {
        match self.game.phase() {
            Phase::DoubleOffered => 1 - self.game.to_move(),
            Phase::Rolling | Phase::Moving | Phase::Over(_) => self.game.to_move(),
        }
    }

    /// Whether the side to act now is the computer.
    fn computer_acts(&self) -> bool {
        self.against_computer() && self.actor() == COMPUTER && !self.is_over()
    }

    /// Whether a person here may act now: the game goes on and it is their side's turn.
    fn may_act(&self) -> bool {
        !self.is_over()
            && match self.opponent {
                Opponent::Human => true,
                Opponent::Computer(_) | Opponent::Tournament(_) | Opponent::Lan => {
                    self.local_side() == Some(self.actor())
                }
            }
    }

    fn is_over(&self) -> bool {
        matches!(self.game.phase(), Phase::Over(_))
    }

    fn name(&self, player: u8) -> &'static str {
        match self.local_side() {
            Some(side) if side == player => "You",
            Some(_) if self.against_computer() => "The computer",
            Some(_) => "Your opponent",
            None => PLAYER_NAMES[usize::from(player)],
        }
    }

    /// Let the computer act until it is a person's turn: answer a double, double, roll
    /// and play.
    fn run_computer(&mut self) {
        let Some(difficulty) = self.opponent.computer() else {
            return;
        };
        let (depth, chance) = Backgammon::ai_settings(difficulty);
        while self.computer_acts() {
            let result = match self.game.phase() {
                Phase::DoubleOffered => {
                    let accept = self.game.computer_accepts_double();
                    self.game.answer_double(accept)
                }
                Phase::Rolling if self.game.computer_wants_to_double() => {
                    // The person answers with the Accept and Decline buttons.
                    let _ = self.game.offer_double();
                    return;
                }
                Phase::Rolling => self.game.roll(&mut self.rng).map(|_| ()),
                Phase::Moving => {
                    let play = self.game.choose_play(depth, chance, &mut self.rng);
                    self.computer_turn = Some((self.game.dice(), play));
                    on_ok(self.game.play(&play), Cue::Piece)
                }
                Phase::Over(_) => return,
            };
            if result.is_err() {
                return;
            }
        }
    }

    /// Handle a click on `spot`: pick a checker to move, or move the picked one there.
    fn click(&mut self, spot: Spot) {
        if !self.may_act() || self.game.phase() != Phase::Moving {
            return;
        }
        let steps = self.game.legal_steps();
        if let Some(from) = self.selected
            && let Some(&step) = steps.iter().find(|s| s.from == from && s.to == spot)
        {
            self.act(Action::Step(step));
            let still_movable = self.game.legal_steps().iter().any(|s| s.from == from);
            self.selected = still_movable.then_some(from);
            return;
        }
        self.selected = steps.iter().any(|s| s.from == spot).then_some(spot);
    }

    /// Add a game just finished to the session score.
    fn finish_if_won(&mut self) {
        if let Phase::Over(outcome) = self.game.phase() {
            self.score[usize::from(outcome.winner)] += outcome.points;
        }
    }

    /// Make `action` for the side to act, whoever chose it.
    ///
    /// # Returns
    ///
    /// Whether it was made; `false` if it does not fit the game now.
    fn apply(&mut self, action: Action) -> bool {
        let result = match action {
            Action::Roll => self.game.roll(&mut self.rng).map(|_| ()),
            Action::Double => self.game.offer_double(),
            Action::Answer(accept) => self.game.answer_double(accept),
            Action::Undo if self.game.can_undo_step() => {
                self.game.undo_step();
                Ok(())
            }
            Action::Undo => return false,
            Action::Done => self.game.end_turn(),
            Action::Step(step) => on_ok(self.game.step(step), Cue::Piece),
        };
        if result.is_err() {
            return false;
        }
        if !matches!(action, Action::Step(_)) {
            self.selected = None;
        }
        if action == Action::Roll {
            self.computer_turn = None;
        }
        self.finish_if_won();
        true
    }

    /// Make `action` for the person here, if it is theirs to make, and tell the other
    /// computer in a network game. The computer replies from [`Game::ui`], after a pause.
    fn act(&mut self, action: Action) {
        if !self.may_act() {
            return;
        }
        // Encode before acting: a step's number is its place among the steps legal now.
        let code = action.encode(&self.game);
        if !self.apply(action) {
            return;
        }
        if let (Some(network), Some(code)) = (&mut self.network, code) {
            network.lan.send(&Message::Move {
                ply: network.ply,
                index: code,
            });
            network.ply += 1;
        }
    }

    /// The name of the game in a network greeting: both computers must play the same
    /// version with the same cube setting.
    fn network_key(&self) -> String {
        let cube = if self.game.cube_enabled() {
            " cube"
        } else {
            ""
        };
        format!("{}{cube}", std::any::type_name::<Self>())
    }

    /// As the host, start a game from a new seed and send it to the guest.
    fn deal(&mut self) {
        let seed = random_seed();
        self.restart(seed);
        if let Some(network) = &mut self.network {
            network.lan.send(&Message::Deal {
                ply: network.ply,
                seed,
            });
            network.ply += 1;
            network.dealt = true;
        }
    }

    /// Move the network setup along and act on what the other computer sent: the host
    /// deals once connected, and each side follows the other's deals and actions. Anything
    /// that does not fit this game ends the connection.
    fn poll_network(&mut self) {
        let key = self.network_key();
        loop {
            let Some(network) = &mut self.network else {
                return;
            };
            let message = network.lan.poll(&key);
            let Some(side) = network.lan.local_side() else {
                // Not connected (or no longer): a new connection counts from 0 again.
                network.ply = 0;
                network.dealt = false;
                return;
            };
            if side == HOST && !network.dealt {
                self.deal();
            }
            let Some(message) = message else {
                return;
            };
            if !self.follow(side, &message)
                && let Some(network) = &mut self.network
            {
                network.lan.fail_out_of_step();
            }
        }
    }

    /// Follow `message` from the other computer, this one playing `side`.
    ///
    /// # Returns
    ///
    /// Whether it fit the game; `false` means the two computers disagree.
    fn follow(&mut self, side: u8, message: &Message) -> bool {
        let Some(network) = &mut self.network else {
            return true;
        };
        // `*message`: match the message itself; its numbers are copied out.
        match *message {
            Message::Deal { ply, seed } if side != HOST => {
                self.restart(seed);
                if let Some(network) = &mut self.network {
                    network.ply = ply.saturating_add(1);
                    network.dealt = true;
                }
                true
            }
            // The guest asks for a new game; the host deals it.
            Message::NewGame if side == HOST => {
                self.deal();
                true
            }
            // An action from before the host's latest deal, or one reaching a guest that
            // has asked for a new game: the deal replaces that game, so pass over it.
            Message::Move { ply, .. } if (side == HOST && ply < network.ply) || !network.dealt => {
                true
            }
            Message::Move { ply, index } if ply == network.ply && self.actor() != side => {
                let made =
                    Action::decode(index, &self.game).is_some_and(|action| self.apply(action));
                if made && let Some(network) = &mut self.network {
                    network.ply += 1;
                }
                made
            }
            Message::Deal { .. }
            | Message::NewGame
            | Message::Move { .. }
            | Message::Hello { .. } => false,
        }
    }

    fn run_computer_and_score(&mut self) {
        let was_over = self.is_over();
        self.run_computer();
        if !was_over {
            self.finish_if_won();
        }
    }

    /// The buttons for the current phase.
    fn action_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let mut cube = self.game.cube_enabled();
            // Both computers of a network game must agree on the cube, so it is fixed once
            // they connect.
            let connected = self
                .network
                .as_ref()
                .is_some_and(|network| network.lan.local_side().is_some());
            if ui
                .add_enabled(!connected, Checkbox::new(&mut cube, "Doubling cube"))
                .changed()
            {
                let score = self.score;
                *self = Self::new(random_seed(), self.opponent, cube);
                self.score = score;
                self.run_computer_and_score();
                return;
            }
            ui.separator();
            if !self.may_act() {
                return;
            }
            match self.game.phase() {
                Phase::Rolling => {
                    if self.game.can_double() && ui.button("Double").clicked() {
                        self.act(Action::Double);
                    }
                    if ui.button("Roll").clicked() {
                        self.act(Action::Roll);
                    }
                }
                Phase::DoubleOffered => {
                    if ui.button("Accept").clicked() {
                        self.act(Action::Answer(true));
                    }
                    if ui.button("Decline").clicked() {
                        self.act(Action::Answer(false));
                    }
                }
                Phase::Moving => {
                    if self.game.turn_complete() && ui.button("Done").clicked() {
                        self.act(Action::Done);
                    }
                    // A network game has no hints, as the other player cannot see them.
                    let can_hint = self.network.is_none()
                        && !self.game.turn_complete()
                        && self.shown_hint().is_none();
                    if ui
                        .add_enabled(can_hint, Button::new("Hint"))
                        .on_hover_text("Mark the step the computer would make on Hard")
                        .clicked()
                    {
                        self.hint = self.game.hint().map(|step| (step, self.game.clone()));
                    }
                }
                Phase::Over(_) => {}
            }
        });
    }

    fn spot_at(layout: &GridLayout, pos: Pos2) -> Option<Spot> {
        let (column, row) = layout.cell_at(pos)?;
        if column == TRAY_COLUMN {
            return Some(Spot::Off);
        }
        if column == BAR_COLUMN {
            return Some(Spot::Bar);
        }
        point_at(column, row).and_then(|point| u8::try_from(point).ok().map(Spot::Point))
    }

    /// Centers of the checkers drawn on `point`, from the edge inward.
    fn stack_position(layout: &GridLayout, point: usize, index: u8) -> Pos2 {
        let (column, top) = point_column(point);
        let row = usize::from(index.min(STACK - 1));
        let row = if top { row } else { ROWS - 1 - row };
        layout.cell_rect(column, row).center()
    }

    fn paint_checker(painter: &Painter, center: Pos2, radius: f32, player: u8, label: &str) {
        let color = CHECKER_COLORS[usize::from(player)];
        let edge = CHECKER_COLORS[usize::from(1 - player)].gamma_multiply(0.6);
        painter.circle(center, radius, color, Stroke::new(1.5, edge));
        if !label.is_empty() {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(radius),
                CHECKER_COLORS[usize::from(1 - player)],
            );
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        painter.rect_filled(layout.rect(), CornerRadius::same(6), BOARD_COLOR);
        painter.rect_filled(column_rect(layout, BAR_COLUMN), 0.0, BAR_COLOR);
        painter.rect_filled(column_rect(layout, TRAY_COLUMN), 0.0, BAR_COLOR);
        let steps = self.game.legal_steps();
        let marks = Marks {
            targets: self
                .selected
                .map(|from| {
                    steps
                        .iter()
                        .filter(|s| s.from == from)
                        .map(|s| s.to)
                        .collect()
                })
                .unwrap_or_default(),
            sources: steps.iter().map(|s| s.from).collect(),
        };
        for point in 0..24 {
            self.paint_point(painter, layout, point, &marks);
        }
        self.paint_bar_and_tray(painter, layout, &marks);
        self.paint_dice(painter, layout);
        if let Some(step) = self.shown_hint() {
            for spot in [step.from, step.to] {
                paint_hint(painter, spot_rect(layout, spot));
            }
        }
    }

    /// One point: its triangle (outlined when it is a target) and its stack of checkers
    /// (ringed when they can move).
    fn paint_point(&self, painter: &Painter, layout: &GridLayout, point: usize, marks: &Marks) {
        let radius = layout.cell_rect(0, 0).width() * 0.45;
        let (column, top) = point_column(point);
        let base = layout.cell_rect(column, if top { 0 } else { ROWS - 1 });
        let tip_row = if top {
            usize::from(STACK) - 1
        } else {
            ROWS - usize::from(STACK)
        };
        let tip = layout.cell_rect(column, tip_row);
        let (edge_y, tip_y) = if top {
            (base.top(), tip.bottom())
        } else {
            (base.bottom(), tip.top())
        };
        let triangle = vec![
            Pos2::new(base.left(), edge_y),
            Pos2::new(base.right(), edge_y),
            Pos2::new(base.center().x, tip_y),
        ];
        let spot = u8::try_from(point).map_or(Spot::Bar, Spot::Point);
        let outline = if marks.targets.contains(&spot) {
            Stroke::new(3.0, TARGET_COLOR)
        } else {
            Stroke::NONE
        };
        painter.add(Shape::convex_polygon(
            triangle,
            POINT_COLORS[point % 2],
            outline,
        ));
        let Some((player, count)) = self.game.board().checkers(point) else {
            return;
        };
        for index in 0..count.min(STACK) {
            let label = if index == STACK - 1 && count > STACK {
                count.to_string()
            } else {
                String::new()
            };
            let center = Self::stack_position(layout, point, index);
            Self::paint_checker(painter, center, radius, player, &label);
        }
        let top_checker = Self::stack_position(layout, point, count.min(STACK) - 1);
        if self.selected == Some(spot) {
            painter.circle_stroke(top_checker, radius + 2.0, Stroke::new(3.0, SELECTED_COLOR));
        } else if marks.sources.contains(&spot) {
            let faint = SELECTED_COLOR.gamma_multiply(0.6);
            painter.circle_stroke(top_checker, radius + 1.0, Stroke::new(1.5, faint));
        }
    }

    /// Checkers on the bar, White's in the top half (it re-enters at the top right) and
    /// Black's in the bottom half, and borne-off checkers as slabs in the tray, White's at
    /// the bottom and Black's at the top.
    fn paint_bar_and_tray(&self, painter: &Painter, layout: &GridLayout, marks: &Marks) {
        let board = self.game.board();
        let cell = layout.cell_rect(0, 0).width();
        let tray = column_rect(layout, TRAY_COLUMN);
        for player in 0..2u8 {
            let count = board.bar(player);
            if count > 0 {
                let row = if player == 0 {
                    MIDDLE_ROW - 1
                } else {
                    MIDDLE_ROW + 1
                };
                let center = layout.cell_rect(BAR_COLUMN, row).center();
                Self::paint_checker(painter, center, cell * 0.45, player, &count.to_string());
                if player == self.game.to_move() && marks.sources.contains(&Spot::Bar) {
                    let width = if self.selected == Some(Spot::Bar) {
                        3.0
                    } else {
                        1.5
                    };
                    painter.circle_stroke(
                        center,
                        cell * 0.45 + 2.0,
                        Stroke::new(width, SELECTED_COLOR),
                    );
                }
            }
            let inner = tray.shrink(cell * 0.12);
            let slab = inner.height() / 2.0 / f32::from(CHECKERS + 1);
            for index in 0..board.off(player) {
                let offset = f32::from(index) * slab;
                let y = if player == 0 {
                    inner.bottom() - offset - slab
                } else {
                    inner.top() + offset
                };
                let rect = Rect::from_min_size(
                    Pos2::new(inner.left(), y),
                    vec2(inner.width(), slab * 0.85),
                );
                painter.rect(
                    rect,
                    1.0,
                    CHECKER_COLORS[usize::from(player)],
                    Stroke::new(1.0, Color32::from_gray(128)),
                    eframe::egui::StrokeKind::Inside,
                );
            }
        }
        if marks.targets.contains(&Spot::Off) {
            painter.rect_stroke(
                tray,
                0.0,
                Stroke::new(3.0, TARGET_COLOR),
                eframe::egui::StrokeKind::Inside,
            );
        }
    }

    /// The dice of the turn in the middle of the mover's half; used dice are faded.
    fn paint_dice(&self, painter: &Painter, layout: &GridLayout) {
        if self.game.phase() != Phase::Moving {
            return;
        }
        let dice = self.game.dice();
        let doubles = dice[0] == dice[1];
        let all: Vec<u8> = if doubles {
            vec![dice[0]; 4]
        } else {
            dice.to_vec()
        };
        let mut used: Vec<u8> = self.game.taken().iter().map(|step| step.die).collect();
        let first_column = if self.game.to_move() == 0 { 8 } else { 1 };
        for (index, &value) in all.iter().enumerate() {
            let was_used = used
                .iter()
                .position(|&die| die == value)
                .map(|i| used.remove(i));
            let rect = layout
                .cell_rect(first_column + index, MIDDLE_ROW)
                .shrink(layout.cell_rect(0, 0).width() * 0.1);
            let face = if was_used.is_some() {
                Color32::from_gray(140)
            } else {
                Color32::from_gray(245)
            };
            painter.rect_filled(rect, 4.0, face);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                value.to_string(),
                FontId::proportional(rect.height() * 0.7),
                Color32::from_gray(20),
            );
        }
    }

    fn outcome_text(&self, outcome: Outcome) -> String {
        let kind = match outcome.kind {
            WinKind::Single => "",
            WinKind::Gammon => " with a gammon",
            WinKind::Backgammon => " with a backgammon",
        };
        let points = if outcome.points == 1 {
            "point"
        } else {
            "points"
        };
        let verb = if self.local_side() == Some(outcome.winner) {
            "win"
        } else {
            "wins"
        };
        format!(
            "{} {verb}{kind}: {} {points}.",
            self.name(outcome.winner),
            outcome.points
        )
    }
}

impl Game for BackgammonGame {
    fn outcome(&self) -> Option<stats::Outcome> {
        let Phase::Over(result) = self.game.phase() else {
            return None;
        };
        let local = self.local_side()?;
        Some(if result.winner == local {
            stats::Outcome::Won
        } else {
            stats::Outcome::Lost
        })
    }

    fn opponent(&self) -> Option<Opponent> {
        Some(self.opponent)
    }

    fn new_game(&mut self) {
        let side = self
            .network
            .as_ref()
            .and_then(|network| network.lan.local_side());
        match (side, &mut self.network) {
            (Some(HOST), _) => self.deal(),
            // The guest asks the host for a new game and waits for its deal.
            (Some(_), Some(network)) => {
                network.lan.send(&Message::NewGame);
                network.dealt = false;
            }
            (Some(_) | None, _) => {
                self.opponent = self.opponent.after(self.outcome());
                self.restart(random_seed());
                self.run_computer_and_score();
            }
        }
    }

    fn can_undo(&self) -> bool {
        self.may_act() && self.game.can_undo_step()
    }

    fn undo(&mut self) {
        self.act(Action::Undo);
    }

    fn status(&self) -> Cow<'_, str> {
        let mover = self.game.to_move();
        let dice = self.game.dice();
        let waiting = self.network.as_ref().and_then(|network| {
            match (network.lan.local_side(), network.dealt) {
                (None, _) => Some("Host or join above to play over the network."),
                (Some(_), false) => Some("Waiting for the host to start the game..."),
                (Some(_), true) => None,
            }
        });
        if let Some(waiting) = waiting {
            return Cow::Borrowed(waiting);
        }
        let state = match self.game.phase() {
            Phase::Over(outcome) => self.outcome_text(outcome),
            Phase::DoubleOffered => format!(
                "{} doubles to {}. {}: accept or decline?",
                self.name(mover),
                self.game.cube() * 2,
                self.name(1 - mover)
            ),
            Phase::Rolling => format!("{} to roll.", self.name(mover)),
            Phase::Moving if self.game.turn_complete() => {
                let stuck = if self.game.taken().is_empty() {
                    "No legal move. "
                } else {
                    ""
                };
                format!("{stuck}{}: click Done to end the turn.", self.name(mover))
            }
            Phase::Moving => format!("{} to play {}-{}.", self.name(mover), dice[0], dice[1]),
        };
        let computer = self
            .computer_turn
            .filter(|_| self.against_computer())
            .map(|(dice, play)| {
                format!(
                    "The computer rolled {}-{} and played {}. ",
                    dice[0],
                    dice[1],
                    notation(COMPUTER, play.steps())
                )
            })
            .unwrap_or_default();
        let cube = if self.game.cube_enabled() {
            format!("    Cube {}", self.game.cube())
        } else {
            String::new()
        };
        let [white, black] = self.score;
        Cow::Owned(format!(
            "{computer}{state}{cube}    Score: White {white} : {black} Black"
        ))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(opponent) = opponent_picker(ui, self.opponent, true) {
            *self = Self::new(random_seed(), opponent, self.game.cube_enabled());
        }
        if let Some(network) = &mut self.network {
            network.lan.ui(ui, ["play White", "play Black"]);
            // Check for the other computer's messages even while nothing else happens.
            ui.ctx().request_repaint_after(lan::POLL_INTERVAL);
        }
        self.poll_network();
        if !self.computer_acts() {
            // The pause before the computer's turn starts once the person is done.
            self.pacer.hold(ui);
        } else if self.pacer.ready(ui, REPLY_SECONDS) {
            self.run_computer_and_score();
        }
        self.action_bar(ui);
        ui.separator();

        let layout = GridLayout::fit(ui.available_rect_before_wrap(), COLUMNS, ROWS, MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        if let Some(spot) = self
            .cursor
            .press(ui, &response, &layout.centers())
            .and_then(|press| Self::spot_at(&layout, press.pos))
        {
            self.click(spot);
        }
        self.paint(ui, &layout);
        let centers = layout.centers();
        let hint = self.shown_hint();
        self.cursor.paint(ui, &centers, layout.cell(), |index| {
            let Some(spot) = Self::spot_at(&layout, centers[index]) else {
                return String::new();
            };
            let board = self.game.board();
            let both = |count: fn(&Board, u8) -> u8| {
                format!("White {}, Black {}", count(board, 0), count(board, 1))
            };
            let what = match spot {
                Spot::Bar => format!("Bar: {}", both(Board::bar)),
                Spot::Off => format!("Borne off: {}", both(Board::off)),
                Spot::Point(point) => {
                    let checkers = board.checkers(usize::from(point)).map_or(
                        Cow::Borrowed("empty"),
                        |(owner, count)| {
                            Cow::Owned(format!("{count} {}", PLAYER_NAMES[usize::from(owner)]))
                        },
                    );
                    format!("Point {}: {checkers}", point_label(0, point))
                }
            };
            let picked = if self.selected == Some(spot) {
                ", picked up"
            } else {
                ""
            };
            let hinted = match hint {
                Some(step) if step.from == spot => ", hint: move from here",
                Some(step) if step.to == spot => ", hint: move here",
                Some(_) | None => "",
            };
            format!("{what}{picked}{hinted}")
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

    fn harness(opponent: Opponent, seed: u64) -> Harness<'static, BackgammonGame> {
        let mut harness = Harness::builder().with_size([800.0, 700.0]).build_ui_state(
            |ui, game: &mut BackgammonGame| game.ui(ui),
            BackgammonGame::new(seed, opponent, true),
        );
        harness.run_steps(2);
        harness
    }

    fn click_spot(harness: &mut Harness<'_, BackgammonGame>, spot: Spot) {
        let layout = harness.state().layout.expect("laid out");
        let pos = match spot {
            Spot::Bar => layout.cell_rect(BAR_COLUMN, MIDDLE_ROW - 1).center(),
            Spot::Off => layout.cell_rect(TRAY_COLUMN, ROWS - 1).center(),
            Spot::Point(point) => {
                let (column, top) = point_column(usize::from(point));
                layout
                    .cell_rect(column, if top { 0 } else { ROWS - 1 })
                    .center()
            }
        };
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn points_and_columns_map_both_ways() {
        for point in 0..24 {
            let (column, top) = point_column(point);
            let row = if top { 0 } else { ROWS - 1 };
            assert_eq!(point_at(column, row), Some(point));
        }
        assert_eq!(point_at(BAR_COLUMN, 0), None);
        assert_eq!(point_at(0, MIDDLE_ROW), None);
        assert_eq!(
            notation(
                1,
                &[Step {
                    from: Spot::Point(0),
                    to: Spot::Point(6),
                    die: 6
                }]
            ),
            "24/18"
        );
    }

    #[test]
    fn hint_marks_a_legal_step_until_the_game_changes() {
        let mut harness = harness(Opponent::Human, 3);

        harness.get_by_label("Hint").click();
        harness.run();

        let step = harness
            .state()
            .shown_hint()
            .expect("the opening roll has a step");
        assert!(harness.state().game.legal_steps().contains(&step));
        click_spot(&mut harness, step.from);
        click_spot(&mut harness, step.to);
        assert_eq!(harness.state().shown_hint(), None);
    }

    #[test]
    fn clicking_a_checker_then_a_target_makes_a_step() {
        // Two players, so neither side moves by itself.
        let mut harness = harness(Opponent::Human, 3);
        let step = harness.state().game.legal_steps()[0];

        click_spot(&mut harness, step.from);
        assert_eq!(harness.state().selected, Some(step.from));
        click_spot(&mut harness, step.to);

        assert_eq!(harness.state().game.taken(), [step]);
        assert!(harness.state().can_undo());
        harness.state_mut().undo();
        assert_eq!(harness.state().game.taken(), []);
    }

    #[test]
    fn the_computer_plays_its_turn_after_done() {
        let mut harness = harness(Opponent::Computer(Difficulty::Medium), 5);
        // Play the person's turn (the computer may have opened already).
        for _ in 0..4 {
            if harness.state().game.phase() == Phase::Rolling {
                harness.get_by_label("Roll").click();
                harness.run_steps(2);
            }
            let Some(step) = harness.state().game.legal_steps().first().copied() else {
                break;
            };
            click_spot(&mut harness, step.from);
            click_spot(&mut harness, step.to);
        }
        assert!(harness.state().game.turn_complete());

        harness.get_by_label("Done").click();
        harness.run_steps(2);

        let state = harness.state();
        assert_eq!(state.game.to_move(), 0, "the computer has played");
        assert!(state.status().starts_with("The computer rolled"));
    }

    #[test]
    fn declining_a_double_concedes_and_scores() {
        let mut game = BackgammonGame::new(1, Opponent::Human, true);
        // Finish the opening turn so the next player can double.
        while let Some(step) = game.game.legal_steps().first().copied() {
            game.game.step(step).expect("legal");
        }
        game.act(Action::Done);
        let doubler = game.game.to_move();

        game.act(Action::Double);
        game.act(Action::Answer(false));

        assert!(game.is_over());
        assert_eq!(game.score[usize::from(doubler)], 1);
        assert!(game.status().contains("wins: 1 point."));
    }

    #[test]
    fn actions_round_trip_through_their_codes() {
        let game = Backgammon::new(true, &mut StdRng::seed_from_u64(4));
        let steps = game.legal_steps();
        let actions = [
            Action::Roll,
            Action::Double,
            Action::Answer(false),
            Action::Answer(true),
            Action::Undo,
            Action::Done,
        ]
        .into_iter()
        .chain(steps.iter().copied().map(Action::Step));
        for action in actions {
            let code = action.encode(&game).expect("legal now");
            assert_eq!(Action::decode(code, &game), Some(action));
        }
        let past = STEPS + u32::try_from(steps.len()).expect("few steps");
        assert_eq!(Action::decode(past, &game), None);
    }

    /// Poll both computers until they agree on the game and have followed every message.
    fn settle(host: &mut BackgammonGame, guest: &mut BackgammonGame) {
        let start = std::time::Instant::now();
        let synced = |game: &BackgammonGame| game.network.as_ref().map(|n| (n.dealt, n.ply));
        loop {
            host.poll_network();
            guest.poll_network();
            if synced(host) == synced(guest) && synced(host).is_some_and(|(dealt, _)| dealt) {
                break;
            }
            assert!(start.elapsed().as_secs() < 5, "timed out");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(host.game, guest.game);
    }

    /// Roll if needed, take every step the dice allow, and end the turn.
    fn play_turn(game: &mut BackgammonGame) {
        game.act(Action::Roll);
        while let Some(step) = game.game.legal_steps().first().copied() {
            game.act(Action::Step(step));
        }
        game.act(Action::Done);
    }

    #[test]
    fn two_computers_play_the_same_game_over_the_network() {
        let (host_lan, guest_lan) = crate::lan::testing::connected_pair();
        // Different seeds: the guest must take the host's dice.
        let mut host = BackgammonGame::new(1, Opponent::Lan, false);
        let mut guest = BackgammonGame::new(2, Opponent::Lan, false);
        host.network = Some(Network {
            lan: host_lan,
            ..Network::default()
        });
        guest.network = Some(Network {
            lan: guest_lan,
            ..Network::default()
        });
        settle(&mut host, &mut guest);
        assert_eq!(guest.local_side(), Some(1));

        for _ in 0..4 {
            let host_moves = host.may_act();
            let (mover, waiter) = if host_moves {
                (&mut host, &mut guest)
            } else {
                (&mut guest, &mut host)
            };
            assert!(!waiter.may_act(), "only one side acts");
            play_turn(mover);
            settle(&mut host, &mut guest);
            assert_eq!(host.may_act(), !host_moves, "the turn passed");
        }

        // The guest asks for a new game; the host deals it.
        let before = host.network.as_ref().map(|n| n.ply);
        guest.new_game();
        assert!(guest.status().starts_with("Waiting for the host"));
        settle(&mut host, &mut guest);
        assert!(host.network.as_ref().map(|n| n.ply) > before);
        assert_eq!(host.game.taken(), []);
    }
}
