//! Crazy Eights table: computer seats across the top, the stock, the discard pile and a
//! running commentary in the middle, and your hand along the bottom.

use std::borrow::Cow;

use eframe::egui::{Align2, Button, Pos2, Sense, Ui, vec2};
use gameforge_core::cards::{Rank, Suit};
use gameforge_core::crazy_eights::{Action, CrazyEights, Event, MAX_PLAYERS, MIN_PLAYERS};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::paint_card_face;
use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::seat_table::{SeatLayout, hand_spots, player_count_picker, seat_name};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Seconds between computer actions, so you can read what happened.
const COMPUTER_DELAY: f64 = 0.9;

/// One line of commentary for `event`, hiding cards that only their owner may see.
fn describe(event: &Event) -> String {
    match *event {
        Event::Played {
            player,
            card,
            named,
        } => match named {
            Some(suit) => format!(
                "{} played the {card} and named {}",
                seat_name(player),
                suit.name()
            ),
            None => format!("{} played the {card}", seat_name(player)),
        },
        Event::Drew { player: 0, card } => format!("You drew the {card}"),
        Event::Drew { player, .. } => format!("{} drew a card", seat_name(player)),
        Event::Passed { player } => format!("{} could not play and passed", seat_name(player)),
        Event::HandWon {
            winner,
            points,
            blocked,
        } => {
            let how = if blocked {
                "nobody could play; the lowest hand wins"
            } else {
                "went out"
            };
            format!("{} {how}, scoring {points}", seat_name(winner))
        }
    }
}

/// The Crazy Eights game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct CrazyEightsGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: CrazyEights,
    /// The eight you clicked, waiting for you to name a suit.
    pending_eight: Option<usize>,
    pacer: Pacer,
    layout: Option<SeatLayout>,
    /// Whether Hint was pressed this turn. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl CrazyEightsGame {
    /// Start a game for `players` seats (you plus computers), clamped to 2 to 4.
    #[must_use]
    pub fn new(seed: u64, players: usize) -> Self {
        let players = players.clamp(MIN_PLAYERS, MAX_PLAYERS);
        Self {
            cursor: KeyCursor::default(),
            // The count was just clamped into range, so dealing cannot fail.
            game: CrazyEights::new(seed, players).expect("player count is within range"),
            pending_eight: None,
            pacer: Pacer::default(),
            layout: None,
            hinting: false,
        }
    }

    /// What the computer would do in your place, once Hint is pressed on your turn. It
    /// looks only at your hand and the pile.
    fn hint(&self) -> Option<Action> {
        (self.hinting && self.your_turn()).then(|| self.game.computer_action())
    }

    fn your_turn(&self) -> bool {
        self.game.current() == 0 && !self.game.is_hand_over()
    }

    /// Carry out `action` for you; illegal actions are ignored because the table only offers
    /// legal ones.
    fn act(&mut self, action: Action) {
        if self.your_turn() {
            let _ = on_ok(self.game.act(action), Cue::Card);
            self.pending_eight = None;
            self.hinting = false;
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let picked = player_count_picker(ui, self.game.players(), MIN_PLAYERS..=MAX_PLAYERS);
            if let Some(players) = picked {
                *self = Self::new(random_seed(), players);
                return;
            }
            ui.separator();
            let stuck = self.your_turn() && !self.game.has_play();
            let stock_empty = self.game.stock_len() == 0;
            let hint = self.hint();
            let draw = ui.add_enabled(stuck && !stock_empty, Button::new("Draw"));
            let pass = ui.add_enabled(stuck && stock_empty, Button::new("Pass"));
            match hint {
                Some(Action::Draw) => paint_hint(ui.painter(), draw.rect.expand(3.0)),
                Some(Action::Pass) => paint_hint(ui.painter(), pass.rect.expand(3.0)),
                Some(Action::Play { .. }) | None => {}
            }
            if draw.clicked() {
                self.act(Action::Draw);
            }
            if pass.clicked() {
                self.act(Action::Pass);
            }
            let tip = "Show what the computer would do with your hand";
            if hint_button(ui, self.your_turn() && hint.is_none(), tip) {
                self.hinting = true;
            }
            if self.game.is_hand_over() && ui.button("Next hand").clicked() {
                self.game.next_hand();
            }
            if let Some(index) = self.pending_eight {
                ui.separator();
                ui.label("Name a suit:");
                for suit in Suit::ALL {
                    let button = ui.button(suit_title(suit));
                    if hint
                        == Some(Action::Play {
                            index,
                            named: Some(suit),
                        })
                    {
                        paint_hint(ui.painter(), button.rect.expand(3.0));
                    }
                    if button.clicked() {
                        self.act(Action::Play {
                            index,
                            named: Some(suit),
                        });
                    }
                }
            }
        });
        ui.separator();
    }

    fn handle_click(&mut self, layout: &SeatLayout, pos: Pos2) {
        if !self.your_turn() {
            return;
        }
        if layout.stock.contains(pos) {
            self.act(Action::Draw);
            return;
        }
        let hand = self.game.hand(0);
        let Some(index) = layout.hand_card_at(hand.len(), pos) else {
            return;
        };
        let card = hand[index];
        if !self.game.can_play(card) {
            return;
        }
        if card.rank() == Rank::Eight {
            self.pending_eight = Some(index);
        } else {
            self.act(Action::Play { index, named: None });
        }
    }

    fn run_computers(&mut self, ui: &Ui) {
        if self.game.current() == 0 || self.game.is_hand_over() {
            self.pacer.hold(ui);
        } else if self.pacer.ready(ui, COMPUTER_DELAY) {
            // The computer only chooses legal actions.
            let _ = on_ok(self.game.act(self.game.computer_action()), Cue::Card);
        }
    }

    fn paint(&self, ui: &Ui, layout: &SeatLayout) {
        let scores = self.game.scores();
        let over = self.game.is_hand_over();
        for (seat, score) in scores.iter().enumerate().skip(1) {
            let title = format!("{}    Score: {score}", seat_name(seat));
            let active = self.game.current() == seat && !over;
            layout.paint_seat(ui, seat, &title, self.game.hand(seat).len(), active);
        }
        let stock = self.game.stock_len();
        layout.paint_stock(ui, stock, &format!("Stock: {stock}"));
        if let Some(top) = self.game.top() {
            paint_card_face(ui.painter(), layout.pile, top);
            ui.painter().text(
                layout.pile.center_bottom() + vec2(0.0, 4.0),
                Align2::CENTER_TOP,
                format!("Follow {}", self.game.suit().name()),
                layout.font(),
                ui.visuals().text_color(),
            );
        }
        layout.paint_log(ui, self.game.events().iter().rev().map(describe));
        let your_turn = self.your_turn();
        let hand = self.game.hand(0);
        let pending = self
            .pending_eight
            .and_then(|index| hand.get(index).copied());
        // Raise the cards you can play, or just the eight waiting for a suit.
        let raised = |card| match pending {
            Some(eight) => card == eight,
            None => your_turn && self.game.can_play(card),
        };
        layout.paint_hand(ui, hand, raised, &format!("Your score: {}", scores[0]));
        if let Some(Action::Play { index, .. }) = self.hint()
            && let Some(rect) = layout.hand_card_rect(hand.len(), index, raised(hand[index]))
        {
            paint_hint(ui.painter(), rect);
        }
    }
}

