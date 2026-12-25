//! Hearts table: the three players to your left, across and right, the trick in the
//! middle, and your hand along the bottom. The other seats are computers, or people on
//! other computers of the local network.

use std::borrow::Cow;

use eframe::egui::{Button, Pos2, Sense, Ui};
use gameforge_core::cards::Card;
use gameforge_core::hearts::{Action, GAME_OVER_AT, Hearts, PASS_SIZE, Phase, PlayError};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::computer::refuse_network;
use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::lan_table::{NetTable, TableEvent};
use crate::seat_table::{
    Holding, hand_card_at, hand_card_rect, hand_spots, paint_hand, paint_seat_panel, seat_name,
};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;
use crate::trick_table::{TrickLayout, computer_delay};

/// Names the game in a network greeting.
const NET_KEY: &str = "hearts";

/// The seats people on other computers take, in the order they join: across first.
const GUEST_SEATS: &[usize] = &[2, 1, 3];

/// The Hearts game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct HeartsGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: Hearts,
    /// Cards chosen to pass, at most three.
    chosen: Vec<Card>,
    /// Why your last click was refused, until you play.
    #[serde(skip)]
    refusal: Option<PlayError>,
    pacer: Pacer,
    layout: Option<TrickLayout>,
    /// Whether Hint was pressed for this pass or turn. Not saved.
    #[serde(skip)]
    hinting: bool,
    /// The network table, when playing with people on other computers. A network game is
    /// never saved: writing one out fails, so the launcher keeps no copy of it.
    #[serde(serialize_with = "refuse_network", skip_deserializing)]
    net: Option<NetTable<Hearts>>,
}

