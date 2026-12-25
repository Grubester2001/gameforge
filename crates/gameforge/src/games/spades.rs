//! Spades table: your partner across, the opponents to your left and right, the trick in
//! the middle, your hand along the bottom, and the bid buttons above.

use std::borrow::Cow;

use eframe::egui::{Button, Pos2, Sense, Ui};
use gameforge_core::cards::Card;
use gameforge_core::random_seed;
use gameforge_core::spades::{GAME_TARGET, Phase, PlayError, Spades, TRICKS};
use gameforge_core::tricks::PLAYERS;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::seat_table::{
    Holding, hand_card_at, hand_card_rect, hand_spots, paint_hand, paint_seat_panel,
};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;
use crate::trick_table::{TrickLayout, computer_delay};

/// Names of the seats, from yours around to the left.
const SEAT_NAMES: [&str; PLAYERS] = ["You", "Left opponent", "Partner", "Right opponent"];

/// The name of `seat`, such as "Partner".
fn seat_name(seat: usize) -> Cow<'static, str> {
    Cow::Borrowed(SEAT_NAMES[seat])
}

/// A bid as written on the table: "Nil", a number, or "-" before it is made.
fn bid_text(bid: Option<u8>) -> Cow<'static, str> {
    match bid {
        None => Cow::Borrowed("-"),
        Some(0) => Cow::Borrowed("Nil"),
        Some(tricks) => Cow::Owned(tricks.to_string()),
    }
}

/// A signed score change, such as "+51" or "-40".
fn signed(points: i32) -> String {
    format!("{points:+}")
}

