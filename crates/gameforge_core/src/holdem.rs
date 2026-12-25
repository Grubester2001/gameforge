//! Texas Hold 'em rules for 2 to 9 players: blinds, the four betting streets, all-ins and
//! side pots, a showdown, and computer players that bet from simulated odds.
//!
//! Seat 0 is the person at the screen; the others are computer players. The game goes on
//! hand after hand until you run out of chips or win them all.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::betting::{Action, Event, Forced};
use crate::cards::{Card, Deck};
use crate::poker::{EvaluateError, HandValue, Spot, equity, evaluate};
use crate::poker_table::{PlayError, PokerAction, PokerTable};
use crate::table::{HIDDEN, Seated, turned_slice};

/// Fewest seats at the table.
pub const MIN_PLAYERS: usize = 2;

/// Most seats at the table.
pub const MAX_PLAYERS: usize = 9;

/// Chips every seat starts with.
pub const STARTING_STACK: u32 = 1000;

/// The small blind.
pub const SMALL_BLIND: u32 = 5;

/// The big blind, which is also the smallest bet.
pub const BIG_BLIND: u32 = 10;

/// Community cards at the end of a hand.
const BOARD_SIZE: usize = 5;

/// Deals a computer simulates before betting: quick, and accurate to about 2%.
const COMPUTER_SAMPLES: u32 = 3000;

/// Where the hand is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Street {
    /// Two cards each, before any community cards.
    PreFlop,
    /// Three community cards.
    Flop,
    /// Four community cards.
    Turn,
    /// All five community cards.
    River,
    /// The pots are paid; the next hand is waiting.
    HandOver,
}

impl Street {
    /// The street's name in lower case, as in "the flop is dealt".
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::PreFlop => "pre-flop",
            Self::Flop => "flop",
            Self::Turn => "turn",
            Self::River => "river",
            Self::HandOver => "showdown",
        }
    }
}

/// The table could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SetupError {
    /// Hold 'em here seats 2 to 9.
    #[error("Texas Hold 'em needs {MIN_PLAYERS} to {MAX_PLAYERS} players, not {0}")]
    PlayerCount(usize),
}

/// A game of Texas Hold 'em.
#[derive(Debug, Serialize, Deserialize)]
pub struct HoldEm {
    table: PokerTable,
    hole: Vec<[Card; 2]>,
    board: Vec<Card>,
    deck: Deck,
    street: Street,
}

