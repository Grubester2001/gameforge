//! Blackjack rules: a four-deck shoe, a chip bank, hit, stand, double and split, a dealer
//! who stands on every 17, 3 to 2 blackjacks, and a basic-strategy hint.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank, Suit};

/// Decks shuffled together into the shoe.
pub const DECKS: usize = 4;

/// Chips you start with, and get back when you reset a broke bank.
pub const STARTING_BANK: u32 = 1000;

/// Smallest bet, and the step between bets.
pub const MIN_BET: u32 = 10;

/// Most hands you can hold after splitting.
pub const MAX_HANDS: usize = 4;

/// The shoe is reshuffled before a round when fewer cards than this remain.
const RESHUFFLE_BELOW: usize = 60;

const BLACKJACK: u8 = 21;
const DEALER_STANDS: u8 = 17;

/// The best total of `cards`, and whether an Ace still counts as 11 (a "soft" total).
///
/// # Examples
///
/// ```
/// use gameforge_core::blackjack::hand_value;
/// use gameforge_core::cards::{Card, Rank, Suit};
///
/// let soft_17 = [Card::new(Rank::Ace, Suit::Clubs), Card::new(Rank::Six, Suit::Hearts)];
/// assert_eq!(hand_value(&soft_17), (17, true));
/// ```
#[must_use]
pub fn hand_value(cards: &[Card]) -> (u8, bool) {
    let hard: u8 = cards.iter().map(|&card| card_value(card)).sum();
    let has_ace = cards.iter().any(|card| card.rank() == Rank::Ace);
    // One Ace may count 11 instead of 1 when that does not bust the hand.
    if has_ace && hard + 10 <= BLACKJACK {
        (hard + 10, true)
    } else {
        (hard, false)
    }
}

/// A card's hard value: Ace 1, face cards 10, others their number.
const fn card_value(card: Card) -> u8 {
    match card.rank() {
        Rank::Jack | Rank::Queen | Rank::King => 10,
        rank => rank.value(),
    }
}

/// One of your hands and the chips riding on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hand {
    cards: Vec<Card>,
    bet: u32,
    split: bool,
    finished: bool,
}

impl Hand {
    /// The cards, in the order dealt.
    #[must_use]
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// The chips bet on this hand, doubled if you doubled down.
    #[must_use]
    pub const fn bet(&self) -> u32 {
        self.bet
    }

    /// The best total and whether it is soft; see [`hand_value`].
    #[must_use]
    pub fn value(&self) -> (u8, bool) {
        hand_value(&self.cards)
    }

    /// Whether the hand is over 21.
    #[must_use]
    pub fn is_bust(&self) -> bool {
        self.value().0 > BLACKJACK
    }

    /// Whether the hand is a natural: 21 with its first two cards, not after a split.
    #[must_use]
    pub fn is_blackjack(&self) -> bool {
        !self.split && is_natural(&self.cards)
    }
}

/// Whether two cards make 21.
fn is_natural(cards: &[Card]) -> bool {
    cards.len() == 2 && hand_value(cards).0 == BLACKJACK
}

/// What you can do with the active hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Move {
    /// Take another card.
    Hit,
    /// Keep the total and move on.
    Stand,
    /// Double the bet, take exactly one more card, and stand.
    Double,
    /// Split a pair into two hands, matching the bet.
    Split,
}

/// Where the round is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Waiting for a bet; no cards are out.
    Betting,
    /// You are playing your hands; the dealer's second card is face down.
    Playing,
    /// The round is settled; the results are shown until the next bet.
    Settled,
}

/// How one of your hands ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// A natural, paid 3 to 2.
    Blackjack,
    /// Beat the dealer, paid 1 to 1.
    Win,
    /// Tied the dealer; the bet comes back.
    Push,
    /// The dealer finished closer to 21.
    Lose,
    /// Went over 21.
    Bust,
}