impl HeartsGame {
    /// Start a game shuffled from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Hearts::new(seed),
            chosen: Vec::with_capacity(PASS_SIZE),
            refusal: None,
            pacer: Pacer::default(),
            layout: None,
            hinting: false,
            net: None,
        }
    }

    /// Whether this computer is a guest at someone else's table, showing only a view.
    fn is_guest(&self) -> bool {
        self.net.as_ref().is_some_and(NetTable::is_guest)
    }

    /// Whether a person (here or on another computer) plays `seat`.
    fn is_person(&self, seat: usize) -> bool {
        self.net
            .as_ref()
            .map_or(seat == 0, |net| net.is_person(seat))
    }

    /// What to call `seat`: "You", "Player 2" for a person elsewhere, or "Computer 3".
    fn name(&self, seat: usize) -> Cow<'static, str> {
        if seat != 0 && self.is_person(seat) {
            Cow::Owned(format!("Player {seat}"))
        } else {
            seat_name(seat)
        }
    }

    /// Whether you choose cards now: to pass, or to play on your turn.
    fn choosing(&self) -> bool {
        if self.net.as_ref().is_some_and(NetTable::awaiting_view) {
            return false;
        }
        match self.game.phase() {
            Phase::Passing => !self.game.has_passed(0),
            Phase::Playing => self.game.current() == 0,
            Phase::HandOver | Phase::GameOver => false,
        }
    }

    /// The cards Hint suggests once pressed: the three the computer would pass, or the one
    /// it would play in your place. It looks only at your hand and the cards played.
    fn hint(&self) -> [Option<Card>; PASS_SIZE] {
        let none = [None; PASS_SIZE];
        if !self.hinting || !self.choosing() {
            return none;
        }
        match self.game.phase() {
            Phase::Passing => self
                .game
                .suggested_pass(0)
                .map_or(none, |cards| cards.map(Some)),
            Phase::Playing => [self.game.computer_card(), None, None],
            Phase::HandOver | Phase::GameOver => none,
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            match self.game.phase() {
                Phase::Passing => {
                    let label = format!(
                        "Pass {PASS_SIZE} cards {}",
                        self.game.pass_direction().name()
                    );
                    let ready = self.chosen.len() == PASS_SIZE;
                    if ui
                        .add_enabled(ready && self.choosing(), Button::new(label))
                        .clicked()
                        && let Ok(cards) = <[Card; PASS_SIZE]>::try_from(self.chosen.as_slice())
                    {
                        self.pass(cards);
                    }
                }
                Phase::HandOver if self.is_guest() => {
                    ui.label("Waiting for the host to deal the next hand");
                }
                Phase::HandOver => {
                    if ui.button("Next hand").clicked() {
                        // The button only shows between hands, when this succeeds.
                        let _ = self.game.next_hand();
                    }
                }
                Phase::Playing | Phase::GameOver => {}
            }
            let tip = "Show the cards the computer would choose from your hand";
            if hint_button(ui, self.choosing() && !self.hinting, tip) {
                self.hinting = true;
            }
            ui.label(format!("Game to {GAME_OVER_AT} points"));
            ui.separator();
            self.network_button(ui);
        });
        if let Some(net) = &mut self.net
            && net.ui(ui) == Some(TableEvent::Started)
        {
            self.game = Hearts::new(random_seed());
            self.chosen.clear();
            self.refusal = None;
        }
        ui.separator();
    }

    /// Network opens the table setup; Leave network goes back to playing the computers.
    fn network_button(&mut self, ui: &mut Ui) {
        if self.net.is_none() {
            if ui
                .button("Network")
                .on_hover_text("Play with people on other computers of the local network")
                .clicked()
            {
                self.net = Some(NetTable::new(NET_KEY, GUEST_SEATS.len() + 1, GUEST_SEATS));
            }
        } else if ui.button("Leave network").clicked() {
            if self.is_guest() {
                // A guest's game is only a view, which cannot go on without the host.
                self.game = Hearts::new(random_seed());
                self.chosen.clear();
            }
            self.net = None;
        }
    }

    /// Pass the chosen `cards`: send them to the host as a guest, or pass them here.
    fn pass(&mut self, cards: [Card; PASS_SIZE]) {
        if let Some(net) = self.net.as_mut().filter(|net| net.is_guest()) {
            net.send(&Action::Pass(cards));
        } else {
            self.refusal = self.game.pass_from(0, cards).err();
        }
        self.chosen.clear();
        self.hinting = false;
    }

    /// Play `card` from your hand: checked here, then sent to the host as a guest or played.
    fn play(&mut self, card: Card) {
        let checked = self.game.check(card);
        self.refusal = match (checked, self.net.as_mut().filter(|net| net.is_guest())) {
            (Ok(()), Some(net)) => {
                net.send(&Action::Play(card));
                crate::sound::cue(Cue::Card);
                None
            }
            (Ok(()), None) => on_ok(self.game.play(card), Cue::Card).err(),
            (Err(refusal), _) => Some(refusal),
        };
        self.hinting &= self.refusal.is_some();
    }

    fn handle_click(&mut self, layout: &TrickLayout, pos: Pos2) {
        let hand = self.game.hand(0);
        let Some(index) = hand_card_at(layout.hand, layout.card, hand.len(), pos) else {
            return;
        };
        let card = hand[index];
        match self.game.phase() {
            Phase::Passing if self.choosing() => {
                if let Some(position) = self.chosen.iter().position(|&chosen| chosen == card) {
                    self.chosen.remove(position);
                } else if self.chosen.len() < PASS_SIZE {
                    self.chosen.push(card);
                }
            }
            Phase::Playing if self.game.current() == 0 => self.play(card),
            Phase::Passing | Phase::Playing | Phase::HandOver | Phase::GameOver => {}
        }
    }

    /// Nodes for screen readers: your cards (through the keyboard cursor) and the trick.
    fn label_table(&self, ui: &Ui, layout: &TrickLayout, targets: &[Pos2]) {
        let hand = self.game.hand(0);
        let hint = self.hint();
        let your_turn = self.game.phase() == Phase::Playing && self.game.current() == 0;
        self.cursor
            .paint(ui, targets, layout.card.x * 0.5, |index| {
                // The spots were laid out before this frame's play, so one may be gone.
                let Some(&card) = hand.get(index) else {
                    return String::new();
                };
                let chosen = if self.chosen.contains(&card) {
                    ", chosen to pass"
                } else if your_turn && self.game.is_legal(card) {
                    ", playable"
                } else {
                    ""
                };
                let hinted = if hint.contains(&Some(card)) {
                    ", hint"
                } else {
                    ""
                };
                format!("Your {card}{chosen}{hinted}")
            });
        layout.label_trick(ui, self.game.trick(), |seat| self.name(seat));
    }

    /// Let the computers pass and play for their seats. A guest runs nothing: the host's
    /// computer plays them.
    fn run_computers(&mut self, ui: &Ui) {
        if self.is_guest() {
            return;
        }
        if self.game.phase() == Phase::Passing {
            for seat in 1..=GUEST_SEATS.len() {
                if !self.is_person(seat)
                    && let Some(pass) = self.game.suggested_pass(seat)
                {
                    // The suggestion comes from the seat's own hand, so it is accepted.
                    let _ = self.game.pass_from(seat, pass);
                }
            }
        }
        if self.game.phase() != Phase::Playing || self.is_person(self.game.current()) {
            self.pacer.hold(ui);
            return;
        }
        let delay = computer_delay(self.game.trick(), self.game.last_trick().is_some());
        if self.pacer.ready(ui, delay)
            && let Some(card) = self.game.computer_card()
        {
            // The computer only picks legal cards.
            let _ = on_ok(self.game.play(card), Cue::Card);
        }
    }

    fn paint(&self, ui: &Ui, layout: &TrickLayout) {
        let scores = self.game.scores();
        let taken = self.game.hand_points();
        let playing = self.game.phase() == Phase::Playing;
        for (index, rect) in layout.seats.iter().enumerate() {
            let seat = index + 1;
            let title = format!(
                "{}    Score: {} (+{})",
                self.name(seat),
                scores[seat],
                taken[seat]
            );
            let active = playing && self.game.current() == seat;
            paint_seat_panel(
                ui,
                *rect,
                layout.card,
                &title,
                (Holding::FaceDown(self.game.hand(seat).len()), active),
            );
        }

        let caption = self.game.last_trick().map(|trick| {
            let points = match trick.points {
                0 => Cow::Borrowed(""),
                points => Cow::Owned(format!(" ({points} points)")),
            };
            format!("{} took the trick{points}", self.name(trick.winner))
        });
        let last = self
            .game
            .last_trick()
            .zip(caption.as_deref())
            .map(|(trick, caption)| (trick.cards.as_slice(), caption));
        layout.paint_trick(ui, self.game.trick(), last);

        let your_turn = playing && self.game.current() == 0;
        let passing = self.game.phase() == Phase::Passing;
        let hand = self.game.hand(0);
        let raised = |card| {
            if passing {
                self.chosen.contains(&card)
            } else {
                your_turn && self.game.is_legal(card)
            }
        };
        let strip = (layout.hand, layout.card);
        paint_hand(
            ui,
            strip,
            hand,
            raised,
            &format!("Your score: {} (+{})", scores[0], taken[0]),
        );
        for card in self.hint().into_iter().flatten() {
            if let Some(index) = hand.iter().position(|&held| held == card)
                && let Some(rect) = hand_card_rect(strip, hand.len(), index, raised(card))
            {
                paint_hint(ui.painter(), rect);
            }
        }
    }
}

