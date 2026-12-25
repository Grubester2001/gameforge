//! Cribbage table: the computer's seat across the top, the starter, the cards of the
//! current count and a running commentary in the middle, and your hand along the bottom.

use std::borrow::Cow;

use eframe::egui::{Align2, Button, Pos2, Sense, Ui, vec2};
use gameforge_core::cards::{Card, Rank};
use gameforge_core::cribbage::{
    COMPUTER, Counted, Cribbage, Event, GAME_TARGET, Phase, Points, YOU,
};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::{paint_card_back, paint_card_face};
use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::seat_table::{Holding, SeatLayout, hand_spots};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Seconds between the computer's cards, so you can follow the count.
const COMPUTER_DELAY: f64 = 0.9;

/// Who `player` is, starting a sentence.
const fn player_name(player: usize) -> &'static str {
    if player == YOU { "You" } else { "The computer" }
}

/// The name of one reason for points.
const fn reason_name(points: Points) -> &'static str {
    match points {
        Points::Fifteen => "fifteen",
        Points::ThirtyOne => "thirty-one",
        Points::Pairs(2) => "pair",
        Points::Pairs(3) => "three of a kind",
        Points::Pairs(_) => "four of a kind",
        Points::Run(_) => "run",
        Points::Flush(_) => "flush",
        Points::Nob => "Jack of the starter's suit",
        Points::Go => "last card",
        Points::StarterJack => "Jack turned",
    }
}

/// `points` in words, grouping repeats, such as "fifteen 4, pair 2".
fn describe_points(points: &[Points]) -> String {
    let mut groups: Vec<(&str, u32)> = Vec::new();
    for &reason in points {
        let name = reason_name(reason);
        match groups.iter_mut().find(|(seen, _)| *seen == name) {
            Some((_, sum)) => *sum += reason.value(),
            None => groups.push((name, reason.value())),
        }
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(name, sum)| format!("{name} {sum}"))
        .collect();
    parts.join(", ")
}

/// One line of commentary for `event`.
fn describe(event: &Event) -> String {
    match event {
        Event::Starter(card) => {
            let jack = if card.rank() == Rank::Jack {
                ": 2 for the dealer"
            } else {
                ""
            };
            format!("The starter is the {card}{jack}")
        }
        Event::Played {
            player,
            card,
            count,
            points,
        } => {
            let scored = if points.is_empty() {
                String::new()
            } else {
                let total: u32 = points.iter().map(|reason| reason.value()).sum();
                format!(", scoring {total} ({})", describe_points(points))
            };
            let verb = if *player == YOU { "lay" } else { "lays" };
            format!(
                "{} {verb} the {card}: {count}{scored}",
                player_name(*player)
            )
        }
        Event::Go { player: YOU } => "You cannot lay a card: go".to_owned(),
        Event::Go { .. } => "The computer cannot lay a card: go".to_owned(),
        Event::Reset {
            player,
            point: true,
        } => {
            let verb = if *player == YOU { "score" } else { "scores" };
            format!("{} {verb} 1 for the last card", player_name(*player))
        }
        Event::Reset { point: false, .. } => "The count starts again from 0".to_owned(),
    }
}

/// One counted hand or crib in words, such as "Your hand: 8 (fifteen 6, pair 2)".
fn describe_counted(counted: &Counted) -> String {
    let whose = match (counted.player, counted.crib) {
        (YOU, false) => "Your hand",
        (YOU, true) => "Your crib",
        (_, false) => "The computer's hand",
        (_, true) => "The computer's crib",
    };
    let cards: Vec<String> = counted.cards.iter().map(ToString::to_string).collect();
    let reasons = if counted.points.is_empty() {
        String::new()
    } else {
        format!(" ({})", describe_points(&counted.points))
    };
    format!(
        "{whose} scores {}{reasons}: {}",
        counted.total(),
        cards.join(", ")
    )
}