impl Outcome {
    /// Chips returned for a hand with `bet` riding on it, the bet included.
    #[must_use]
    pub const fn payout(self, bet: u32) -> u32 {
        match self {
            Self::Blackjack => bet + bet * 3 / 2,
            Self::Win => bet * 2,
            Self::Push => bet,
            Self::Lose | Self::Bust => 0,
        }
    }
}

/// Why an action was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// Bets are placed between rounds only.
    #[error("finish the round before betting again")]
    RoundInProgress,
    /// The bet is below the minimum or not a multiple of it.
    #[error("bets go up in steps of {MIN_BET}")]
    InvalidBet,
    /// The bank does not hold enough chips.
    #[error("you do not have enough chips")]
    NotEnoughChips,
    /// No hand is being played.
    #[error("there is no hand to play")]
    NoHand,
    /// That move does not apply to the active hand.
    #[error("that move is not allowed now")]
    NotAllowed,
}

/// A table of Blackjack: you against the dealer, round after round.
#[derive(Debug, Serialize, Deserialize)]
pub struct Blackjack {
    shoe: Vec<Card>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
    bank: u32,
    hands: Vec<Hand>,
    active: usize,
    dealer: Vec<Card>,
    phase: Phase,
    results: Vec<Outcome>,
}

impl Blackjack {
    /// Open a table with a freshly shuffled shoe and [`STARTING_BANK`] chips.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::blackjack::{Blackjack, Phase, STARTING_BANK};
    ///
    /// let mut table = Blackjack::new(1);
    /// table.deal(50)?;
    /// assert!(table.bank() <= STARTING_BANK);
    /// assert_ne!(table.phase(), Phase::Betting);
    /// # Ok::<(), gameforge_core::blackjack::PlayError>(())
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut table = Self {
            shoe: Vec::new(),
            rng: StdRng::seed_from_u64(seed),
            bank: STARTING_BANK,
            hands: Vec::new(),
            active: 0,
            dealer: Vec::new(),
            phase: Phase::Betting,
            results: Vec::new(),
        };
        table.reshuffle();
        table
    }

    fn reshuffle(&mut self) {
        let suits: Vec<Suit> = Suit::ALL.iter().copied().cycle().take(4 * DECKS).collect();
        self.shoe = Deck::from_suits(&suits).cards().to_vec();
        self.shoe.shuffle(&mut self.rng);
    }

    /// Chips not riding on a hand.
    #[must_use]
    pub const fn bank(&self) -> u32 {
        self.bank
    }

    /// Where the round is.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// Your hands, more than one after a split.
    #[must_use]
    pub fn hands(&self) -> &[Hand] {
        &self.hands
    }

    /// Index of the hand being played.
    #[must_use]
    pub const fn active(&self) -> usize {
        self.active
    }

    /// The dealer's cards; while you play, only the first is face up.
    #[must_use]
    pub fn dealer(&self) -> &[Card] {
        &self.dealer
    }

    /// How each hand ended, once the round is settled.
    #[must_use]
    pub fn results(&self) -> &[Outcome] {
        &self.results
    }

    /// Cards left in the shoe.
    #[must_use]
    pub fn shoe_len(&self) -> usize {
        self.shoe.len()
    }

    /// Whether you are out of chips for even the smallest bet.
    #[must_use]
    pub fn is_broke(&self) -> bool {
        self.phase != Phase::Playing && self.bank < MIN_BET
    }

    /// Refill the bank to [`STARTING_BANK`] and clear the table.
    pub fn reset_bank(&mut self) {
        self.bank = STARTING_BANK;
        self.hands.clear();
        self.dealer.clear();
        self.results.clear();
        self.phase = Phase::Betting;
    }

    /// Bet `bet` chips and deal a round. A natural on either side settles it at once.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::RoundInProgress`] while hands are being played,
    /// [`PlayError::InvalidBet`] unless the bet is a positive multiple of [`MIN_BET`], or
    /// [`PlayError::NotEnoughChips`] if the bank cannot cover it.
    pub fn deal(&mut self, bet: u32) -> Result<(), PlayError> {
        if self.phase == Phase::Playing {
            return Err(PlayError::RoundInProgress);
        }
        if bet == 0 || !bet.is_multiple_of(MIN_BET) {
            return Err(PlayError::InvalidBet);
        }
        if bet > self.bank {
            return Err(PlayError::NotEnoughChips);
        }
        if self.shoe.len() < RESHUFFLE_BELOW {
            self.reshuffle();
        }
        self.bank -= bet;
        // Deal as at a real table: you, the dealer, you, the dealer.
        let [yours, dealers, your_second, dealers_second] = std::array::from_fn(|_| self.draw());
        self.dealer = vec![dealers, dealers_second];
        let hand = Hand {
            cards: vec![yours, your_second],
            bet,
            split: false,
            finished: false,
        };
        self.hands = vec![hand];
        self.active = 0;
        self.results.clear();
        self.phase = Phase::Playing;
        // The dealer checks for a natural before you play; your own natural also ends it.
        if is_natural(&self.dealer) || self.hands[0].is_blackjack() {
            self.settle();
        }
        Ok(())
    }

    fn draw(&mut self) -> Card {
        if self.shoe.is_empty() {
            self.reshuffle();
        }
        // A freshly built shoe holds DECKS * 52 cards, so it is never empty here.
        self.shoe.pop().expect("a reshuffled shoe has cards")
    }

    /// Whether `action` is allowed for the active hand right now.
    #[must_use]
    pub fn can(&self, action: Move) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        let Some(hand) = self.hands.get(self.active) else {
            return false;
        };
        let opening = hand.cards.len() == 2;
        let affordable = self.bank >= hand.bet;
        match action {
            Move::Hit | Move::Stand => true,
            Move::Double => opening && affordable,
            Move::Split => {
                opening
                    && affordable
                    && self.hands.len() < MAX_HANDS
                    && hand.cards[0].rank() == hand.cards[1].rank()
            }
        }
    }

    /// Play `action` on the active hand.
    ///
    /// A hand that reaches 21, busts or doubles finishes by itself. When every hand is
    /// finished, the dealer plays and the round is settled.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::NoHand`] outside a round, or [`PlayError::NotAllowed`] when the
    /// move does not apply (see [`Self::can`]).
    pub fn act(&mut self, action: Move) -> Result<(), PlayError> {
        if self.phase != Phase::Playing {
            return Err(PlayError::NoHand);
        }
        if !self.can(action) {
            return Err(PlayError::NotAllowed);
        }
        let index = self.active;
        match action {
            Move::Hit => {
                let card = self.draw();
                self.hands[index].cards.push(card);
            }
            Move::Stand => self.hands[index].finished = true,
            Move::Double => {
                let card = self.draw();
                let hand = &mut self.hands[index];
                self.bank -= hand.bet;
                hand.bet *= 2;
                hand.cards.push(card);
                hand.finished = true;
            }
            Move::Split => self.split(index),
        }
        self.advance();
        Ok(())
    }

    fn split(&mut self, index: usize) {
        let bet = self.hands[index].bet;
        self.bank -= bet;
        let moved = self.hands[index].cards.pop();
        let first_card = self.draw();
        let second_card = self.draw();
        let first = &mut self.hands[index];
        first.split = true;
        first.cards.push(first_card);
        let aces = first.cards[0].rank() == Rank::Ace;
        // Split Aces get one card each and no more.
        first.finished = aces;
        let second = Hand {
            cards: moved.into_iter().chain([second_card]).collect(),
            bet,
            split: true,
            finished: aces,
        };
        self.hands.insert(index + 1, second);
    }

    /// Finish hands at 21 or over, move to the next unfinished hand, and settle when none is
    /// left.
    fn advance(&mut self) {
        for hand in &mut self.hands {
            if hand.value().0 >= BLACKJACK {
                hand.finished = true;
            }
        }
        match self.hands.iter().position(|hand| !hand.finished) {
            Some(next) => self.active = next,
            None => self.settle(),
        }
    }

    /// Let the dealer draw to 17 if any hand is still live, then pay every hand.
    fn settle(&mut self) {
        let dealer_natural = is_natural(&self.dealer);
        let live = self
            .hands
            .iter()
            .any(|hand| !hand.is_bust() && !hand.is_blackjack());
        if live && !dealer_natural {
            while hand_value(&self.dealer).0 < DEALER_STANDS {
                let card = self.draw();
                self.dealer.push(card);
            }
        }
        let dealer_total = hand_value(&self.dealer).0;
        self.results = self
            .hands
            .iter()
            .map(|hand| outcome(hand, dealer_total, dealer_natural))
            .collect();
        self.bank += self
            .hands
            .iter()
            .zip(&self.results)
            .map(|(hand, outcome)| outcome.payout(hand.bet))
            .sum::<u32>();
        self.phase = Phase::Settled;
    }

    /// The basic-strategy move for the active hand against the dealer's face-up card, for
    /// four or more decks with the dealer standing on soft 17.
    ///
    /// # Returns
    ///
    /// `None` outside a round.
    #[must_use]
    pub fn hint(&self) -> Option<Move> {
        if self.phase != Phase::Playing {
            return None;
        }
        let hand = self.hands.get(self.active)?;
        let upcard = self.dealer.first()?;
        // The dealer's Ace counts 11 here, so 2 to 11 covers every face-up card.
        let up = match card_value(*upcard) {
            1 => 11,
            value => value,
        };
        let pair = hand.cards.len() == 2 && hand.cards[0].rank() == hand.cards[1].rank();
        if pair && self.can(Move::Split) && split_pair(card_value(hand.cards[0]), up) {
            return Some(Move::Split);
        }
        let (total, soft) = hand.value();
        let choice = if soft {
            soft_total(total, up)
        } else {
            hard_total(total, up)
        };
        Some(match choice {
            Move::Double if !self.can(Move::Double) => {
                // Without the chips or the first two cards, soft 18 stands; others hit.
                if soft && total == 18 {
                    Move::Stand
                } else {
                    Move::Hit
                }
            }
            other => other,
        })
    }
}