impl HoldEm {
    /// Seat `players` players with [`STARTING_STACK`] chips each and deal the first hand.
    ///
    /// # Arguments
    ///
    /// * `seed` - Seed for shuffling and the computer players' choices.
    /// * `players` - Seats, you included.
    ///
    /// # Errors
    ///
    /// Returns [`SetupError::PlayerCount`] unless `players` is 2 to 9.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::holdem::{HoldEm, Street};
    ///
    /// let game = HoldEm::new(1, 3)?;
    /// assert_eq!(game.street(), Street::PreFlop);
    /// assert_eq!(game.table().pot(), 15, "the blinds are posted");
    /// # Ok::<(), gameforge_core::holdem::SetupError>(())
    /// ```
    pub fn new(seed: u64, players: usize) -> Result<Self, SetupError> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&players) {
            return Err(SetupError::PlayerCount(players));
        }
        let mut game = Self {
            table: PokerTable::new(players, STARTING_STACK, BIG_BLIND, seed),
            hole: Vec::with_capacity(players),
            board: Vec::with_capacity(BOARD_SIZE),
            deck: Deck::standard(),
            street: Street::HandOver,
        };
        game.deal();
        Ok(game)
    }

    /// Shuffle, deal two cards to every seat, post the blinds and start betting.
    fn deal(&mut self) {
        self.deck = self.table.begin_hand();
        self.board.clear();
        // Seats sitting out get cards too, but never show or use them.
        self.hole.clear();
        for _ in 0..self.table.players() {
            let cards = self.deck.deal(2);
            self.hole.push([cards[0], cards[1]]);
        }

        let dealer = self.table.dealer();
        let betting = self.table.betting();
        // Heads-up, the dealer posts the small blind and acts first before the flop.
        let small = if betting.with_chips().count() == 2 {
            dealer
        } else {
            betting.next_with_chips(dealer)
        };
        let big = betting.next_with_chips(small);
        for (seat, blind, amount) in [
            (small, Forced::SmallBlind, SMALL_BLIND),
            (big, Forced::BigBlind, BIG_BLIND),
        ] {
            let posted = amount.min(self.table.betting().stack(seat));
            self.table.betting_mut().force(seat, posted, true);
            self.table.log(Event::Posted {
                seat,
                blind,
                amount: posted,
            });
        }
        self.street = Street::PreFlop;
        let first = (big + 1) % self.table.players();
        self.table.betting_mut().start_round(first, true);
        self.advance();
    }

    /// Deal streets and settle the hand for as long as nobody is due to act.
    fn advance(&mut self) {
        while self.table.current().is_none() && self.street != Street::HandOver {
            if self.table.betting().in_hand().count() < 2 || self.street == Street::River {
                self.table
                    .finish(|seat| seven_card_value(self.hole[seat], &self.board));
                self.street = Street::HandOver;
                continue;
            }
            let (street, cards) = match self.street {
                Street::PreFlop => (Street::Flop, 3),
                Street::Flop => (Street::Turn, 1),
                Street::Turn | Street::River | Street::HandOver => (Street::River, 1),
            };
            // Burn one card, as at a real table, then deal.
            self.deck.draw();
            self.board.extend(self.deck.deal(cards));
            self.street = street;
            self.table.log(Event::Dealt(street));
            let first = self.table.first_after_button();
            self.table.betting_mut().start_round(first, false);
        }
    }

    /// Bet, call, check or fold for the seat due to act.
    ///
    /// Community cards are dealt and the hand is settled as soon as betting allows.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::Bet`] when the action breaks a betting rule or nobody is due.
    pub fn act(&mut self, action: Action) -> Result<(), PlayError> {
        self.table.act(action)?;
        self.advance();
        Ok(())
    }

    /// What the computer due to act would do, judged only from its own cards and the board.
    ///
    /// # Returns
    ///
    /// `None` when nobody is due to act.
    pub fn computer_action(&mut self) -> Option<Action> {
        let seat = self.table.current()?;
        let spot = spot(&self.table, &self.hole[seat], &self.board, seat);
        self.table
            .computer_action(|seed| equity(spot, COMPUTER_SAMPLES, seed).unwrap_or(0.5))
    }

    /// `seat`'s chance of winning against the other seats still in, seen from its own cards.
    ///
    /// The result depends only on what that seat can see and the hand, so asking twice
    /// gives the same number.
    ///
    /// # Arguments
    ///
    /// * `seat` - Whose chance to estimate.
    /// * `samples` - Deals to simulate; more is steadier but slower.
    ///
    /// # Errors
    ///
    /// Returns an error only if the cards are inconsistent, which the rules prevent.
    pub fn equity(&self, seat: usize, samples: u32) -> Result<f64, EvaluateError> {
        let seed = (self.table.hand_number() << 8) | self.board.len() as u64;
        equity(
            spot(&self.table, &self.hole[seat], &self.board, seat),
            samples,
            seed,
        )
    }

    /// Start the next hand once this one is over.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::HandNotOver`] during a hand and [`PlayError::GameOver`] when the
    /// game has ended.
    pub fn next_hand(&mut self) -> Result<(), PlayError> {
        self.table.ready_for_next_hand()?;
        self.deal();
        Ok(())
    }

    /// Chips, the button, the showdown and the commentary.
    #[must_use]
    pub const fn table(&self) -> &PokerTable {
        &self.table
    }

    /// `seat`'s two cards. Show a computer's cards only when the table has them shown.
    #[must_use]
    pub fn hole(&self, seat: usize) -> &[Card; 2] {
        &self.hole[seat]
    }

    /// Community cards dealt so far.
    #[must_use]
    pub fn board(&self) -> &[Card] {
        &self.board
    }

    /// Where the hand is.
    #[must_use]
    pub const fn street(&self) -> Street {
        self.street
    }
}

impl Seated for HoldEm {
    type Action = PokerAction;
    type Refusal = PlayError;

    fn view(&self, seat: usize) -> Self {
        let table = self.table.view(seat);
        // A seat's cards show only to its player, or once turned over at the showdown.
        let hole = turned_slice(&self.hole, seat)
            .into_iter()
            .enumerate()
            .map(|(other, cards)| {
                if other == 0 || table.shown(other).is_some() {
                    cards
                } else {
                    [HIDDEN; 2]
                }
            })
            .collect();
        Self {
            table,
            hole,
            board: self.board.clone(),
            deck: Deck::default(),
            street: self.street,
        }
    }

    fn act(&mut self, seat: usize, action: PokerAction) -> Result<(), PlayError> {
        match action {
            PokerAction::Bet(bet) if self.table.current() == Some(seat) => Self::act(self, bet),
            PokerAction::Bet(_) => Err(PlayError::NotYourTurn),
            PokerAction::Draw(_) => Err(PlayError::WrongPhase),
        }
    }
}

/// What `seat` sees: its cards, the board, and how many others are still in.
fn spot<'a>(table: &PokerTable, hole: &'a [Card], board: &'a [Card], seat: usize) -> Spot<'a> {
    Spot {
        hole,
        board,
        board_size: BOARD_SIZE,
        opponents: table
            .betting()
            .in_hand()
            .filter(|&other| other != seat)
            .count(),
    }
}

