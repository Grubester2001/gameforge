//! What every poker variant here shares: the chips, the dealer button, hand after hand play,
//! the showdown, the commentary and the computer's betting.
//!
//! Five-Card Draw and Texas Hold 'em each wrap a [`PokerTable`] and add their own cards.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::betting::{Action, BetError, Betting, Event, Options, decide};
use crate::cards::Deck;
use crate::poker::HandValue;
use crate::table::{turned_seat, turned_slice};

/// Why a poker action was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// The bet broke a betting rule.
    #[error(transparent)]
    Bet(#[from] BetError),
    /// The action does not belong to this part of the hand.
    #[error("that is not possible right now")]
    WrongPhase,
    /// Five-Card Draw: swap up to three different cards from your hand.
    #[error("swap up to three different cards")]
    BadDiscard,
    /// The next hand can only start once this one is over.
    #[error("the hand is still being played")]
    HandNotOver,
    /// Only one seat has chips left, or you have none.
    #[error("the game is over")]
    GameOver,
    /// Another player is due to act.
    #[error("it is not your turn")]
    NotYourTurn,
}

/// A choice one player makes at a poker table, sent from their computer to the host's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PokerAction {
    /// Bet, call, check or fold.
    Bet(Action),
    /// Five-Card Draw: swap the cards at these positions in the hand.
    Draw(Vec<usize>),
}

/// Chips, the button and the record of a hand, shared by every poker variant.
#[derive(Debug, Serialize, Deserialize)]
pub struct PokerTable {
    betting: Betting,
    dealer: usize,
    /// Hands turned over at the showdown, by seat.
    shown: Vec<Option<HandValue>>,
    events: Vec<Event>,
    hand_number: u64,
    hand_over: bool,
    #[serde(skip, default = "crate::fresh_rng")]
    pub(crate) rng: StdRng,
}

impl PokerTable {
    /// Seat `players` with `stack` chips each; seat 0 deals the first hand.
    pub(crate) fn new(players: usize, stack: u32, big_blind: u32, seed: u64) -> Self {
        Self {
            betting: Betting::new(players, stack, big_blind),
            // The button moves before every deal, so seat 0 deals the first hand.
            dealer: players - 1,
            shown: vec![None; players],
            events: Vec::new(),
            hand_number: 0,
            hand_over: true,
            rng: StdRng::seed_from_u64(seed),
        }
    }

    /// Check that the next hand may start: this one is over and two seats have chips. A
    /// host out of chips may still deal for the people at its table.
    pub(crate) fn ready_for_next_hand(&self) -> Result<(), PlayError> {
        if !self.hand_over {
            return Err(PlayError::HandNotOver);
        }
        if !self.can_deal() {
            return Err(PlayError::GameOver);
        }
        Ok(())
    }

    /// Start a hand: move the button, clear the record and the bets.
    ///
    /// # Returns
    ///
    /// A freshly shuffled deck.
    pub(crate) fn begin_hand(&mut self) -> Deck {
        self.hand_number += 1;
        self.hand_over = false;
        self.events.clear();
        self.shown.fill(None);
        self.betting.start_hand();
        self.dealer = self.betting.next_with_chips(self.dealer);
        let mut deck = Deck::standard();
        deck.shuffle(&mut self.rng);
        deck
    }

    /// The betting state, to post forced bets and start rounds.
    pub(crate) const fn betting_mut(&mut self) -> &mut Betting {
        &mut self.betting
    }

    /// Record something for the commentary.
    pub(crate) fn log(&mut self, event: Event) {
        self.events.push(event);
    }

    /// Bet for the seat due to act and record it.
    pub(crate) fn act(&mut self, action: Action) -> Result<(), PlayError> {
        let event = self.betting.act(action)?;
        self.events.push(event);
        Ok(())
    }

    /// The seat after the dealer (wrapping), where betting and drawing start.
    pub(crate) fn first_after_button(&self) -> usize {
        (self.dealer + 1) % self.betting.players()
    }

    /// Show down the hands still in (if more than one) by `value`, and pay the pots.
    pub(crate) fn finish(&mut self, value: impl Fn(usize) -> HandValue) {
        if self.betting.in_hand().count() > 1 {
            for seat in self.betting.in_hand() {
                self.shown[seat] = Some(value(seat));
            }
        }
        let won = self.betting.settle(&self.shown, self.dealer);
        self.events.extend(won);
        self.hand_over = true;
    }