/// How `hand` fares against a dealer who finished on `dealer_total`.
fn outcome(hand: &Hand, dealer_total: u8, dealer_natural: bool) -> Outcome {
    if hand.is_blackjack() {
        return if dealer_natural {
            Outcome::Push
        } else {
            Outcome::Blackjack
        };
    }
    let total = hand.value().0;
    if total > BLACKJACK {
        Outcome::Bust
    } else if dealer_natural || (dealer_total <= BLACKJACK && dealer_total > total) {
        Outcome::Lose
    } else if dealer_total == total {
        Outcome::Push
    } else {
        Outcome::Win
    }
}

/// Whether basic strategy splits a pair of `value` against dealer card `up` (2 to 11).
const fn split_pair(value: u8, up: u8) -> bool {
    match value {
        1 | 8 => true,
        9 => !matches!(up, 7 | 10 | 11),
        7 | 2 | 3 => up <= 7,
        6 => up <= 6,
        4 => matches!(up, 5 | 6),
        _ => false,
    }
}

/// Basic strategy for a soft `total` against dealer card `up`.
const fn soft_total(total: u8, up: u8) -> Move {
    match total {
        19.. => Move::Stand,
        18 => match up {
            3..=6 => Move::Double,
            2 | 7 | 8 => Move::Stand,
            _ => Move::Hit,
        },
        17 if up >= 3 && up <= 6 => Move::Double,
        15 | 16 if up >= 4 && up <= 6 => Move::Double,
        13 | 14 if up == 5 || up == 6 => Move::Double,
        _ => Move::Hit,
    }
}

