//! Dominoes table: the computer's tiles face down across the top, the line of play in the
//! middle with the latest events under it, and your tiles along the bottom.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Button, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use gameforge_core::dominoes::{
    COMPUTER, Dominoes, End, Event, GAME_TARGET, HandResult, Tile, YOU,
};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Seconds between the computer's actions, so you can follow them.
const COMPUTER_DELAY: f64 = 0.8;
/// Largest short side of a tile, in points.
const MAX_UNIT: f32 = 34.0;
/// Short side of the computer's tiles, which stand upright under its name.
const SEAT_UNIT: f32 = 20.0;
/// Height of the computer's name and score line.
const TITLE_HEIGHT: f32 = 22.0;
/// Space between tiles, as a share of the short side.
const GAP: f32 = 0.15;
/// Events shown under the line.
const LOG_LINES: u8 = 4;
/// Height of one line of commentary.
const LOG_LINE_HEIGHT: f32 = 20.0;
const TILE_FACE: Color32 = Color32::from_rgb(245, 240, 228);
const TILE_BACK: Color32 = Color32::from_rgb(40, 90, 70);
const PIP_COLOR: Color32 = Color32::from_rgb(30, 30, 34);
const PICKED: Color32 = Color32::from_rgb(66, 135, 245);

/// Pip positions on a half-tile's 3 x 3 grid, as (column, row), for 0 to 6.
const PIPS: [&[(u8, u8)]; 7] = [
    &[],
    &[(1, 1)],
    &[(0, 0), (2, 2)],
    &[(0, 0), (1, 1), (2, 2)],
    &[(0, 0), (2, 0), (0, 2), (2, 2)],
    &[(0, 0), (2, 0), (1, 1), (0, 2), (2, 2)],
    &[(0, 0), (0, 1), (0, 2), (2, 0), (2, 1), (2, 2)],
];

/// Who `player` is, starting a sentence.
const fn player_name(player: usize) -> &'static str {
    if player == YOU { "You" } else { "The computer" }
}

/// One line of commentary for `event`.
fn describe(event: &Event) -> String {
    match *event {
        Event::Played { player, tile, end } => {
            let side = match end {
                End::Left => "left",
                End::Right => "right",
            };
            format!("{} played {tile} on the {side}", player_name(player))
        }
        Event::Drew { player } => format!("{} drew from the boneyard", player_name(player)),
        Event::Passed { player } => format!("{} passed", player_name(player)),
        Event::HandOver(HandResult::Domino { winner, points }) => {
            let (go, score) = if winner == YOU {
                ("go", "score")
            } else {
                ("goes", "scores")
            };
            format!("{} {go} out and {score} {points}", player_name(winner))
        }
        Event::HandOver(HandResult::Blocked {
            winner: Some(winner),
            points,
        }) => format!(
            "Blocked: {} scores {points} for the lighter hand",
            if winner == YOU { "you" } else { "the computer" }
        ),
        Event::HandOver(HandResult::Blocked { winner: None, .. }) => {
            "Blocked with equal hands: nobody scores".to_owned()
        }
    }
}

/// Paint one tile in `rect`, its first number on the left (or top, when upright).
fn paint_tile(painter: &Painter, rect: Rect, numbers: Option<(u8, u8)>) {
    let rounding = rect.width().min(rect.height()) * 0.12;
    let Some((first, second)) = numbers else {
        painter.rect(
            rect,
            rounding,
            TILE_BACK,
            Stroke::new(1.0, PIP_COLOR),
            StrokeKind::Inside,
        );
        return;
    };
    painter.rect(
        rect,
        rounding,
        TILE_FACE,
        Stroke::new(1.0, PIP_COLOR),
        StrokeKind::Inside,
    );
    let upright = rect.height() > rect.width();
    let (half_one, half_two) = if upright {
        rect.split_top_bottom_at_fraction(0.5)
    } else {
        rect.split_left_right_at_fraction(0.5)
    };
    let divider = if upright {
        [half_one.left_bottom(), half_one.right_bottom()]
    } else {
        [half_one.right_top(), half_one.right_bottom()]
    };
    painter.line_segment(divider, Stroke::new(1.0, PIP_COLOR));
    for (half, number) in [(half_one, first), (half_two, second)] {
        let step = half.width().min(half.height()) * 0.27;
        for &(column, row) in PIPS[usize::from(number)] {
            let offset = vec2(f32::from(column) - 1.0, f32::from(row) - 1.0) * step;
            painter.circle_filled(half.center() + offset, step * 0.38, PIP_COLOR);
        }
    }
}