    /// The computer's bet from its chance of winning, from `chance` given a fresh seed.
    pub(crate) fn computer_action(&mut self, chance: impl FnOnce(u64) -> f64) -> Option<Action> {
        let options = self.betting.options()?;
        let seed = self.rng.random();
        let big_blind = self.betting.big_blind();
        Some(decide(
            chance(seed),
            options,
            self.betting.pot(),
            big_blind,
            &mut self.rng,
        ))
    }

    /// The table as `seat` sees it, turned so that `seat` becomes seat 0.
    pub(crate) fn view(&self, seat: usize) -> Self {
        let players = self.players();
        Self {
            betting: self.betting.turned(seat),
            dealer: turned_seat(self.dealer, seat, players),
            shown: turned_slice(&self.shown, seat),
            events: self
                .events
                .iter()
                .map(|event| event.turned(seat, players))
                .collect(),
            hand_number: self.hand_number,
            hand_over: self.hand_over,
            rng: crate::fresh_rng(),
        }
    }

    /// Chips, bets and folds at the table.
    #[must_use]
    pub const fn betting(&self) -> &Betting {
        &self.betting
    }

    /// Number of seats.
    #[must_use]
    pub fn players(&self) -> usize {
        self.betting.players()
    }

    /// Chips in the pot.
    #[must_use]
    pub fn pot(&self) -> u32 {
        self.betting.pot()
    }

    /// The seat due to bet, or `None`.
    #[must_use]
    pub const fn current(&self) -> Option<usize> {
        self.betting.current()
    }

    /// What the seat due to bet may do, or `None`.
    #[must_use]
    pub fn options(&self) -> Option<Options> {
        self.betting.options()
    }

    /// The dealer's seat.
    #[must_use]
    pub const fn dealer(&self) -> usize {
        self.dealer
    }

    /// `seat`'s hand if it was turned over at the showdown.
    #[must_use]
    pub fn shown(&self, seat: usize) -> Option<HandValue> {
        self.shown[seat]
    }

    /// What has happened this hand, oldest first.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Hands dealt so far, this one included.
    #[must_use]
    pub const fn hand_number(&self) -> u64 {
        self.hand_number
    }

    /// Whether the pots are paid and the next hand is waiting.
    #[must_use]
    pub const fn is_hand_over(&self) -> bool {
        self.hand_over
    }

    /// Whether two seats still have chips, so another hand can be dealt.
    #[must_use]
    pub fn can_deal(&self) -> bool {
        self.betting.with_chips().nth(1).is_some()
    }

    /// Whether the game has ended: you are out of chips or hold them all.
    #[must_use]
    pub fn is_game_over(&self) -> bool {
        self.hand_over && (self.betting.stack(0) == 0 || self.betting.with_chips().count() < 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_move_the_button_and_wait_for_the_end() {
        let mut table = PokerTable::new(3, 100, 10, 1);

        assert_eq!(table.ready_for_next_hand(), Ok(()));
        let deck = table.begin_hand();

        assert_eq!(deck.len(), 52);
        assert_eq!(table.dealer(), 0);
        assert_eq!(table.first_after_button(), 1);
        assert_eq!(table.ready_for_next_hand(), Err(PlayError::HandNotOver));
    }

    #[test]
    fn an_uncontested_hand_shows_nothing() {
        let mut table = PokerTable::new(2, 100, 10, 1);
        table.begin_hand();
        table.betting_mut().force(0, 10, true);
        table.betting_mut().start_round(1, true);
        table.act(Action::Fold).expect("fold");

        table.finish(|_| unreachable!("nobody shows when everyone else folds"));

        assert!(table.is_hand_over());
        assert_eq!(table.shown(0), None);
        assert_eq!(table.betting().stack(0), 100);
        assert!(!table.is_game_over());
    }

    #[test]
    fn the_game_ends_when_you_are_broke() {
        let mut table = PokerTable::new(2, 10, 10, 1);
        table.begin_hand();
        table.betting_mut().force(0, 10, true);
        table.betting_mut().force(1, 10, true);
        table.betting_mut().start_round(1, true);
        let strong = crate::poker::evaluate(&crate::cards::Deck::standard().cards()[..5])
            .expect("five cards");
        let weak = crate::poker::evaluate(&crate::cards::Deck::standard().cards()[10..15])
            .expect("five cards");

        table.finish(|seat| {
            if seat == 1 {
                strong.max(weak)
            } else {
                strong.min(weak)
            }
        });

        assert!(table.is_game_over());
        assert_eq!(table.ready_for_next_hand(), Err(PlayError::GameOver));
    }
}