impl Game for HeartsGame {
    fn outcome(&self) -> Option<Outcome> {
        (self.game.phase() == Phase::GameOver).then(|| Outcome::from_leaders(&self.game.leaders()))
    }

    fn new_game(&mut self) {
        // A host deals everyone a new game; a guest leaves the table for a game of its own.
        let net = self.net.take().filter(|net| !net.is_guest());
        *self = Self::new(random_seed());
        self.net = net;
    }

    fn status(&self) -> Cow<'_, str> {
        if let Some(refusal) = self.refusal {
            return Cow::Owned(format!("Not allowed: {refusal}"));
        }
        if self.net.as_ref().is_some_and(NetTable::awaiting_view) {
            return Cow::Borrowed("Waiting for the host to deal");
        }
        match self.game.phase() {
            Phase::Passing if self.game.has_passed(0) => {
                Cow::Borrowed("Waiting for the other players to pass")
            }
            Phase::Passing => Cow::Owned(format!(
                "Choose {PASS_SIZE} cards to pass {} ({} chosen)",
                self.game.pass_direction().name(),
                self.chosen.len()
            )),
            Phase::Playing if self.game.current() == 0 => {
                Cow::Borrowed("Your turn: click a raised card")
            }
            Phase::Playing => {
                Cow::Owned(format!("{} is playing...", self.name(self.game.current())))
            }
            Phase::HandOver => {
                let next = if self.is_guest() {
                    "the host deals next"
                } else {
                    "press Next hand"
                };
                Cow::Owned(match self.game.moon() {
                    Some(shooter) => format!("{} shot the moon! Then {next}", self.name(shooter)),
                    None => format!("Hand over: {next}"),
                })
            }
            Phase::GameOver => {
                let leaders = self.game.leaders();
                let score = leaders.first().map_or(0, |&seat| self.game.scores()[seat]);
                Cow::Owned(match leaders.as_slice() {
                    [0] => format!("You win with {score} points!"),
                    [winner] => format!("{} wins with {score} points", self.name(*winner)),
                    _ => format!("A shared win at {score} points"),
                })
            }
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(net) = &mut self.net
            && net.update(&mut self.game).contains(&TableEvent::Ended)
        {
            // The host is gone and this view cannot go on: deal a game against computers.
            self.game = Hearts::new(random_seed());
            self.chosen.clear();
        }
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
        if let Some(net) = &mut self.net {
            net.publish(&self.game);
        }
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::seat_table::hand_cards;

    fn harness(game: HeartsGame) -> Harness<'static, HeartsGame> {
        Harness::builder()
            .with_size([1000.0, 700.0])
            .build_ui_state(|ui, game: &mut HeartsGame| game.ui(ui), game)
    }

    fn click(harness: &mut Harness<'_, HeartsGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    fn layout(harness: &Harness<'_, HeartsGame>) -> TrickLayout {
        harness.state().layout.expect("laid out")
    }