/// The best hand from two hole cards and the full board.
fn seven_card_value(hole: [Card; 2], board: &[Card]) -> HandValue {
    let mut cards = [hole[0]; 7];
    cards[..2].copy_from_slice(&hole);
    cards[2..].copy_from_slice(board);
    evaluate(&cards).expect("two hole cards and a full board make seven cards")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_shows_the_board_but_not_the_other_hole_cards() -> Result<(), SetupError> {
        let mut game = HoldEm::new(2, 3)?;
        while game.street() == Street::PreFlop {
            let action = passive(&game);
            HoldEm::act(&mut game, action).expect("legal");
        }

        let view = game.view(1);

        assert_eq!(view.hole(0), game.hole(1));
        assert_eq!(view.hole(1), &[HIDDEN; 2]);
        assert_eq!(view.board(), game.board());
        assert_eq!(view.deck, Deck::default());
        assert_eq!(
            Seated::act(&mut game, 0, PokerAction::Draw(vec![0])),
            Err(PlayError::WrongPhase)
        );
        Ok(())
    }

    /// Check when possible, otherwise call.
    fn passive(game: &HoldEm) -> Action {
        match game.table().options() {
            Some(options) if options.to_call > 0 => Action::Call,
            _ => Action::Check,
        }
    }

    #[test]
    fn seats_must_be_two_to_nine() {
        assert_eq!(HoldEm::new(0, 1).err(), Some(SetupError::PlayerCount(1)));
        assert_eq!(HoldEm::new(0, 10).err(), Some(SetupError::PlayerCount(10)));
        assert!(HoldEm::new(0, 9).is_ok());
    }

    #[test]
    fn blinds_and_first_to_act_follow_the_button() {
        let three = HoldEm::new(3, 3).expect("valid");
        let two = HoldEm::new(3, 2).expect("valid");

        // Three seats: seat 0 deals, 1 and 2 post, and seat 0 acts first.
        assert_eq!(three.table().dealer(), 0);
        assert_eq!(three.table().betting().bet(1), SMALL_BLIND);
        assert_eq!(three.table().betting().bet(2), BIG_BLIND);
        assert_eq!(three.table().current(), Some(0));
        // Heads-up: the dealer posts the small blind and acts first.
        assert_eq!(two.table().betting().bet(0), SMALL_BLIND);
        assert_eq!(two.table().current(), Some(0));
    }

    #[test]
    fn calling_down_deals_every_street_and_shows_down() {
        let mut game = HoldEm::new(5, 3).expect("valid");
        let mut streets = vec![game.street()];

        while game.street() != Street::HandOver {
            game.act(passive(&game)).expect("passive play is legal");
            if streets.last() != Some(&game.street()) {
                streets.push(game.street());
            }
        }

        assert_eq!(
            streets,
            [
                Street::PreFlop,
                Street::Flop,
                Street::Turn,
                Street::River,
                Street::HandOver
            ]
        );
        assert_eq!(game.board().len(), 5);
        assert!((0..3).all(|seat| game.table().shown(seat).is_some()));
        let paid: u32 = (0..3).map(|seat| game.table().betting().stack(seat)).sum();
        assert_eq!(paid, 3 * STARTING_STACK, "no chips are lost");
    }

    #[test]
    fn everyone_folding_ends_the_hand_without_a_showdown() {
        let mut game = HoldEm::new(5, 3).expect("valid");

        game.act(Action::Fold).expect("fold");
        game.act(Action::Fold).expect("fold");

        assert_eq!(game.street(), Street::HandOver);
        assert_eq!(game.board(), []);
        assert!(game.table().shown(2).is_none());
        assert_eq!(
            game.table().betting().stack(2),
            STARTING_STACK + SMALL_BLIND
        );
        assert!(matches!(
            game.table().events().last(),
            Some(Event::Won {
                seat: 2,
                hand: None,
                ..
            })
        ));
        game.next_hand().expect("next hand");
        assert_eq!(game.table().dealer(), 1, "the button moves on");
    }

    #[test]
    fn all_in_runs_out_the_board() {
        let mut game = HoldEm::new(8, 2).expect("valid");

        game.act(Action::RaiseTo(STARTING_STACK)).expect("all in");
        game.act(Action::Call).expect("call");

        assert_eq!(game.street(), Street::HandOver);
        assert_eq!(game.board().len(), 5);
        assert_eq!(game.next_hand().is_err(), game.table().is_game_over());
    }

    #[test]
    fn next_hand_waits_for_the_end() {
        let mut game = HoldEm::new(2, 4).expect("valid");

        assert_eq!(game.next_hand(), Err(PlayError::HandNotOver));
    }

    #[test]
    fn computers_play_whole_games_without_losing_chips() {
        for seed in 0..4 {
            let mut game = HoldEm::new(seed, 4).expect("valid");
            for _ in 0..30 {
                while let Some(action) = game.computer_action() {
                    game.act(action).expect("computers act legally");
                }
                let total: u32 = (0..4).map(|seat| game.table().betting().stack(seat)).sum();
                assert_eq!(total, 4 * STARTING_STACK);
                if game.next_hand().is_err() {
                    break;
                }
            }
        }
    }

    #[test]
    fn equity_is_stable_and_counts_live_opponents() {
        let mut game = HoldEm::new(11, 3).expect("valid");
        let before = game.equity(0, 2000).expect("valid");

        assert_eq!(
            before.to_bits(),
            game.equity(0, 2000).expect("valid").to_bits()
        );
        game.act(Action::Call).expect("call");
        game.act(Action::Fold).expect("fold");
        game.act(Action::Check).expect("check");
        let heads_up = game.equity(0, 2000).expect("valid");
        assert!(heads_up > 0.0 && heads_up <= 1.0);
    }
}