/// The Spades game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct SpadesGame {
    /// The keyboard highlight on your hand.
    cursor: KeyCursor,
    game: Spades,
    /// Why your last click was refused, until you play.
    #[serde(skip)]
    refusal: Option<PlayError>,
    pacer: Pacer,
    layout: Option<TrickLayout>,
    /// Whether Hint was pressed for this bid or turn. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl SpadesGame {
    /// Start a game shuffled from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Spades::new(seed),
            refusal: None,
            pacer: Pacer::default(),
            layout: None,
            hinting: false,
        }
    }

    /// Whether it is your turn to bid or play.
    fn your_turn(&self) -> bool {
        matches!(self.game.phase(), Phase::Bidding | Phase::Playing) && self.game.current() == 0
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            match self.game.phase() {
                Phase::Bidding if self.game.current() == 0 => self.bid_buttons(ui),
                Phase::HandOver => {
                    if ui.button("Next hand").clicked() {
                        // The button only shows between hands, when this succeeds.
                        let _ = self.game.next_hand();
                    }
                }
                Phase::Bidding | Phase::Playing | Phase::GameOver => {}
            }
            let tip = "Show the bid or card the computer would choose for you";
            if hint_button(ui, self.your_turn() && !self.hinting, tip) {
                self.hinting = true;
            }
            let [ours, theirs] = self.game.scores();
            let [our_bags, their_bags] = self.game.bags();
            ui.label(format!(
                "Your team {ours} ({our_bags} bags)   Theirs {theirs} ({their_bags} bags)   \
                 Game to {GAME_TARGET}"
            ));
            if self.game.spades_broken() {
                ui.label("Spades broken");
            }
        });
        ui.separator();
    }

    /// The Nil and 1 to 13 buttons, with the computer's choice framed once Hint is pressed.
    fn bid_buttons(&mut self, ui: &mut Ui) {
        ui.label("Your bid:");
        let suggested = self.hinting.then(|| self.game.computer_bid()).flatten();
        for tricks in 0..=TRICKS {
            let response = ui.add(Button::new(bid_text(Some(tricks))));
            if suggested == Some(tricks) {
                paint_hint(ui.painter(), response.rect);
            }
            if response.clicked() {
                self.refusal = self.game.bid(tricks).err();
                self.hinting = false;
            }
        }
    }

    fn handle_click(&mut self, layout: &TrickLayout, pos: Pos2) {
        if self.game.phase() != Phase::Playing || self.game.current() != 0 {
            return;
        }
        let hand = self.game.hand(0);
        let Some(index) = hand_card_at(layout.hand, layout.card, hand.len(), pos) else {
            return;
        };
        self.refusal = on_ok(self.game.play(hand[index]), Cue::Card).err();
        self.hinting &= self.refusal.is_some();
    }

    /// The card Hint frames in your hand once pressed on your turn.
    fn hinted_card(&self) -> Option<Card> {
        (self.hinting && self.your_turn())
            .then(|| self.game.computer_card())
            .flatten()
    }

    fn run_computers(&mut self, ui: &Ui) {
        let acting = matches!(self.game.phase(), Phase::Bidding | Phase::Playing);
        if !acting || self.game.current() == 0 {
            self.pacer.hold(ui);
            return;
        }
        let delay = computer_delay(self.game.trick(), self.game.last_trick().is_some());
        if !self.pacer.ready(ui, delay) {
            return;
        }
        // The computer only makes legal bids and plays.
        if let Some(bid) = self.game.computer_bid() {
            let _ = self.game.bid(bid);
        } else if let Some(card) = self.game.computer_card() {
            let _ = on_ok(self.game.play(card), Cue::Card);
        }
    }

    /// A seat's bid and tricks, such as "Bid 3   Tricks 1".
    fn seat_record(&self, seat: usize) -> String {
        format!(
            "Bid {}   Tricks {}",
            bid_text(self.game.bids()[seat]),
            self.game.tricks_won()[seat]
        )
    }

    fn paint(&self, ui: &Ui, layout: &TrickLayout) {
        for (index, rect) in layout.seats.iter().enumerate() {
            let seat = index + 1;
            let title = format!("{}    {}", seat_name(seat), self.seat_record(seat));
            let active = self.game.current() == seat
                && matches!(self.game.phase(), Phase::Bidding | Phase::Playing);
            paint_seat_panel(
                ui,
                *rect,
                layout.card,
                &title,
                (Holding::FaceDown(self.game.hand(seat).len()), active),
            );
        }
        let caption = self
            .game
            .last_trick()
            .map(|trick| format!("{} took the trick", seat_name(trick.winner)));
        let last = self
            .game
            .last_trick()
            .zip(caption.as_deref())
            .map(|(trick, caption)| (trick.cards.as_slice(), caption));
        layout.paint_trick(ui, self.game.trick(), last);

        let playing = self.game.phase() == Phase::Playing && self.game.current() == 0;
        let hand = self.game.hand(0);
        let raised = |card| playing && self.game.is_legal(card);
        let strip = (layout.hand, layout.card);
        paint_hand(
            ui,
            strip,
            hand,
            raised,
            &format!("You    {}", self.seat_record(0)),
        );
        if let Some(card) = self.hinted_card()
            && let Some(index) = hand.iter().position(|&held| held == card)
            && let Some(rect) = hand_card_rect(strip, hand.len(), index, raised(card))
        {
            paint_hint(ui.painter(), rect);
        }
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

    /// The hand's result, such as "your team +51, theirs -40 (bag penalty)".
    fn hand_summary(&self) -> String {
        let Some([ours, theirs]) = self.game.last_result() else {
            return String::new();
        };
        let penalty = |bag_penalty: bool| if bag_penalty { " (bag penalty)" } else { "" };
        format!(
            "your team {}{}, theirs {}{}",
            signed(ours.points),
            penalty(ours.bag_penalty),
            signed(theirs.points),
            penalty(theirs.bag_penalty)
        )
    }
}