/// Where everything sits this frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct TableLayout {
    /// Each tile of the line, left to right.
    line: Vec<Rect>,
    /// Each tile of your hand, in order.
    hand: Vec<Rect>,
    /// Where the commentary starts.
    log: Pos2,
    /// Where your score is written, above your tiles.
    score: Pos2,
}

impl TableLayout {
    /// The rect of the tile at `end` of the line.
    fn end(&self, end: End) -> Option<Rect> {
        match end {
            End::Left => self.line.first().copied(),
            End::Right => self.line.last().copied(),
        }
    }

    /// The rects of tiles in `widths` (in short sides: 2 lying down, 1 upright), flowing
    /// left to right in rows across `area` with `unit` as the short side; `None` if they
    /// overflow it.
    fn flow(area: Rect, widths: &[f32], unit: f32) -> Option<Vec<Rect>> {
        let row_height = unit * (2.0 + GAP * 2.0);
        let mut rects = Vec::with_capacity(widths.len());
        let mut cursor = area.left_top();
        for &width in widths {
            let size = vec2(width * unit, unit * if width < 2.0 { 2.0 } else { 1.0 });
            if cursor.x + size.x > area.right() && cursor.x > area.left() {
                cursor = pos2(area.left(), cursor.y + row_height);
            }
            if cursor.y + row_height > area.bottom() + 0.5 {
                return None;
            }
            // Lying tiles sit in the middle of the row's height.
            let top = cursor.y + (row_height - size.y) / 2.0;
            rects.push(Rect::from_min_size(pos2(cursor.x, top), size));
            cursor.x += size.x + unit * GAP;
        }
        Some(rects)
    }

    fn new(area: Rect, game: &Dominoes, hand_size: usize) -> Self {
        let log_height = LOG_LINE_HEIGHT * f32::from(LOG_LINES);
        // Your hand: lying tiles in one row, as large as fit.
        // Exact: a hand holds at most 21 tiles.
        #[allow(clippy::cast_precision_loss)]
        let count = hand_size.max(1) as f32;
        let hand_unit = (area.width() / (count * (2.0 + GAP))).min(MAX_UNIT);
        let hand_top = area.bottom() - hand_unit * 1.1;
        let hand_left = area.center().x - (count * (2.0 + GAP) - GAP) * hand_unit / 2.0;
        let hand = (0..hand_size)
            .map(|index| {
                // Exact for the same reason.
                #[allow(clippy::cast_precision_loss)]
                let x = hand_left + index as f32 * (2.0 + GAP) * hand_unit;
                Rect::from_min_size(pos2(x, hand_top), vec2(hand_unit * 2.0, hand_unit))
            })
            .collect();
        // Room above your tiles for a raised tile, then your score, then the log.
        let score = pos2(area.left(), hand_top - hand_unit * 0.4 - TITLE_HEIGHT);
        let log = score - vec2(0.0, log_height + 4.0);
        // The line: the largest tiles whose rows fit between the computer's seat and the log.
        let line_area = Rect::from_min_max(
            pos2(
                area.left(),
                area.top() + TITLE_HEIGHT + SEAT_UNIT * 2.0 + 12.0,
            ),
            pos2(area.right(), log.y - 8.0),
        );
        let widths: Vec<f32> = game
            .line()
            .iter()
            .map(|placed| if placed.tile.is_double() { 1.0 } else { 2.0 })
            .collect();
        let line = std::iter::successors(Some(MAX_UNIT), |unit| Some(unit * 0.9))
            .take_while(|&unit| unit >= 6.0)
            .find_map(|unit| Self::flow(line_area, &widths, unit))
            .unwrap_or_default();
        Self {
            line,
            hand,
            log,
            score,
        }
    }
}

