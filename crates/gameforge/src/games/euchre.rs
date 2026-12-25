//! Euchre table: your partner across, the opponents to your left and right, the turned card
//! or the trick in the middle, your hand along the bottom, and the calling buttons above.

use std::borrow::Cow;

use eframe::egui::{Align2, Button, FontId, Pos2, Rect, Response, Sense, Ui, vec2};
use gameforge_core::cards::{Card, Suit};
use gameforge_core::euchre::{Call, Euchre, GAME_TARGET, Phase, PlayError};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::{paint_card_back, paint_card_face};
use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::seat_table::{
    Holding, hand_card_at, hand_card_rect, hand_spots, paint_hand, paint_seat_panel,
};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;
use crate::trick_table::{
    TrickLayout, computer_delay, partnership_seat_name as seat_name, team_result,
};

/// The name of `team` at the start of a sentence: 0 is yours.
const fn team_name(team: usize) -> &'static str {
    if team == 0 {
        "Your team"
    } else {
        "The other team"
    }
}

/// The Euchre game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct EuchreGame {
    /// The keyboard highlight on your hand.
    cursor: KeyCursor,
    game: Euchre,
    /// Whether the Go alone box is ticked for your call.
    alone: bool,
    /// Why your last action was refused, until the next one.
    #[serde(skip)]
    refusal: Option<PlayError>,
    pacer: Pacer,
    layout: Option<TrickLayout>,
    /// Whether Hint was pressed for this decision. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl EuchreGame {
    /// Start a game shuffled from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Euchre::new(seed),
            alone: false,
            refusal: None,
            pacer: Pacer::default(),
            layout: None,
            hinting: false,
        }
    }

    /// Whether the game waits for you to call, discard or play.
    fn your_turn(&self) -> bool {
        self.game.current() == 0
            && matches!(
                self.game.phase(),
                Phase::OrderingUp | Phase::Naming | Phase::Discarding | Phase::Playing
            )
    }

    /// The call Hint suggests once pressed while you are calling.
    fn hinted_call(&self) -> Option<Call> {
        self.hinting.then(|| self.game.computer_call()).flatten()
    }

    /// The card Hint frames in your hand once pressed: the discard or the card to play.
    fn hinted_card(&self) -> Option<Card> {
        if !self.hinting || !self.your_turn() {
            return None;
        }
        self.game
            .computer_discard()
            .or_else(|| self.game.computer_card())
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            match self.game.phase() {
                Phase::OrderingUp | Phase::Naming if self.game.current() == 0 => {
                    self.call_buttons(ui);
                }
                Phase::HandOver => {
                    if ui.button("Next hand").clicked() {
                        // The button only shows between hands, when this succeeds.
                        let _ = self.game.next_hand();
                    }
                }
                Phase::OrderingUp
                | Phase::Naming
                | Phase::Discarding
                | Phase::Playing
                | Phase::GameOver => {}
            }
            let tip = "Show the call or card the computer would choose for you";
            if hint_button(ui, self.your_turn() && !self.hinting, tip) {
                self.hinting = true;
            }
            let [ours, theirs] = self.game.scores();
            let [our_tricks, their_tricks] = self.game.tricks_won();
            ui.label(format!(
                "Your team {ours} (tricks {our_tricks})   Theirs {theirs} (tricks \
                 {their_tricks})   Game to {GAME_TARGET}"
            ));
            if let (Some(trump), Some(maker)) = (self.game.trump(), self.game.maker()) {
                let alone = if self.game.alone() { ", alone" } else { "" };
                ui.label(format!(
                    "Trump: {}, called by {}{alone}",
                    trump.title(),
                    seat_name(maker)
                ));
            }
        });
        ui.separator();
    }

    /// The buttons for your call: order up (or pick up) and Pass in the first round, the
    /// other three suits and Pass in the second, and the Go alone box. Hint frames the
    /// computer's choice.
    fn call_buttons(&mut self, ui: &mut Ui) {
        let hinted = self.hinted_call();
        let upcard = self.game.upcard().suit();
        let dealer = self.game.dealer() == 0;
        let mut chosen = None;
        let mut offer = |ui: &mut Ui, response: Response, call: Call| {
            let framed = match (hinted, call) {
                (Some(Call::Trump { suit, .. }), Call::Trump { suit: offered, .. }) => {
                    suit == offered
                }
                (Some(Call::Pass), Call::Pass) => true,
                _ => false,
            };
            if framed {
                paint_hint(ui.painter(), response.rect);
            }
            if response.clicked() {
                chosen = Some(call);
            }
        };
        let trump = |suit: Suit| Call::Trump { suit, alone: false };
        if self.game.phase() == Phase::OrderingUp {
            let verb = if dealer { "Pick up" } else { "Order up" };
            let response = ui.button(format!("{verb} ({})", upcard.title()));
            offer(ui, response, trump(upcard));
        } else {
            for suit in Suit::ALL.into_iter().filter(|&suit| suit != upcard) {
                let response = ui.button(suit.title());
                offer(ui, response, trump(suit));
            }
        }
        let stuck = dealer && self.game.phase() == Phase::Naming;
        let response = ui.add_enabled(!stuck, Button::new("Pass"));
        offer(ui, response, Call::Pass);
        let response = ui.checkbox(&mut self.alone, "Go alone");
        if matches!(hinted, Some(Call::Trump { alone: true, .. })) {
            paint_hint(ui.painter(), response.rect);
        }
        if let Some(call) = chosen {
            let call = match call {
                Call::Trump { suit, .. } => Call::Trump {
                    suit,
                    alone: self.alone,
                },
                Call::Pass => Call::Pass,
            };
            self.refusal = self.game.call(call).err();
            self.hinting = false;
        }
    }

    fn handle_click(&mut self, layout: &TrickLayout, pos: Pos2) {
        if self.game.current() != 0 {
            return;
        }
        let hand = self.game.hand(0);
        let Some(index) = hand_card_at(layout.hand, layout.card, hand.len(), pos) else {
            return;
        };
        let card = hand[index];
        let result = match self.game.phase() {
            Phase::Discarding => on_ok(self.game.discard(card), Cue::Card),
            Phase::Playing => on_ok(self.game.play(card), Cue::Card),
            Phase::OrderingUp | Phase::Naming | Phase::HandOver | Phase::GameOver => return,
        };
        self.refusal = result.err();
        self.hinting &= self.refusal.is_some();
    }

    fn run_computers(&mut self, ui: &Ui) {
        let acting = matches!(
            self.game.phase(),
            Phase::OrderingUp | Phase::Naming | Phase::Playing
        );
        if !acting || self.game.current() == 0 {
            self.pacer.hold(ui);
            return;
        }
        let delay = computer_delay(self.game.trick(), self.game.last_trick().is_some());
        if !self.pacer.ready(ui, delay) {
            return;
        }
        // The computer only makes legal calls and plays.
        if let Some(call) = self.game.computer_call() {
            let _ = self.game.call(call);
        } else if let Some(card) = self.game.computer_card() {
            let _ = on_ok(self.game.play(card), Cue::Card);
        }
    }

    /// Notes on a seat for its panel, such as "dealer, called trump".
    fn seat_notes(&self, seat: usize) -> String {
        let mut notes = Vec::with_capacity(3);
        if self.game.dealer() == seat {
            notes.push("dealer");
        }
        if self.game.maker() == Some(seat) {
            notes.push(if self.game.alone() {
                "called trump, alone"
            } else {
                "called trump"
            });
        }
        if self.game.sits_out(seat) {
            notes.push("sitting out");
        }
        notes.join(", ")
    }

    fn paint(&self, ui: &Ui, layout: &TrickLayout) {
        for (index, rect) in layout.seats.iter().enumerate() {
            let seat = index + 1;
            let title = format!("{}    {}", seat_name(seat), self.seat_notes(seat));
            let active = self.computer_acting(seat);
            paint_seat_panel(
                ui,
                *rect,
                layout.card,
                &title,
                (Holding::FaceDown(self.game.hand(seat).len()), active),
            );
        }
        self.paint_middle(ui, layout);

        let playing = self.game.phase() == Phase::Playing && self.game.current() == 0;
        let discarding = self.game.phase() == Phase::Discarding;
        let hand = self.game.hand(0);
        let raised = |card| discarding || (playing && self.game.is_legal(card));
        let strip = (layout.hand, layout.card);
        paint_hand(
            ui,
            strip,
            hand,
            raised,
            &format!("You    {}", self.seat_notes(0)),
        );
        if let Some(card) = self.hinted_card()
            && let Some(index) = hand.iter().position(|&held| held == card)
            && let Some(rect) = hand_card_rect(strip, hand.len(), index, raised(card))
        {
            paint_hint(ui.painter(), rect);
        }
    }

    /// Whether `seat` is the computer acting now, for its highlighted border.
    fn computer_acting(&self, seat: usize) -> bool {
        self.game.current() == seat
            && matches!(
                self.game.phase(),
                Phase::OrderingUp | Phase::Naming | Phase::Playing
            )
    }

    /// The middle of the table: the turned card while trump is called, then the tricks.
    fn paint_middle(&self, ui: &Ui, layout: &TrickLayout) {
        let upcard = self.game.upcard();
        let caption = match self.game.phase() {
            Phase::OrderingUp => {
                paint_card_face(ui.painter(), layout.trick_card(2), upcard);
                Cow::Borrowed("Turned up")
            }
            Phase::Naming => {
                paint_card_back(ui.painter(), layout.trick_card(2));
                Cow::Owned(format!("The {upcard} was turned down"))
            }
            Phase::Discarding | Phase::Playing | Phase::HandOver | Phase::GameOver => {
                layout.paint_tricks(ui, self.game.trick(), self.game.last_trick(), seat_name);
                return;
            }
        };
        let rect: Rect = layout.trick_card(2);
        ui.painter().text(
            rect.center_bottom() + vec2(0.0, 4.0),
            Align2::CENTER_TOP,
            caption,
            FontId::proportional((layout.card.x * 0.17).max(13.0)),
            ui.visuals().text_color(),
        );
    }

    /// Nodes for screen readers: your cards (through the keyboard cursor) and the trick.
    fn label_table(&self, ui: &Ui, layout: &TrickLayout, targets: &[Pos2]) {
        let hand = self.game.hand(0);
        let playing = self.game.phase() == Phase::Playing && self.game.current() == 0;
        let hinted = self.hinted_card();
        self.cursor
            .paint(ui, targets, layout.card.x * 0.5, |index| {
                // The spots were laid out before this frame's play, so one may be gone.
                let Some(&card) = hand.get(index) else {
                    return String::new();
                };
                let playable = if playing && self.game.is_legal(card) {
                    ", playable"
                } else {
                    ""
                };
                let hint = if hinted == Some(card) { ", hint" } else { "" };
                format!("Your {card}{playable}{hint}")
            });
        layout.label_trick(ui, self.game.trick(), seat_name);
    }

    /// The hand's result, such as "Your team took all five tricks: +2".
    fn hand_summary(&self) -> String {
        let Some(result) = self.game.last_result() else {
            return String::new();
        };
        let makers = team_name(result.makers);
        let points = result.points;
        if result.euchred() {
            format!(
                "{makers} took {} tricks and were euchred: {} +{points}",
                result.maker_tricks,
                team_name(result.scorers).to_lowercase()
            )
        } else if result.maker_tricks == 5 {
            format!("{makers} took all five tricks: +{points}")
        } else {
            format!(
                "{makers} made it with {} tricks: +{points}",
                result.maker_tricks
            )
        }
    }

    /// The status while trump is being called.
    fn calling_status(&self) -> Cow<'_, str> {
        let upcard = self.game.upcard();
        let dealer = self.game.dealer() == 0;
        match (self.game.phase(), self.game.current(), dealer) {
            (Phase::OrderingUp, 0, true) => Cow::Owned(format!(
                "Pick up the {upcard} to make {} trump, or pass",
                upcard.suit().name()
            )),
            (Phase::OrderingUp, 0, false) => Cow::Owned(format!(
                "Order the dealer to pick up the {upcard}, making {} trump, or pass",
                upcard.suit().name()
            )),
            (Phase::Naming, 0, true) => Cow::Owned(format!(
                "You dealt, so you must name trump (not {})",
                upcard.suit().name()
            )),
            (Phase::Naming, 0, false) => Cow::Owned(format!(
                "Name a trump suit other than {}, or pass",
                upcard.suit().name()
            )),
            (_, seat, _) => Cow::Owned(format!("{} is deciding...", seat_name(seat))),
        }
    }
}