/// A suit's name with a capital letter, for buttons.
const fn suit_title(suit: Suit) -> &'static str {
    match suit {
        Suit::Clubs => "Clubs",
        Suit::Diamonds => "Diamonds",
        Suit::Hearts => "Hearts",
        Suit::Spades => "Spades",
    }
}

impl Game for CrazyEightsGame {
    fn outcome(&self) -> Option<Outcome> {
        if !self.game.is_hand_over() {
            return None;
        }
        self.game
            .events()
            .iter()
            .rev()
            .find_map(|event| match *event {
                Event::HandWon { winner: 0, .. } => Some(Outcome::Won),
                Event::HandWon { .. } => Some(Outcome::Lost),
                Event::Played { .. } | Event::Drew { .. } | Event::Passed { .. } => None,
            })
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed(), self.game.players());
    }

    fn status(&self) -> Cow<'_, str> {
        if self.game.is_hand_over() {
            return Cow::Borrowed("Hand over: press Next hand to keep playing, or New game");
        }
        match self.game.current() {
            0 if self.pending_eight.is_some() => {
                Cow::Borrowed("Name the suit the next player must follow")
            }
            0 if self.game.has_play() => Cow::Borrowed("Your turn: click a raised card to play it"),
            0 if self.game.stock_len() > 0 => Cow::Borrowed("You cannot play: draw from the stock"),
            0 => Cow::Borrowed("You cannot play and the stock is empty: pass"),
            seat => Cow::Owned(format!("{} is playing...", seat_name(seat))),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = SeatLayout::new(area, self.game.players());
        let response = ui.allocate_rect(area, Sense::click());
        let targets = {
            let mut spots = vec![layout.stock.center()];
            spots.extend(hand_spots(
                layout.hand,
                layout.card,
                self.game.hand(0).len(),
            ));
            spots
        };
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            self.handle_click(&layout, press.pos);
        }
        self.run_computers(ui);
        self.paint(ui, &layout);
        let hint = self.hint();
        self.cursor
            .paint(ui, &targets, layout.card.x * 0.5, |index| {
                let Some(hand_index) = index.checked_sub(1) else {
                    let pile = self.game.top().map_or(Cow::Borrowed(""), |top| {
                        let suit = self.game.suit().name();
                        Cow::Owned(format!("; the pile shows the {top}, follow {suit}"))
                    });
                    let hinted = if hint == Some(Action::Draw) {
                        ", hint: draw"
                    } else {
                        ""
                    };
                    return format!("Stock: {} cards{pile}{hinted}", self.game.stock_len());
                };
                // The spots were laid out before this frame's play, so one may be gone.
                let Some(&card) = self.game.hand(0).get(hand_index) else {
                    return String::new();
                };
                let playable = if self.your_turn() && self.game.can_play(card) {
                    ", playable"
                } else {
                    ""
                };
                let hinted = match hint {
                    Some(Action::Play { index, .. }) if index == hand_index => ", hint: play this",
                    Some(Action::Play { .. } | Action::Draw | Action::Pass) | None => "",
                };
                format!("Your {card}{playable}{hinted}")
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::cards::Card;

    use super::*;
    use crate::seat_table::hand_cards;

    fn harness(game: CrazyEightsGame) -> Harness<'static, CrazyEightsGame> {
        Harness::builder()
            .with_size([900.0, 650.0])
            .build_ui_state(|ui, game: &mut CrazyEightsGame| game.ui(ui), game)
    }

    fn click(harness: &mut Harness<'_, CrazyEightsGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    /// A seed whose first hand starts on your turn with a playable card that is not an eight.
    fn seed_with_a_plain_play() -> (u64, usize) {
        (0..500)
            .find_map(|seed| {
                let game = CrazyEights::new(seed, 2).ok()?;
                let index = game
                    .hand(0)
                    .iter()
                    .position(|&card| card.rank() != Rank::Eight && game.can_play(card))?;
                Some((seed, index))
            })
            .expect("some deal has a plain play")
    }

    #[test]
    fn clicking_a_playable_card_plays_it() {
        let (seed, index) = seed_with_a_plain_play();
        let mut harness = harness(CrazyEightsGame::new(seed, 2));
        harness.step();
        let layout = harness.state().layout.clone().expect("laid out");
        let card = harness.state().game.hand(0)[index];

        click(
            &mut harness,
            hand_cards(layout.hand, layout.card, 7)[index].center(),
        );

        assert_eq!(harness.state().game.top(), Some(card));
        assert_eq!(harness.state().game.hand(0).len(), 6);
    }

    #[test]
    fn hint_suggests_the_computers_choice_until_you_act() {
        let (seed, _) = seed_with_a_plain_play();
        let mut harness = harness(CrazyEightsGame::new(seed, 2));
        harness.step();

        harness.get_by_label("Hint").click();
        harness.step();
        let hint = harness.state().hint();
        assert_eq!(hint, Some(harness.state().game.computer_action()));
        let Some(Action::Play { index, .. }) = hint else {
            panic!("a hand with a plain play should play a card, not {hint:?}");
        };
        let layout = harness.state().layout.clone().expect("laid out");
        click(
            &mut harness,
            hand_cards(layout.hand, layout.card, 7)[index].center(),
        );

        assert_eq!(harness.state().game.hand(0).len(), 6);
        assert_eq!(harness.state().hint(), None);
    }

    #[test]
    fn an_eight_waits_for_a_suit_from_the_toolbar() {
        let (seed, index) = (0..2000)
            .find_map(|seed| {
                let game = CrazyEights::new(seed, 2).ok()?;
                let index = game
                    .hand(0)
                    .iter()
                    .position(|card| card.rank() == Rank::Eight)?;
                Some((seed, index))
            })
            .expect("some deal gives you an eight");
        let mut game = CrazyEightsGame::new(seed, 2);
        game.pending_eight = Some(index);
        let mut harness = harness(game);
        harness.step();

        harness.get_by_label("Spades").click();
        harness.step();

        assert_eq!(harness.state().game.suit(), Suit::Spades);
        assert_eq!(
            harness.state().game.top().map(Card::rank),
            Some(Rank::Eight)
        );
        assert_eq!(harness.state().pending_eight, None);
    }

    #[test]
    fn the_computer_plays_its_turn() {
        let (seed, index) = seed_with_a_plain_play();
        let mut game = CrazyEightsGame::new(seed, 2);
        game.act(Action::Play { index, named: None });
        let before = game.game.events().len();
        let mut harness = harness(game);

        for _ in 0..4 {
            harness.step();
            std::thread::sleep(std::time::Duration::from_millis(350));
        }

        assert!(harness.state().game.events().len() > before);
    }

    #[test]
    fn commentary_hides_computer_draws() {
        let card = Card::new(Rank::Four, Suit::Hearts);

        assert_eq!(
            describe(&Event::Drew { player: 0, card }),
            "You drew the 4 of hearts"
        );
        assert_eq!(
            describe(&Event::Drew { player: 1, card }),
            "Computer 1 drew a card"
        );
        assert_eq!(
            describe(&Event::Played {
                player: 2,
                card,
                named: None
            }),
            "Computer 2 played the 4 of hearts"
        );
    }
}