impl Game for SpadesGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.winning_team().map(|team| {
            if team == 0 {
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
        if let Some(refusal) = self.refusal {
            return Cow::Owned(format!("Not allowed: {refusal}"));
        }
        let current = seat_name(self.game.current());
        match self.game.phase() {
            Phase::Bidding if self.game.current() == 0 => {
                Cow::Borrowed("Your bid: how many tricks will you take? Nil means none")
            }
            Phase::Bidding => Cow::Owned(format!("{current} is bidding...")),
            Phase::Playing if self.game.current() == 0 => {
                Cow::Borrowed("Your turn: click a raised card")
            }
            Phase::Playing => Cow::Owned(format!("{current} is playing...")),
            Phase::HandOver => Cow::Owned(format!(
                "Hand over: {}. Press Next hand",
                self.hand_summary()
            )),
            Phase::GameOver => {
                let [ours, theirs] = *self.game.scores();
                Cow::Owned(if self.game.winning_team() == Some(0) {
                    format!("Your team wins, {ours} to {theirs}!")
                } else {
                    format!("The other team wins, {theirs} to {ours}")
                })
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

    fn harness(game: SpadesGame) -> Harness<'static, SpadesGame> {
        Harness::builder()
            .with_size([1000.0, 700.0])
            .build_ui_state(|ui, game: &mut SpadesGame| game.ui(ui), game)
    }

    fn click(harness: &mut Harness<'_, SpadesGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    /// A game where the computers have bid and it is your turn to lead.
    fn your_lead() -> SpadesGame {
        let mut game = SpadesGame::new(4);
        game.game.bid(3).expect("you bid first");
        while game.game.phase() == Phase::Bidding {
            let bid = game.game.computer_bid().expect("bidding");
            game.game.bid(bid).expect("legal bid");
        }
        game
    }

    #[test]
    fn pressing_a_bid_button_records_your_bid() {
        let mut harness = harness(SpadesGame::new(1));
        harness.step();

        harness.get_by_label("4").click();
        harness.step();

        assert_eq!(harness.state().game.bids()[0], Some(4));
        assert_eq!(harness.state().game.current(), 1);
    }

    #[test]
    fn nil_is_a_bid_of_zero() {
        let mut harness = harness(SpadesGame::new(2));
        harness.step();

        harness.get_by_label("Nil").click();
        harness.step();

        assert_eq!(harness.state().game.bids()[0], Some(0));
    }

    #[test]
    fn hint_frames_the_computers_card_until_you_play() {
        let mut harness = harness(your_lead());
        harness.step();

        harness.get_by_label("Hint").click();
        harness.step();
        let hinted = harness.state().hinted_card().expect("your turn");
        let layout = harness.state().layout.expect("laid out");
        let index = harness
            .state()
            .game
            .hand(0)
            .iter()
            .position(|&card| card == hinted)
            .expect("held");
        click(
            &mut harness,
            hand_cards(layout.hand, layout.card, 13)[index].center(),
        );

        assert_eq!(harness.state().game.hand(0).len(), 12);
        assert_eq!(harness.state().hinted_card(), None);
    }

    #[test]
    fn leading_a_spade_before_they_are_broken_is_explained() {
        let game = your_lead();
        let spade = game
            .game
            .hand(0)
            .iter()
            .position(|&card| !game.game.is_legal(card))
            .expect("this deal gives you a spade");
        let mut harness = harness(game);
        harness.step();
        let layout = harness.state().layout.expect("laid out");

        click(
            &mut harness,
            hand_cards(layout.hand, layout.card, 13)[spade].center(),
        );

        assert!(harness.state().status().starts_with("Not allowed"));
    }

    #[test]
    fn a_finished_hand_reports_both_teams_and_the_next_hand_deals() {
        let mut game = SpadesGame::new(3);
        while game.game.phase() != Phase::HandOver && game.game.phase() != Phase::GameOver {
            if let Some(bid) = game.game.computer_bid() {
                game.game.bid(bid).expect("bid");
            } else if let Some(card) = game.game.computer_card() {
                game.game.play(card).expect("play");
            }
        }
        assert!(game.status().contains("your team"));
        let mut harness = harness(game);
        harness.step();

        harness.get_by_label("Next hand").click();
        harness.step();

        assert_eq!(harness.state().game.phase(), Phase::Bidding);
        assert_eq!(harness.state().game.hand(0).len(), 13);
    }
}