impl Game for EuchreGame {
    fn outcome(&self) -> Option<Outcome> {
        let scores = self.game.scores().map(i32::from);
        self.game
            .winning_team()
            .map(|team| team_result(team, scores).0)
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        if let Some(refusal) = self.refusal {
            return Cow::Owned(format!("Not allowed: {refusal}"));
        }
        match self.game.phase() {
            Phase::OrderingUp | Phase::Naming => self.calling_status(),
            Phase::Discarding => {
                Cow::Borrowed("You picked up the turned card: click one to discard")
            }
            Phase::Playing if self.game.current() == 0 => {
                Cow::Borrowed("Your turn: click a raised card")
            }
            Phase::Playing => {
                Cow::Owned(format!("{} is playing...", seat_name(self.game.current())))
            }
            Phase::HandOver => Cow::Owned(format!("{}. Press Next hand", self.hand_summary())),
            Phase::GameOver => {
                let scores = self.game.scores().map(i32::from);
                Cow::Owned(team_result(self.game.winning_team().unwrap_or_default(), scores).1)
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = TrickLayout::new(area);
        let response = ui.allocate_rect(area, Sense::click());
        let targets = hand_spots(layout.hand, layout.card, self.game.hand(0).len());
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            self.handle_click(&layout, press.pos);
        }
        self.run_computers(ui);
        self.paint(ui, &layout);
        self.label_table(ui, &layout, &targets);
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::seat_table::hand_cards;

    fn harness(game: EuchreGame) -> Harness<'static, EuchreGame> {
        Harness::builder()
            .with_size([1000.0, 700.0])
            .build_ui_state(|ui, game: &mut EuchreGame| game.ui(ui), game)
    }

    fn click(harness: &mut Harness<'_, EuchreGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    fn click_card(harness: &mut Harness<'_, EuchreGame>, card: Card) {
        let layout = harness.state().layout.expect("laid out");
        let hand = harness.state().game.hand(0);
        let index = hand.iter().position(|&held| held == card).expect("held");
        let spot = hand_cards(layout.hand, layout.card, hand.len())[index].center();
        click(harness, spot);
    }

    #[test]
    fn ordering_up_alone_makes_trump_and_sits_your_partner_out() {
        let game = EuchreGame::new(1);
        let suit = game.game.upcard().suit();
        let mut harness = harness(game);
        harness.step();

        harness.get_by_label("Go alone").click();
        harness.step();
        harness
            .get_by_label(&format!("Order up ({})", suit.title()))
            .click();
        harness.step();

        assert_eq!(harness.state().game.trump(), Some(suit));
        assert!(harness.state().game.alone());
        assert!(harness.state().game.sits_out(2));
    }

    #[test]
    fn passing_hands_the_call_to_the_left() {
        let mut harness = harness(EuchreGame::new(2));
        harness.step();

        harness.get_by_label("Pass").click();
        harness.step();

        assert_eq!(harness.state().game.current(), 1);
        assert!(harness.state().status().contains("deciding"));
    }

    /// Play a whole hand with computer choices for every seat.
    fn finish_hand(game: &mut Euchre) {
        while !matches!(game.phase(), Phase::HandOver | Phase::GameOver) {
            if let Some(call) = game.computer_call() {
                game.call(call).expect("call");
            } else if let Some(card) = game.computer_discard() {
                game.discard(card).expect("discard");
            } else if let Some(card) = game.computer_card() {
                game.play(card).expect("play");
            }
        }
    }

    #[test]
    fn in_the_second_round_you_name_another_suit() {
        let mut game = EuchreGame::new(3);
        for _ in 0..4 {
            game.game.call(Call::Pass).expect("everyone passes");
        }
        let upcard = game.game.upcard().suit();
        let named = Suit::ALL
            .into_iter()
            .find(|&suit| suit != upcard)
            .expect("another suit");
        let mut harness = harness(game);
        harness.step();

        harness.get_by_label(named.title()).click();
        harness.step();

        assert_eq!(harness.state().game.trump(), Some(named));
        assert_eq!(harness.state().game.phase(), Phase::Playing);
    }

    #[test]
    fn as_dealer_you_pick_up_then_click_a_card_to_discard() {
        let mut game = EuchreGame::new(6);
        finish_hand(&mut game.game);
        game.game.next_hand().expect("the deal passes to you");
        for _ in 0..3 {
            game.game.call(Call::Pass).expect("the others pass");
        }
        let upcard = game.game.upcard();
        let mut harness = harness(game);
        harness.step();

        harness
            .get_by_label(&format!("Pick up ({})", upcard.suit().title()))
            .click();
        harness.step();
        assert_eq!(harness.state().game.phase(), Phase::Discarding);
        let first = harness.state().game.hand(0)[0];
        click_card(&mut harness, first);

        assert_eq!(harness.state().game.phase(), Phase::Playing);
        assert_eq!(harness.state().game.hand(0).len(), 5);
    }

    #[test]
    fn hint_frames_the_card_to_play_until_you_play_it() {
        let mut game = EuchreGame::new(4);
        let suit = game.game.upcard().suit();
        game.game
            .call(Call::Trump { suit, alone: false })
            .expect("order up");
        let mut harness = harness(game);
        harness.step();

        harness.get_by_label("Hint").click();
        harness.step();
        let hinted = harness.state().hinted_card().expect("your lead");
        click_card(&mut harness, hinted);

        assert_eq!(harness.state().game.hand(0).len(), 4);
        assert_eq!(harness.state().hinted_card(), None);
    }

    #[test]
    fn a_finished_hand_reports_the_makers_and_the_next_hand_deals() {
        let mut game = EuchreGame::new(5);
        finish_hand(&mut game.game);
        assert!(game.status().contains("team"));
        let mut harness = harness(game);
        harness.step();

        harness.get_by_label("Next hand").click();
        harness.step();

        assert_eq!(harness.state().game.phase(), Phase::OrderingUp);
        assert_eq!(harness.state().game.hand(0).len(), 5);
    }
}