/// Basic strategy for a hard `total` against dealer card `up`.
const fn hard_total(total: u8, up: u8) -> Move {
    match total {
        17.. => Move::Stand,
        13..=16 if up <= 6 => Move::Stand,
        12 if up >= 4 && up <= 6 => Move::Stand,
        11 if up <= 10 => Move::Double,
        10 if up <= 9 => Move::Double,
        9 if up >= 3 && up <= 6 => Move::Double,
        _ => Move::Hit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank) -> Card {
        Card::new(rank, Suit::Spades)
    }

    /// A table mid-round with your `cards` against the dealer's, and `shoe` to draw from
    /// (next card last).
    fn rigged(cards: &[Rank], dealer: &[Rank], shoe: &[Rank]) -> Blackjack {
        let mut table = Blackjack::new(0);
        table.bank = STARTING_BANK - 100;
        table.hands = vec![Hand {
            cards: cards.iter().map(|&rank| card(rank)).collect(),
            bet: 100,
            split: false,
            finished: false,
        }];
        table.dealer = dealer.iter().map(|&rank| card(rank)).collect();
        table.shoe = shoe.iter().map(|&rank| card(rank)).collect();
        table.phase = Phase::Playing;
        table
    }

    #[test]
    fn aces_count_eleven_unless_that_busts() {
        assert_eq!(hand_value(&[card(Rank::Ace), card(Rank::King)]), (21, true));
        assert_eq!(
            hand_value(&[card(Rank::Ace), card(Rank::Ace), card(Rank::Nine)]),
            (21, true)
        );
        assert_eq!(
            hand_value(&[card(Rank::Ace), card(Rank::Six), card(Rank::Nine)]),
            (16, false)
        );
        assert_eq!(
            hand_value(&[card(Rank::Queen), card(Rank::Jack), card(Rank::Two)]),
            (22, false)
        );
    }

    #[test]
    fn bets_are_checked() {
        let mut table = Blackjack::new(1);

        assert_eq!(table.deal(0), Err(PlayError::InvalidBet));
        assert_eq!(table.deal(15), Err(PlayError::InvalidBet));
        assert_eq!(
            table.deal(STARTING_BANK + 10),
            Err(PlayError::NotEnoughChips)
        );
        table.deal(100).expect("deal");
        if table.phase() == Phase::Playing {
            assert_eq!(table.deal(100), Err(PlayError::RoundInProgress));
        }
    }

    #[test]
    fn the_dealer_draws_to_seventeen_and_can_beat_you() {
        let mut table = rigged(
            &[Rank::King, Rank::Nine],
            &[Rank::Ten, Rank::Six],
            &[Rank::Three, Rank::Five],
        );

        table.act(Move::Stand).expect("stand");

        // The dealer's 16 draws the 5 for 21, beating your 19.
        assert_eq!(table.phase(), Phase::Settled);
        assert_eq!(hand_value(table.dealer()).0, 21);
        assert_eq!(table.results(), [Outcome::Lose]);
        assert_eq!(table.bank(), STARTING_BANK - 100);
    }

    #[test]
    fn the_dealer_busting_pays_one_to_one() {
        let mut table = rigged(
            &[Rank::King, Rank::Two],
            &[Rank::Ten, Rank::Six],
            &[Rank::King],
        );

        table.act(Move::Stand).expect("stand");

        assert_eq!(table.results(), [Outcome::Win]);
        assert_eq!(table.bank(), STARTING_BANK + 100);
    }

    #[test]
    fn the_dealer_stands_on_soft_seventeen() {
        let mut table = rigged(
            &[Rank::King, Rank::Seven],
            &[Rank::Ace, Rank::Six],
            &[Rank::Five],
        );

        table.act(Move::Stand).expect("stand");

        assert_eq!(table.dealer().len(), 2);
        assert_eq!(table.results(), [Outcome::Push]);
        assert_eq!(table.bank(), STARTING_BANK);
    }

    #[test]
    fn busting_loses_without_the_dealer_drawing() {
        let mut table = rigged(
            &[Rank::King, Rank::Six],
            &[Rank::Ten, Rank::Two],
            &[Rank::Nine, Rank::Queen],
        );

        table.act(Move::Hit).expect("hit");

        assert_eq!(table.results(), [Outcome::Bust]);
        assert_eq!(table.dealer().len(), 2);
    }

    #[test]
    fn doubling_takes_one_card_and_doubles_the_stake() {
        let mut table = rigged(
            &[Rank::Six, Rank::Five],
            &[Rank::Ten, Rank::Seven],
            &[Rank::Ten],
        );

        table.act(Move::Double).expect("double");

        assert_eq!(table.hands()[0].bet(), 200);
        assert_eq!(table.results(), [Outcome::Win]);
        assert_eq!(table.bank(), STARTING_BANK + 200);
    }

    #[test]
    fn splitting_makes_two_hands_and_split_aces_take_one_card() {
        let mut table = rigged(
            &[Rank::Ace, Rank::Ace],
            &[Rank::Ten, Rank::Seven],
            &[Rank::Two, Rank::Nine, Rank::King],
        );

        table.act(Move::Split).expect("split");

        assert_eq!(table.hands().len(), 2);
        assert_eq!(table.phase(), Phase::Settled, "split aces finish at once");
        // 21 after a split is not a blackjack: it wins 1 to 1.
        assert_eq!(table.results(), [Outcome::Win, Outcome::Win]);
        assert_eq!(table.bank(), STARTING_BANK + 200);
    }

    #[test]
    fn a_natural_pays_three_to_two_and_settles_at_once() {
        let mut table = Blackjack::new(0);
        // Next cards: you Ace, dealer 9, you King, dealer 7 (popped from the end).
        table.shoe = [Rank::Two, Rank::Seven, Rank::King, Rank::Nine, Rank::Ace]
            .iter()
            .map(|&rank| card(rank))
            .collect();
        table
            .shoe
            .splice(0..0, std::iter::repeat_n(card(Rank::Two), RESHUFFLE_BELOW));

        table.deal(100).expect("deal");

        assert_eq!(table.phase(), Phase::Settled);
        assert_eq!(table.results(), [Outcome::Blackjack]);
        assert_eq!(table.bank(), STARTING_BANK + 150);
    }

    #[test]
    fn moves_need_the_right_cards_and_chips() {
        let mut table = rigged(&[Rank::Eight, Rank::Eight], &[Rank::Ten, Rank::Seven], &[]);
        assert!(table.can(Move::Split));
        assert!(table.can(Move::Double));

        table.bank = 50;
        assert!(!table.can(Move::Split));
        assert!(!table.can(Move::Double));
        assert_eq!(table.act(Move::Double), Err(PlayError::NotAllowed));
    }

    #[test]
    fn hints_follow_basic_strategy() {
        let hint = |cards: &[Rank], up: Rank| rigged(cards, &[up, Rank::Two], &[]).hint();

        assert_eq!(
            hint(&[Rank::Eight, Rank::Eight], Rank::Ace),
            Some(Move::Split)
        );
        assert_eq!(hint(&[Rank::Ten, Rank::Ten], Rank::Six), Some(Move::Stand));
        assert_eq!(
            hint(&[Rank::Six, Rank::Five], Rank::King),
            Some(Move::Double)
        );
        assert_eq!(hint(&[Rank::Ten, Rank::Six], Rank::Seven), Some(Move::Hit));
        assert_eq!(hint(&[Rank::Ten, Rank::Two], Rank::Five), Some(Move::Stand));
        assert_eq!(hint(&[Rank::Ace, Rank::Seven], Rank::Nine), Some(Move::Hit));
        assert_eq!(
            hint(&[Rank::Ace, Rank::Six], Rank::Four),
            Some(Move::Double)
        );
        assert_eq!(
            hint(&[Rank::Five, Rank::Five], Rank::Six),
            Some(Move::Double)
        );
    }

    #[test]
    fn many_rounds_keep_chips_consistent() {
        let mut table = Blackjack::new(7);
        for _ in 0..500 {
            if table.is_broke() {
                table.reset_bank();
            }
            table.deal(MIN_BET).expect("deal");
            while let Some(action) = table.hint() {
                table.act(action).expect("hints are legal");
            }
            assert_eq!(table.phase(), Phase::Settled);
            assert_eq!(table.results().len(), table.hands().len());
        }
    }
}