/// The Cribbage game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct CribbageGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: Cribbage,
    /// The cards picked to lay away, at most two, oldest first.
    picked: Vec<Card>,
    pacer: Pacer,
    layout: Option<SeatLayout>,
    /// Whether Hint was pressed this turn. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl CribbageGame {
    /// Start a game whose shuffles come from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Cribbage::new(seed),
            picked: Vec::new(),
            pacer: Pacer::default(),
            layout: None,
            hinting: false,
        }
    }

    fn over(&self) -> bool {
        self.game.winner().is_some()
    }

    /// Whether you have something to do: lay away, or lay a card in the play.
    fn your_turn(&self) -> bool {
        !self.over()
            && match self.game.phase() {
                Phase::Discard => true,
                Phase::Play => self.game.current() == YOU,
                Phase::Show => false,
            }
    }

    /// The cards shown in your hand: all six while laying away, the ones still to lay in
    /// the play, and the four kept in the show.
    fn shown(&self) -> &[Card] {
        match self.game.phase() {
            Phase::Discard | Phase::Show => self.game.hand(YOU),
            Phase::Play => self.game.unplayed(YOU),
        }
    }

    /// The cards the computer would pick in your place, once Hint is pressed.
    fn hint(&self) -> Vec<Card> {
        if !self.hinting || !self.your_turn() {
            return Vec::new();
        }
        match self.game.phase() {
            Phase::Discard => self.game.suggested_discard().map(Vec::from),
            Phase::Play => self.game.suggested_play().map(|card| vec![card]),
            Phase::Show => None,
        }
        .unwrap_or_default()
    }

    /// Whether `card` in your hand stands raised: picked while laying away, playable on
    /// your turn in the play.
    fn raised(&self, card: Card) -> bool {
        match self.game.phase() {
            Phase::Discard => self.picked.contains(&card),
            Phase::Play => self.your_turn() && self.game.can_play(card),
            Phase::Show => false,
        }
    }

    fn lay_away(&mut self) {
        if let [first, second] = self.picked[..] {
            let _ = on_ok(self.game.discard(first, second), Cue::Card);
            self.picked.clear();
            self.hinting = false;
        }
    }

    fn press_card(&mut self, card: Card) {
        if !self.your_turn() {
            return;
        }
        match self.game.phase() {
            Phase::Discard => {
                if let Some(index) = self.picked.iter().position(|&held| held == card) {
                    self.picked.remove(index);
                } else {
                    if self.picked.len() == 2 {
                        self.picked.remove(0);
                    }
                    self.picked.push(card);
                }
            }
            Phase::Play => {
                if on_ok(self.game.play(card), Cue::Card).is_ok() {
                    self.hinting = false;
                }
            }
            Phase::Show => {}
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.game.phase() == Phase::Discard {
                let lay = ui.add_enabled(
                    self.picked.len() == 2 && !self.over(),
                    Button::new("Lay away"),
                );
                if lay
                    .on_hover_text("Put the two raised cards into the crib")
                    .clicked()
                {
                    self.lay_away();
                }
            }
            let tip = "Show what the computer would pick in your place";
            if hint_button(ui, self.your_turn() && !self.hinting, tip) {
                self.hinting = true;
            }
            let more = self.game.phase() == Phase::Show && !self.over();
            if more && ui.button("Next hand").clicked() {
                self.game.next_hand();
                self.hinting = false;
            }
        });
        ui.separator();
    }

    fn run_computer(&mut self, ui: &Ui) {
        let computer_lays =
            self.game.phase() == Phase::Play && self.game.current() == COMPUTER && !self.over();
        if !computer_lays {
            self.pacer.hold(ui);
        } else if self.pacer.ready(ui, COMPUTER_DELAY) {
            // The computer lays only cards that fit.
            let _ = on_ok(self.game.computer_play(), Cue::Card);
        }
    }

    fn paint(&self, ui: &Ui, layout: &SeatLayout) {
        let [your_score, computer_score] = self.game.scores();
        let dealer = |player| {
            if self.game.dealer() == player {
                "    Dealer"
            } else {
                ""
            }
        };
        let holding = match self.game.phase() {
            Phase::Discard => Holding::FaceDown(self.game.hand(COMPUTER).len()),
            Phase::Play => Holding::FaceDown(self.game.unplayed(COMPUTER).len()),
            Phase::Show => Holding::FaceUp(self.game.hand(COMPUTER)),
        };
        let title = format!(
            "The computer    Score: {computer_score} of {GAME_TARGET}{}",
            dealer(COMPUTER)
        );
        let active = self.game.phase() == Phase::Play && self.game.current() == COMPUTER;
        layout.paint_seat(ui, 1, &title, holding, active);

        let painter = ui.painter();
        let caption = |rect: eframe::egui::Rect, text: &str| {
            painter.text(
                rect.center_bottom() + vec2(0.0, 4.0),
                Align2::CENTER_TOP,
                text,
                layout.font(),
                ui.visuals().text_color(),
            );
        };
        match self.game.starter() {
            Some(card) => paint_card_face(painter, layout.stock, card),
            None => paint_card_back(painter, layout.stock),
        }
        caption(layout.stock, "Starter");
        if let Some(&card) = self.game.series().last() {
            paint_card_face(painter, layout.pile, card);
        }
        if self.game.phase() == Phase::Play {
            caption(layout.pile, &format!("Count: {}", self.game.count()));
        }

        let show = self.game.show().iter().rev().map(describe_counted);
        let events = self.game.events().iter().rev().map(describe);
        layout.paint_log(ui, show.chain(events));

        let shown = self.shown();
        let caption = format!("Your score: {your_score} of {GAME_TARGET}{}", dealer(YOU));
        layout.paint_hand(ui, shown, |card| self.raised(card), &caption);
        for card in self.hint() {
            if let Some(rect) = shown
                .iter()
                .position(|&held| held == card)
                .and_then(|index| layout.hand_card_rect(shown.len(), index, self.raised(card)))
            {
                paint_hint(ui.painter(), rect);
            }
        }
    }

    /// What a screen reader says for keyboard target `index`: the starter, the count,
    /// then your cards as shown.
    fn describe_target(&self, index: usize) -> String {
        match index {
            0 => self.game.starter().map_or_else(
                || "Starter: not turned yet".to_owned(),
                |card| format!("Starter: {card}"),
            ),
            1 => {
                let last = self.game.series().last().map_or(Cow::Borrowed(""), |card| {
                    Cow::Owned(format!(", last card {card}"))
                });
                format!("Count: {}{last}", self.game.count())
            }
            _ => {
                // The spots were laid out before this frame's action, so one may be gone.
                let Some(&card) = self.shown().get(index - 2) else {
                    return String::new();
                };
                let state = match self.game.phase() {
                    Phase::Discard if self.picked.contains(&card) => ", picked",
                    Phase::Play if self.raised(card) => ", playable",
                    Phase::Discard | Phase::Play | Phase::Show => "",
                };
                format!("Your {card}{state}")
            }
        }
    }
}

