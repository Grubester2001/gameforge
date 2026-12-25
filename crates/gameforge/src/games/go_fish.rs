//! Go Fish table: computer seats across the top, the pond and a running commentary in the
//! middle, and your hand along the bottom.

use std::borrow::Cow;

use eframe::egui::{Pos2, Sense, Ui};
use gameforge_core::cards::{Card, Rank};
use gameforge_core::go_fish::{Event, GoFish, MAX_PLAYERS, MIN_PLAYERS};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::seat_table::{SeatLayout, hand_spots, player_count_picker, seat_name, seat_object};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Seconds between computer asks, so you can read what happened.
const COMPUTER_DELAY: f64 = 1.2;

/// One line of commentary for `event`, hiding cards that only their owner may see.
fn describe(event: &Event) -> String {
    match *event {
        Event::Asked {
            asker,
            target,
            rank,
            received,
        } => {
            let answer = match received {
                0 => Cow::Borrowed("Go fish!"),
                count => Cow::Owned(format!("got {count}")),
            };
            format!(
                "{} asked {} for {}: {answer}",
                seat_name(asker),
                seat_object(target),
                rank.plural()
            )
        }
        Event::Fished {
            player,
            card,
            lucky,
        } => match (card, lucky) {
            (None, _) => format!("{} found the pond empty", seat_name(player)),
            (Some(card), true) => format!("{} fished the {card} and goes again", seat_name(player)),
            (Some(card), false) if player == 0 => format!("You drew the {card}"),
            (Some(_), false) => format!("{} drew a card", seat_name(player)),
        },
        Event::Book { player, rank } => {
            format!("{} made a book of {}", seat_name(player), rank.plural())
        }
        Event::Refilled { player } => {
            format!("{} ran out of cards and drew one", seat_name(player))
        }
    }
}

/// The ranks of `books` as short labels, such as "7 Q K".
fn book_labels(books: &[Rank]) -> String {
    books
        .iter()
        .map(|rank| rank.label())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The Go Fish game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct GoFishGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: GoFish,
    /// The rank you picked from your hand, waiting for you to pick whom to ask.
    selected: Option<Rank>,
    pacer: Pacer,
    layout: Option<SeatLayout>,
    /// Whether Hint was pressed this turn. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl GoFishGame {
    /// Deal a game for `players` seats (you plus computers), clamped to 2 to 4.
    #[must_use]
    pub fn new(seed: u64, players: usize) -> Self {
        let players = players.clamp(MIN_PLAYERS, MAX_PLAYERS);
        Self {
            cursor: KeyCursor::default(),
            // The count was just clamped into range, so dealing cannot fail.
            game: GoFish::new(seed, players).expect("player count is within range"),
            selected: None,
            pacer: Pacer::default(),
            layout: None,
            hinting: false,
        }
    }

    /// The ask Hint suggests once pressed on your turn: whom to ask (`None` for anyone)
    /// and for which rank.
    fn hint(&self) -> Option<(Option<usize>, Rank)> {
        if self.hinting && self.your_turn() {
            self.game.hint()
        } else {
            None
        }
    }

    fn your_turn(&self) -> bool {
        self.game.current() == 0 && !self.game.is_over()
    }

    /// Ask `target` for the selected rank, if both are valid.
    fn ask(&mut self, target: usize) {
        if let Some(rank) = self.selected
            && self.your_turn()
            && on_ok(self.game.ask(target, rank), Cue::Card).is_ok()
        {
            self.hinting = false;
            // Keep the rank selected if you still hold it and kept the turn.
            let still_held = self.game.hand(0).iter().any(|card| card.rank() == rank);
            self.selected = (still_held && self.your_turn()).then_some(rank);
        }
    }

    fn handle_click(&mut self, layout: &SeatLayout, pos: Pos2) {
        if !self.your_turn() {
            return;
        }
        let hand = self.game.hand(0);
        if let Some(index) = layout.hand_card_at(hand.len(), pos) {
            self.selected = Some(hand[index].rank());
            // With a single opponent there is nobody else to choose, so ask at once.
            if self.game.players() == 2 {
                self.ask(1);
            }
        } else if let Some(seat) = layout.seat_at(pos) {
            self.ask(seat);
        }
    }

    fn run_computers(&mut self, ui: &Ui) {
        if self.game.current() == 0 || self.game.is_over() {
            self.pacer.hold(ui);
            return;
        }
        if self.pacer.ready(ui, COMPUTER_DELAY)
            && let Some((target, rank)) = self.game.computer_choice()
        {
            // The computer only makes legal asks; a refusal would leave its turn to retry.
            let _ = on_ok(self.game.ask(target, rank), Cue::Card);
        }
    }

    fn paint(&self, ui: &Ui, layout: &SeatLayout) {
        for seat in 1..self.game.players() {
            let books = self.game.books(seat);
            let title = format!(
                "{}    Books: {} {}",
                seat_name(seat),
                books.len(),
                book_labels(books)
            );
            let active = self.game.current() == seat && !self.game.is_over();
            let can_pick = self.your_turn() && self.selected.is_some() && self.game.can_ask(seat);
            layout.paint_seat(
                ui,
                seat,
                &title,
                self.game.hand(seat).len(),
                active || can_pick,
            );
        }
        let hint = self.hint();
        if let Some((Some(seat), _)) = hint
            && let Some(&panel) = layout.seats.get(seat - 1)
        {
            paint_hint(ui.painter(), panel.expand(4.0));
        }
        let pond = self.game.stock_len();
        layout.paint_stock(ui, pond, &format!("Pond: {pond}"));
        layout.paint_log(ui, self.game.events().iter().rev().map(describe));
        let books = self.game.books(0);
        let hand = self.game.hand(0);
        let raised = |card: Card| self.selected == Some(card.rank());
        layout.paint_hand(
            ui,
            hand,
            raised,
            &format!("Your books: {} {}", books.len(), book_labels(books)),
        );
        if let Some((_, rank)) = hint {
            for (index, &card) in hand.iter().enumerate() {
                if card.rank() == rank
                    && let Some(rect) = layout.hand_card_rect(hand.len(), index, raised(card))
                {
                    paint_hint(ui.painter(), rect);
                }
            }
        }
    }
}