/// The dominoes game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct DominoesGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: Dominoes,
    /// A tile that fits both ends, waiting for you to pick one.
    picked: Option<Tile>,
    pacer: Pacer,
    layout: Option<TableLayout>,
    /// Whether Hint was pressed this turn. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl DominoesGame {
    /// Start a game whose shuffles come from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Dominoes::new(seed),
            picked: None,
            pacer: Pacer::default(),
            layout: None,
            hinting: false,
        }
    }

    fn your_turn(&self) -> bool {
        self.game.result().is_none() && self.game.current() == YOU
    }

    /// Whether `tile` in your hand stands raised: playable on your turn.
    fn raised(&self, tile: Tile) -> bool {
        self.your_turn() && !self.game.fits(tile).is_empty()
    }

    fn play(&mut self, tile: Tile, end: End) {
        if on_ok(self.game.play(tile, end), Cue::Piece).is_ok() {
            self.picked = None;
            self.hinting = false;
        }
    }

    /// A click on `tile` in your hand: play it where it fits, or pick it up when it fits
    /// both ends.
    fn press_tile(&mut self, tile: Tile) {
        if !self.your_turn() {
            return;
        }
        match self.game.fits(tile)[..] {
            [end] => self.play(tile, end),
            [_, _] => {
                self.picked = (self.picked != Some(tile)).then_some(tile);
            }
            _ => {}
        }
    }

    /// A click on an end tile of the line: lay the picked tile there.
    fn press_end(&mut self, end: End) {
        if let Some(tile) = self.picked
            && self.game.fits(tile).contains(&end)
        {
            self.play(tile, end);
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let stuck = self.your_turn() && !self.game.can_play(YOU);
            let boneyard = self.game.boneyard();
            let draw = ui.add_enabled(stuck && boneyard > 0, Button::new("Draw"));
            if draw
                .on_hover_text("Take a tile from the boneyard when none of yours matches")
                .clicked()
            {
                let _ = on_ok(self.game.draw(), Cue::Piece);
            }
            let pass = ui.add_enabled(stuck && boneyard == 0, Button::new("Pass"));
            if pass
                .on_hover_text("Pass when nothing matches and the boneyard is empty")
                .clicked()
            {
                let _ = self.game.pass();
            }
            let tip = "Show what the computer would play in your place";
            if hint_button(ui, self.your_turn() && !self.hinting, tip) {
                self.hinting = true;
            }
            let more = self.game.result().is_some() && self.game.winner().is_none();
            if more && ui.button("Next hand").clicked() {
                let _ = self.game.next_hand();
                self.picked = None;
                self.hinting = false;
            }
            ui.label(format!("Boneyard: {boneyard}"));
        });
        ui.separator();
    }

    fn run_computer(&mut self, ui: &Ui) {
        let computer_acts = self.game.result().is_none() && self.game.current() == COMPUTER;
        if !computer_acts {
            self.pacer.hold(ui);
        } else if self.pacer.ready(ui, COMPUTER_DELAY) {
            // The computer only takes legal actions on its own turn.
            let _ = on_ok(self.game.computer_turn(), Cue::Piece);
        }
    }

    fn paint(&self, ui: &Ui, area: Rect, layout: &TableLayout) {
        let painter = ui.painter();
        let text = ui.visuals().text_color();
        let font = FontId::proportional(16.0);
        let [you, computer] = self.game.scores();
        let reveal = self.game.result().is_some();
        // The computer's seat: its tiles, face down until the hand is over.
        painter.text(
            area.left_top(),
            Align2::LEFT_TOP,
            format!("The computer    Score: {computer} of {GAME_TARGET}"),
            font.clone(),
            text,
        );
        for (index, &tile) in (0u8..).zip(self.game.hand(COMPUTER)) {
            let x = area.left() + f32::from(index) * SEAT_UNIT * (1.0 + GAP);
            let rect = Rect::from_min_size(
                pos2(x, area.top() + TITLE_HEIGHT),
                vec2(SEAT_UNIT, SEAT_UNIT * 2.0),
            );
            paint_tile(painter, rect, reveal.then_some((tile.high(), tile.low())));
        }
        for (placed, &rect) in self.game.line().iter().zip(&layout.line) {
            paint_tile(painter, rect, Some((placed.left, placed.right)));
        }
        if let Some(tile) = self.picked {
            let ring = Stroke::new(3.0, PICKED);
            for end in self.game.fits(tile) {
                if let Some(rect) = layout.end(end) {
                    painter.rect_stroke(rect.expand(3.0), 4.0, ring, StrokeKind::Outside);
                }
            }
        }
        for (row, line) in (0u8..).zip(self.game.events().iter().rev().take(usize::from(LOG_LINES)))
        {
            let fade = 1.0 - f32::from(row) * 0.2;
            painter.text(
                layout.log + vec2(0.0, f32::from(row) * LOG_LINE_HEIGHT),
                Align2::LEFT_TOP,
                describe(line),
                font.clone(),
                text.gamma_multiply(fade),
            );
        }
        let hint = self.hinting.then(|| self.game.suggested_play()).flatten();
        for (&tile, &rect) in self.game.hand(YOU).iter().zip(&layout.hand) {
            let shown = self.shown_rect(tile, rect);
            paint_tile(painter, shown, Some((tile.high(), tile.low())));
            if self.picked == Some(tile) {
                painter.rect_stroke(
                    shown.expand(3.0),
                    4.0,
                    Stroke::new(3.0, PICKED),
                    StrokeKind::Outside,
                );
            }
            if hint.is_some_and(|(hinted, _)| hinted == tile) {
                paint_hint(painter, shown.expand(4.0));
            }
        }
        painter.text(
            layout.score,
            Align2::LEFT_TOP,
            format!("Your score: {you} of {GAME_TARGET}"),
            font,
            text,
        );
    }

    /// A hand tile's rect, lifted when it is playable.
    fn shown_rect(&self, tile: Tile, rect: Rect) -> Rect {
        if self.raised(tile) {
            rect.translate(vec2(0.0, -rect.height() * 0.35))
        } else {
            rect
        }
    }

    /// What a screen reader says for keyboard target `index`: the two ends, then your
    /// tiles.
    fn describe_target(&self, index: usize) -> String {
        let ends = self.game.ends();
        match index {
            0 => ends.map_or_else(
                || "The line is empty".to_owned(),
                |(left, _)| format!("Left end: {left}"),
            ),
            1 => ends.map_or_else(
                || "The line is empty".to_owned(),
                |(_, right)| format!("Right end: {right}"),
            ),
            _ => self
                .game
                .hand(YOU)
                .get(index - 2)
                .map_or_else(String::new, |&tile| {
                    let state = if self.picked == Some(tile) {
                        ", picked: choose an end"
                    } else if self.raised(tile) {
                        ", playable"
                    } else {
                        ""
                    };
                    format!("Your {tile}{state}")
                }),
        }
    }
}