impl Game for CribbageGame {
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
        match self.game.phase() {
            Phase::Discard => {
                let whose = if self.game.dealer() == YOU {
                    "your"
                } else {
                    "the computer's"
                };
                Cow::Owned(format!(
                    "Pick two cards to lay away into {whose} crib, then press Lay away"
                ))
            }
            Phase::Play if self.game.current() == YOU => Cow::Owned(format!(
                "Your turn: lay a raised card. The count is {}",
                self.game.count()
            )),
            Phase::Play => Cow::Borrowed("The computer is laying a card..."),
            Phase::Show => Cow::Borrowed("The hands are counted: press Next hand"),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = SeatLayout::new(area, 2);
        let response = ui.allocate_rect(area, Sense::click());
        let targets: Vec<Pos2> = [layout.stock.center(), layout.pile.center()]
            .into_iter()
            .chain(hand_spots(layout.hand, layout.card, self.shown().len()))
            .collect();
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            let shown = self.shown();
            let card = layout
                .hand_card_at(shown.len(), press.pos)
                .and_then(|index| shown.get(index).copied());
            if let Some(card) = card {
                self.press_card(card);
            }
        }
        self.run_computer(ui);
        self.paint(ui, &layout);
        self.cursor
            .paint(ui, &targets, layout.card.x * 0.5, |index| {
                self.describe_target(index)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::cards::Suit;

    use super::*;

    fn harness(game: CribbageGame) -> Harness<'static, CribbageGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 700.0])
            .build_ui_state(|ui, game: &mut CribbageGame| game.ui(ui), game);
        harness.run();
        harness
    }

    fn click(harness: &mut Harness<'_, CribbageGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    fn card_center(harness: &Harness<'_, CribbageGame>, index: usize) -> Pos2 {
        let state = harness.state();
        let layout = state.layout.as_ref().expect("laid out");
        let shown = state.shown();
        layout
            .hand_card_rect(shown.len(), index, state.raised(shown[index]))
            .expect("a card")
            .center()
    }

    #[test]
    fn picking_two_cards_and_laying_them_away_starts_the_play() {
        let mut harness = harness(CribbageGame::new(2));

        let first = card_center(&harness, 0);
        click(&mut harness, first);
        let second = card_center(&harness, 1);
        click(&mut harness, second);
        assert_eq!(harness.state().picked.len(), 2);
        harness.get_by_label("Lay away").click();
        harness.run();

        let state = harness.state();
        assert_eq!(state.game.phase(), Phase::Play);
        assert_eq!(state.game.crib().len(), 4);
        harness.get_by_label_contains("Starter: ");
    }

    #[test]
    fn hint_marks_the_computers_discard() {
        let mut harness = harness(CribbageGame::new(5));

        harness.get_by_label("Hint").click();
        harness.run();

        let state = harness.state();
        assert_eq!(state.hint().len(), 2);
        assert_eq!(
            state.hint(),
            state
                .game
                .suggested_discard()
                .map(Vec::from)
                .unwrap_or_default()
        );
    }

    #[test]
    fn the_computer_lays_its_card_in_turn() {
        // With the computer dealing first, you lay first; lay something, then wait.
        let mut game = CribbageGame::new(3);
        let [first, second] = game.game.suggested_discard().expect("six cards");
        game.game.discard(first, second).expect("legal");
        let card = game.game.suggested_play().expect("a card");
        game.press_card(card);
        let mut harness = harness(game);

        for _ in 0..10 {
            harness.step();
            std::thread::sleep(std::time::Duration::from_millis(200));
            if harness.state().game.current() == YOU {
                break;
            }
        }
        let laid = harness
            .state()
            .game
            .events()
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    Event::Played {
                        player: COMPUTER,
                        ..
                    }
                )
            })
            .count();
        assert!(laid >= 1, "the computer laid a card");
    }

    #[test]
    fn commentary_reads_naturally() {
        let event = Event::Played {
            player: YOU,
            card: Card::new(Rank::Five, Suit::Clubs),
            count: 15,
            points: vec![Points::Fifteen, Points::Pairs(2)],
        };
        assert_eq!(
            describe(&event),
            "You lay the 5 of clubs: 15, scoring 4 (fifteen 2, pair 2)"
        );
        assert_eq!(
            describe_points(&[Points::Fifteen, Points::Fifteen, Points::Run(3)]),
            "fifteen 4, run 3"
        );
    }
}