impl Game for GoFishGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game
            .is_over()
            .then(|| Outcome::from_leaders(&self.game.leaders()))
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed(), self.game.players());
    }

    fn status(&self) -> Cow<'_, str> {
        if self.game.is_over() {
            let leaders = self.game.leaders();
            let books = leaders
                .first()
                .map_or(0, |&seat| self.game.books(seat).len());
            return Cow::Owned(match leaders.as_slice() {
                [0] => format!("You win with {books} books!"),
                [winner] => format!("{} wins with {books} books", seat_name(*winner)),
                _ => format!("A tie at {books} books"),
            });
        }
        match (self.game.current(), self.selected) {
            (0, None) => Cow::Borrowed("Your turn: click a card to choose the rank to ask for"),
            (0, Some(rank)) => Cow::Owned(format!(
                "Your turn: click a computer to ask for {}",
                rank.plural()
            )),
            (seat, _) => Cow::Owned(format!("{} is thinking...", seat_name(seat))),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let picked = ui
            .horizontal(|ui| {
                let picked =
                    player_count_picker(ui, self.game.players(), MIN_PLAYERS..=MAX_PLAYERS);
                ui.separator();
                let tip = "Show the ask the computer would make, from what everyone has heard";
                if hint_button(ui, self.your_turn() && !self.hinting, tip) {
                    self.hinting = true;
                }
                picked
            })
            .inner;
        if let Some(players) = picked {
            *self = Self::new(random_seed(), players);
        }
        ui.separator();
        let area = ui.available_rect_before_wrap();
        let layout = SeatLayout::new(area, self.game.players());
        let response = ui.allocate_rect(area, Sense::click());
        let targets = {
            let mut spots = hand_spots(layout.hand, layout.card, self.game.hand(0).len());
            spots.extend(layout.seats.iter().map(eframe::egui::Rect::center));
            spots
        };
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            self.handle_click(&layout, press.pos);
        }
        self.run_computers(ui);
        self.paint(ui, &layout);
        let hint = self.hint();
        let hand = self.game.hand(0);
        self.cursor
            .paint(ui, &targets, layout.card.x * 0.5, |index| {
                if let Some(&card) = hand.get(index) {
                    let picked = if self.selected == Some(card.rank()) {
                        ", rank chosen"
                    } else {
                        ""
                    };
                    let hinted = if hint.is_some_and(|(_, rank)| rank == card.rank()) {
                        ", hint: ask for this rank"
                    } else {
                        ""
                    };
                    return format!("Your {card}{picked}{hinted}");
                }
                let seat = index - hand.len() + 1;
                if seat >= self.game.players() {
                    // The spots were laid out before this frame's ask, so they may be off.
                    return String::new();
                }
                let books = self.game.books(seat);
                let hinted = if hint.is_some_and(|(target, _)| target == Some(seat)) {
                    ", hint: ask this player"
                } else {
                    ""
                };
                format!(
                    "{}: {} cards, books: {} {}{hinted}",
                    seat_name(seat),
                    self.game.hand(seat).len(),
                    books.len(),
                    book_labels(books)
                )
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::cards::{Card, Suit};

    use super::*;
    use crate::seat_table::hand_cards;

    fn harness(game: GoFishGame) -> Harness<'static, GoFishGame> {
        Harness::builder()
            .with_size([900.0, 650.0])
            .build_ui_state(|ui, game: &mut GoFishGame| game.ui(ui), game)
    }

    fn click(harness: &mut Harness<'_, GoFishGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    fn layout(harness: &Harness<'_, GoFishGame>) -> SeatLayout {
        harness.state().layout.clone().expect("laid out")
    }

    #[test]
    fn with_one_opponent_clicking_a_card_asks_for_its_rank() {
        let mut harness = harness(GoFishGame::new(1, 2));
        harness.step();
        let table = layout(&harness);
        let first = hand_cards(table.hand, table.card, 7)[0].center();

        click(&mut harness, first);

        let events = harness.state().game.events();
        assert!(matches!(
            events
                .iter()
                .find(|event| matches!(event, Event::Asked { .. })),
            Some(Event::Asked {
                asker: 0,
                target: 1,
                ..
            })
        ));
    }

    #[test]
    fn hint_shows_on_your_turn_until_you_ask() {
        let mut harness = harness(GoFishGame::new(1, 2));
        harness.step();

        harness.get_by_label("Hint").click();
        harness.step();
        let (_, rank) = harness.state().hint().expect("your turn");
        let table = layout(&harness);
        let hand = harness.state().game.hand(0);
        let index = hand.iter().position(|card| card.rank() == rank);
        click(
            &mut harness,
            hand_cards(table.hand, table.card, 7)[index.expect("held")].center(),
        );

        assert!(!harness.state().hinting);
    }

    #[test]
    fn with_more_players_you_pick_a_card_then_a_seat() {
        let mut harness = harness(GoFishGame::new(2, 3));
        harness.step();
        let table = layout(&harness);

        click(
            &mut harness,
            hand_cards(table.hand, table.card, 7)[0].center(),
        );
        assert!(harness.state().selected.is_some());
        let asked_before = harness.state().game.events().len();
        click(&mut harness, table.seats[1].center());

        assert!(harness.state().game.events().len() > asked_before);
        assert!(matches!(
            harness
                .state()
                .game
                .events()
                .iter()
                .find(|event| matches!(event, Event::Asked { .. })),
            Some(Event::Asked { target: 2, .. })
        ));
    }

    #[test]
    fn computers_take_their_turns_on_their_own() {
        let mut game = GoFishGame::new(3, 2);
        // Hand the turn to the computer by making a refused ask on your behalf.
        while game.game.current() == 0 && !game.game.is_over() {
            let rank = game.game.hand(0)[0].rank();
            game.game.ask(1, rank).expect("ask");
        }
        let before = game.game.events().len();
        let mut harness = harness(game);

        for _ in 0..4 {
            harness.step();
            std::thread::sleep(Duration::from_millis(400));
        }

        assert!(harness.state().game.events().len() > before);
    }

    #[test]
    fn choosing_a_player_count_deals_a_new_game() {
        let mut harness = harness(GoFishGame::new(1, 2));
        harness.step();

        harness.get_by_label("4 players").click();
        harness.step();

        assert_eq!(harness.state().game.players(), 4);
    }

    #[test]
    fn commentary_hides_computer_draws_but_shows_yours() {
        let card = Card::new(Rank::Nine, Suit::Clubs);
        let mine = Event::Fished {
            player: 0,
            card: Some(card),
            lucky: false,
        };
        let theirs = Event::Fished {
            player: 2,
            card: Some(card),
            lucky: false,
        };

        assert_eq!(describe(&mine), "You drew the 9 of clubs");
        assert_eq!(describe(&theirs), "Computer 2 drew a card");
    }
}