    #[test]
    fn hint_frames_the_computers_pass_until_you_pass() {
        let mut harness = harness(HeartsGame::new(1));
        harness.step();

        harness.get_by_label("Hint").click();
        harness.step();
        let suggested = harness.state().game.suggested_pass(0).expect("passing");
        assert_eq!(harness.state().hint(), suggested.map(Some));
        let table = layout(&harness);
        let cards = hand_cards(table.hand, table.card, 13);
        for card in suggested {
            let index = harness
                .state()
                .game
                .hand(0)
                .iter()
                .position(|&held| held == card);
            click(&mut harness, cards[index.expect("held")].center());
        }
        harness.get_by_label("Pass 3 cards left").click();
        harness.step();

        assert_eq!(harness.state().game.phase(), Phase::Playing);
        assert_eq!(harness.state().hint(), [None; PASS_SIZE]);
    }

    #[test]
    fn choosing_three_cards_and_passing_starts_the_hand() {
        let mut harness = harness(HeartsGame::new(1));
        harness.step();
        let table = layout(&harness);
        let cards = hand_cards(table.hand, table.card, 13);

        for index in [0, 5, 12] {
            click(&mut harness, cards[index].center());
        }
        assert_eq!(harness.state().chosen.len(), 3);
        harness.get_by_label("Pass 3 cards left").click();
        harness.step();

        assert_eq!(harness.state().game.phase(), Phase::Playing);
        assert_eq!(harness.state().game.hand(0).len(), 13);
    }

    #[test]
    fn clicking_a_chosen_card_again_unchooses_it() {
        let mut harness = harness(HeartsGame::new(2));
        harness.step();
        let table = layout(&harness);
        let first = hand_cards(table.hand, table.card, 13)[0].center();

        click(&mut harness, first);
        click(&mut harness, first);

        assert_eq!(harness.state().chosen.len(), 0);
    }

    #[test]
    fn illegal_cards_are_explained_in_the_status_bar() {
        let mut game = HeartsGame::new(3);
        let pass = [
            game.game.hand(0)[0],
            game.game.hand(0)[1],
            game.game.hand(0)[2],
        ];
        game.game.pass(pass).expect("pass");
        while game.game.current() != 0 {
            let card = game.game.computer_card().expect("card");
            game.game.play(card).expect("legal");
        }
        let illegal = game
            .game
            .hand(0)
            .iter()
            .position(|&card| !game.game.is_legal(card))
            .expect("some card is illegal on the first trick");
        let mut harness = harness(game);
        harness.step();
        let table = layout(&harness);

        click(
            &mut harness,
            hand_cards(table.hand, table.card, 13)[illegal].center(),
        );

        assert!(harness.state().status().starts_with("Not allowed"));
    }

    #[test]
    fn a_guest_passes_through_the_host_and_both_reach_play() {
        let (host_table, tables, host_game) =
            crate::lan_table::testing::seated_table(NET_KEY, 4, GUEST_SEATS, 1, || Hearts::new(8));
        let mut host = HeartsGame::new(0);
        host.game = host_game;
        host.net = Some(host_table);
        let mut guest = HeartsGame::new(0);
        let (guest_table, view) = tables.into_iter().next().expect("one guest");
        guest.game = view;
        guest.net = Some(guest_table);
        let mut host = harness(host);
        let mut guest = harness(guest);
        let run = |host: &mut Harness<'_, HeartsGame>,
                   guest: &mut Harness<'_, HeartsGame>,
                   done: &dyn Fn(&HeartsGame, &HeartsGame) -> bool| {
            let start = std::time::Instant::now();
            while !done(host.state(), guest.state()) {
                assert!(
                    start.elapsed() < std::time::Duration::from_secs(5),
                    "timed out"
                );
                host.step();
                guest.step();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        run(&mut host, &mut guest, &|_, guest| {
            !guest.net.as_ref().is_some_and(NetTable::awaiting_view)
        });
        assert_eq!(guest.state().game.hand(0), host.state().game.hand(2));
        assert_eq!(guest.state().name(2), "Player 2");

        let pass = guest.state().game.suggested_pass(0).expect("passing");
        guest.state_mut().pass(pass);
        run(&mut host, &mut guest, &|_, guest| guest.game.has_passed(0));
        assert_eq!(
            guest.state().status(),
            "Waiting for the other players to pass"
        );
        let pass = host.state().game.suggested_pass(0).expect("passing");
        host.state_mut().pass(pass);
        run(&mut host, &mut guest, &|_, guest| {
            guest.game.phase() == Phase::Playing
        });

        assert_eq!(host.state().game.phase(), Phase::Playing);
        assert_eq!(guest.state().game.hand(0), host.state().game.hand(2));
    }
}