impl Game for DominoesGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.winner().map(|winner| {
            if winner == YOU {
                Outcome::Won
            } else {
                Outcome::Lost
            }
        })
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        let [you, computer] = self.game.scores();
        if let Some(winner) = self.game.winner() {
            let verb = if winner == YOU { "win" } else { "wins" };
            return Cow::Owned(format!(
                "{} {verb} the game, {you} to {computer}. Press New game to play again.",
                player_name(winner)
            ));
        }
        if self.game.result().is_some() {
            return Cow::Borrowed("The hand is over: press Next hand");
        }
        if !self.your_turn() {
            return Cow::Borrowed("The computer is playing...");
        }
        Cow::Borrowed(if self.picked.is_some() {
            "That tile fits both ends: click the end to lay it on"
        } else if self.game.can_play(YOU) {
            "Your turn: play a raised tile"
        } else if self.game.boneyard() > 0 {
            "No tile matches: press Draw"
        } else {
            "No tile matches and the boneyard is empty: press Pass"
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area, &self.game, self.game.hand(YOU).len());
        let response = ui.allocate_rect(area, Sense::click());
        let ends = [End::Left, End::Right].map(|end| layout.end(end));
        let targets: Vec<Pos2> = ends
            .iter()
            .map(|rect| rect.map_or(area.center(), |rect| rect.center()))
            .chain(
                self.game
                    .hand(YOU)
                    .iter()
                    .zip(&layout.hand)
                    .map(|(&tile, &rect)| self.shown_rect(tile, rect).center()),
            )
            .collect();
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            let tile = self
                .game
                .hand(YOU)
                .iter()
                .zip(&layout.hand)
                .find(|&(&tile, &rect)| self.shown_rect(tile, rect).contains(press.pos))
                .map(|(&tile, _)| tile);
            let end = [End::Left, End::Right]
                .into_iter()
                .zip(ends)
                .find(|(_, rect)| rect.is_some_and(|rect| rect.expand(3.0).contains(press.pos)))
                .map(|(end, _)| end);
            match (tile, end) {
                (Some(tile), _) => self.press_tile(tile),
                (None, Some(end)) => self.press_end(end),
                (None, None) => {}
            }
        }
        self.run_computer(ui);
        self.paint(ui, area, &layout);
        self.cursor
            .paint(ui, &targets, MAX_UNIT, |index| self.describe_target(index));
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    fn harness(game: DominoesGame) -> Harness<'static, DominoesGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 700.0])
            .build_ui_state(|ui, game: &mut DominoesGame| game.ui(ui), game);
        harness.run_steps(2);
        harness
    }

    fn click(harness: &mut Harness<'_, DominoesGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    fn hand_tile(harness: &Harness<'_, DominoesGame>, index: usize) -> Pos2 {
        let state = harness.state();
        let rect = state.layout.as_ref().expect("laid out").hand[index];
        state.shown_rect(state.game.hand(YOU)[index], rect).center()
    }

    #[test]
    fn leading_plays_the_clicked_tile_and_the_computer_answers() {
        let mut harness = harness(DominoesGame::new(3));
        let first = harness.state().game.hand(YOU)[0];

        let pos = hand_tile(&harness, 0);
        click(&mut harness, pos);

        assert_eq!(harness.state().game.line()[0].tile, first);
        assert_eq!(harness.state().game.current(), COMPUTER);
        for _ in 0..200 {
            harness.step();
            std::thread::sleep(std::time::Duration::from_millis(5));
            if harness.state().game.current() == YOU || harness.state().game.result().is_some() {
                break;
            }
        }
        let events = harness.state().game.events();
        assert!(events.len() >= 2, "the computer acted: {events:?}");
    }

    #[test]
    fn a_tile_that_fits_both_ends_waits_for_an_end() {
        // Find a deal where, after your lead and the computer's reply, some tile of yours
        // fits both ends; then lay it on the right.
        let mut game = DominoesGame::new(0);
        let mut seed = 0;
        let both = loop {
            let mut trial = Dominoes::new(seed);
            let lead = trial.hand(YOU)[0];
            trial.play(lead, End::Left).expect("lead");
            while trial.current() == COMPUTER && trial.result().is_none() {
                trial.computer_turn().expect("computer acts");
            }
            let fits_both = trial
                .hand(YOU)
                .iter()
                .copied()
                .find(|&tile| trial.fits(tile).len() == 2);
            if let (Some(tile), None) = (fits_both, trial.result()) {
                game.game = trial;
                break tile;
            }
            seed += 1;
        };
        let mut harness = harness(game);
        let index = harness
            .state()
            .game
            .hand(YOU)
            .iter()
            .position(|&tile| tile == both)
            .expect("held");

        let pos = hand_tile(&harness, index);
        click(&mut harness, pos);
        assert_eq!(harness.state().picked, Some(both));
        assert_eq!(
            harness.state().status(),
            "That tile fits both ends: click the end to lay it on"
        );
        let right = harness
            .state()
            .layout
            .as_ref()
            .and_then(|layout| layout.line.last().copied())
            .expect("a line");
        click(&mut harness, right.center());

        let line = harness.state().game.line();
        assert_eq!(line.back().map(|placed| placed.tile), Some(both));
        assert_eq!(harness.state().picked, None);
    }

    #[test]
    fn long_lines_wrap_into_rows_that_fit() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(300.0, 400.0));
        let widths = [2.0; 20];

        let rects = TableLayout::flow(area, &widths, 20.0).expect("fits at this size");

        assert!(rects.iter().all(|rect| area.contains_rect(*rect)));
        assert!(rects[19].top() > rects[0].top(), "the line wrapped");
        assert_eq!(TableLayout::flow(area, &widths, 60.0), None);
    }

    #[test]
    fn commentary_reads_naturally() {
        let played = Event::Played {
            player: COMPUTER,
            tile: Tile::new(6, 4),
            end: End::Right,
        };
        assert_eq!(describe(&played), "The computer played 6-4 on the right");
        let out = Event::HandOver(HandResult::Domino {
            winner: YOU,
            points: 12,
        });
        assert_eq!(describe(&out), "You go out and score 12");
    }
}
