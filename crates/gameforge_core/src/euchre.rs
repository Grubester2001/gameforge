//! Euchre for four players in two partnerships: a 24-card deck, the bowers, ordering up or
//! naming trump, going alone, and a game to 10 points.
//!
//! You (seat 0) partner the computer across the table (seat 2) against the computers on your
//! left and right (seats 1 and 3). Play moves to the left; see [`crate::tricks`].

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Rank, Suit};
use crate::tricks::{Follow, PLAYERS, Play, Trick, partner, team};

/// Cards dealt to each player.
pub const HAND_SIZE: usize = 5;

/// The first team to reach this many points wins.
pub const GAME_TARGET: u8 = 10;

/// Teams at the table: yours (0) and theirs (1).
pub const TEAMS: usize = 2;

/// The ranks in a Euchre deck, Nine up to Ace.
const RANKS: [Rank; 6] = [
    Rank::Nine,
    Rank::Ten,
    Rank::Jack,
    Rank::Queen,
    Rank::King,
    Rank::Ace,
];

/// Cards in a Euchre deck.
const DECK_SIZE: usize = RANKS.len() * 4;

/// Tricks in a hand.
const TRICKS: u8 = 5;

/// Tricks the makers need to score.
const TRICKS_TO_MAKE: u8 = 3;

/// A computer calls trump with a hand worth at least this much (see [`hand_value`]).
const CALL_VALUE: f32 = 5.0;

/// A computer goes alone with a hand worth at least this much.
const ALONE_VALUE: f32 = 8.5;

/// Where the game is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// First round of calling: each player may order the dealer to pick up the turned card,
    /// making its suit trump.
    OrderingUp,
    /// Second round, after the turned card is refused: each player may name another suit.
    /// The dealer may not pass.
    Naming,
    /// You dealt and picked up the turned card: choose a card to discard.
    Discarding,
    /// Tricks are being played.
    Playing,
    /// The hand is scored; the next one is waiting.
    HandOver,
    /// A team reached 10 points.
    GameOver,
}

/// A decision while trump is being called.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Call {
    /// Leave the choice to the next player.
    Pass,
    /// Make `suit` trump, playing alone if `alone`, while the partner sits out.
    Trump {
        /// The trump suit: the turned card's in the first round, another in the second.
        suit: Suit,
        /// Whether to play without the partner, for more points.
        alone: bool,
    },
}

/// Why an action was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// The action does not belong to the current phase.
    #[error("that is not possible right now")]
    WrongPhase,
    /// The card is not in the hand.
    #[error("you do not hold that card")]
    NotHeld,
    /// The action breaks a rule; the text says which.
    #[error("{0}")]
    Illegal(&'static str),
}

/// How a hand was scored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandResult {
    /// The team that chose trump.
    pub makers: usize,
    /// Tricks the makers took.
    pub maker_tricks: u8,
    /// The team that scored: the makers, or the defenders when the makers were euchred.
    pub scorers: usize,
    /// Points scored.
    pub points: u8,
}

impl HandResult {
    /// Whether the makers took fewer than three tricks.
    #[must_use]
    pub const fn euchred(&self) -> bool {
        self.makers != self.scorers
    }
}

/// A game of Euchre: hands are played until a team reaches 10 points.
#[derive(Debug, Serialize, Deserialize)]
pub struct Euchre {
    hands: [Vec<Card>; PLAYERS],
    /// The card turned up after the deal.
    upcard: Card,
    trump: Option<Suit>,
    /// The seat that chose trump.
    maker: Option<usize>,
    alone: bool,
    trick: Vec<Play>,
    last_trick: Option<Trick>,
    current: usize,
    dealer: usize,
    tricks_won: [u8; TEAMS],
    scores: [u8; TEAMS],
    /// Every card played this hand, for the computer's reasoning.
    played: Vec<Card>,
    phase: Phase,
    last_result: Option<HandResult>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Euchre {
    /// Start a game and deal the first hand. The seat on your right deals, so you call
    /// first.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::euchre::{Euchre, Phase};
    ///
    /// let game = Euchre::new(1);
    /// assert_eq!(game.hand(0).len(), 5);
    /// assert_eq!(game.phase(), Phase::OrderingUp);
    /// assert_eq!(game.current(), 0);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            hands: Default::default(),
            upcard: Card::new(Rank::Nine, Suit::Clubs),
            trump: None,
            maker: None,
            alone: false,
            trick: Vec::with_capacity(PLAYERS),
            last_trick: None,
            current: 0,
            dealer: PLAYERS - 1,
            tricks_won: [0; TEAMS],
            scores: [0; TEAMS],
            played: Vec::with_capacity(DECK_SIZE),
            phase: Phase::OrderingUp,
            last_result: None,
            rng: StdRng::seed_from_u64(seed),
        };
        game.deal();
        game
    }

    fn deal(&mut self) {
        let mut deck: Vec<Card> = Suit::ALL
            .iter()
            .flat_map(|&suit| RANKS.map(|rank| Card::new(rank, suit)))
            .collect();
        deck.shuffle(&mut self.rng);
        // `as_chunks` views the deck as five-card arrays, like slicing deck[0:5], ..., and
        // returns the leftover cards separately.
        let (chunks, _) = deck.as_chunks::<HAND_SIZE>();
        for (hand, cards) in self.hands.iter_mut().zip(chunks) {
            *hand = cards.to_vec();
            sort_hand(hand, None);
        }
        self.upcard = deck[PLAYERS * HAND_SIZE];
        self.trump = None;
        self.maker = None;
        self.alone = false;
        self.trick.clear();
        self.last_trick = None;
        self.tricks_won = [0; TEAMS];
        self.played.clear();
        self.current = (self.dealer + 1) % PLAYERS;
        self.phase = Phase::OrderingUp;
    }

    /// Deal the next hand after one is scored. The deal passes to the left.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] unless the last hand is over and the game is not.
    pub fn next_hand(&mut self) -> Result<(), PlayError> {
        if self.phase != Phase::HandOver {
            return Err(PlayError::WrongPhase);
        }
        self.dealer = (self.dealer + 1) % PLAYERS;
        self.deal();
        Ok(())
    }

    /// The cards in `seat`'s hand: sorted by suit, with trump last once it is chosen.
    ///
    /// # Panics
    ///
    /// Panics if `seat` is 4 or more.
    #[must_use]
    pub fn hand(&self, seat: usize) -> &[Card] {
        &self.hands[seat]
    }

    /// The card turned up after the deal.
    #[must_use]
    pub const fn upcard(&self) -> Card {
        self.upcard
    }

    /// The trump suit, once chosen.
    #[must_use]
    pub const fn trump(&self) -> Option<Suit> {
        self.trump
    }

    /// The seat that chose trump.
    #[must_use]
    pub const fn maker(&self) -> Option<usize> {
        self.maker
    }

    /// Whether the maker is playing alone.
    #[must_use]
    pub const fn alone(&self) -> bool {
        self.alone
    }

    /// Whether `seat` sits out this hand because its partner went alone.
    #[must_use]
    pub fn sits_out(&self, seat: usize) -> bool {
        self.alone && self.maker.map(partner) == Some(seat)
    }

    /// The cards played to the current trick, with their seats.
    #[must_use]
    pub fn trick(&self) -> &[Play] {
        &self.trick
    }

    /// The most recently completed trick this hand.
    #[must_use]
    pub const fn last_trick(&self) -> Option<&Trick> {
        self.last_trick.as_ref()
    }

    /// The seat whose turn it is to call, discard or play.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// The seat that dealt this hand.
    #[must_use]
    pub const fn dealer(&self) -> usize {
        self.dealer
    }

    /// Where the game is.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// Tricks each team has taken this hand: yours first.
    #[must_use]
    pub const fn tricks_won(&self) -> &[u8; TEAMS] {
        &self.tricks_won
    }

    /// Each team's score: yours first.
    #[must_use]
    pub const fn scores(&self) -> &[u8; TEAMS] {
        &self.scores
    }

    /// How the last hand was scored, once a hand is over.
    #[must_use]
    pub const fn last_result(&self) -> Option<&HandResult> {
        self.last_result.as_ref()
    }

    /// The team that won, once the game is over: 0 for yours, 1 for theirs.
    #[must_use]
    pub fn winning_team(&self) -> Option<usize> {
        (self.phase == Phase::GameOver).then(|| usize::from(self.scores[1] > self.scores[0]))
    }

    /// The next seat to the left of `seat` that is playing this hand.
    fn next_seat(&self, seat: usize) -> usize {
        let next = (seat + 1) % PLAYERS;
        if self.sits_out(next) {
            (next + 1) % PLAYERS
        } else {
            next
        }
    }

    /// Make a decision for the current seat while trump is being called.
    ///
    /// In the first round a call must name the turned card's suit, and the dealer then picks
    /// that card up and discards (you choose with [`Self::discard`]; a computer dealer
    /// discards at once). If all four pass, the turned card is refused and the second round
    /// starts, where any other suit may be named and the dealer must name one.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] outside the calling, or [`PlayError::Illegal`] for a
    /// suit that may not be named now or a pass by the dealer in the second round.
    pub fn call(&mut self, call: Call) -> Result<(), PlayError> {
        let first_round = match self.phase {
            Phase::OrderingUp => true,
            Phase::Naming => false,
            _ => return Err(PlayError::WrongPhase),
        };
        let Call::Trump { suit, alone } = call else {
            if self.current != self.dealer {
                self.current = (self.current + 1) % PLAYERS;
            } else if first_round {
                self.phase = Phase::Naming;
                self.current = (self.dealer + 1) % PLAYERS;
            } else {
                return Err(PlayError::Illegal("the dealer must name trump"));
            }
            return Ok(());
        };
        if first_round && suit != self.upcard.suit() {
            return Err(PlayError::Illegal(
                "in the first round only the turned card's suit can be trump",
            ));
        }
        if !first_round && suit == self.upcard.suit() {
            return Err(PlayError::Illegal("the refused suit cannot be named"));
        }
        self.trump = Some(suit);
        self.maker = Some(self.current);
        self.alone = alone;
        if first_round && !self.sits_out(self.dealer) {
            self.hands[self.dealer].push(self.upcard);
            if self.dealer == 0 {
                self.current = 0;
                self.phase = Phase::Discarding;
                return Ok(());
            }
            if let Some(card) = discard_choice(&self.hands[self.dealer], suit) {
                self.hands[self.dealer].retain(|&held| held != card);
            }
        }
        self.start_play();
        Ok(())
    }

    /// Discard `card` after picking up the turned card as dealer.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] unless you are discarding, or
    /// [`PlayError::NotHeld`] for a card you do not hold.
    pub fn discard(&mut self, card: Card) -> Result<(), PlayError> {
        if self.phase != Phase::Discarding {
            return Err(PlayError::WrongPhase);
        }
        let hand = &mut self.hands[self.current];
        let Some(index) = hand.iter().position(|&held| held == card) else {
            return Err(PlayError::NotHeld);
        };
        hand.remove(index);
        self.start_play();
        Ok(())
    }

    fn start_play(&mut self) {
        for hand in &mut self.hands {
            sort_hand(hand, self.trump);
        }
        self.phase = Phase::Playing;
        self.current = self.next_seat(self.dealer);
    }

    /// The computer's decision for the current seat while trump is being called.
    ///
    /// It values each possible trump suit by its bowers, trumps, side Aces and voids (in the
    /// first round counting the turned card for its own team's dealer and against an
    /// opponent's), calls the best one worth enough, and goes alone with a very strong hand.
    /// A dealer stuck in the second round names its best suit.
    ///
    /// # Returns
    ///
    /// `None` outside the calling.
    #[must_use]
    pub fn computer_call(&self) -> Option<Call> {
        let seat = self.current;
        let hand = &self.hands[seat];
        let (suit, value) = match self.phase {
            Phase::OrderingUp => {
                let suit = self.upcard.suit();
                let value = if seat == self.dealer {
                    let mut picked = hand.clone();
                    picked.push(self.upcard);
                    if let Some(card) = discard_choice(&picked, suit) {
                        picked.retain(|&held| held != card);
                    }
                    hand_value(&picked, suit)
                } else {
                    let turned = card_value(self.upcard, suit) * 0.5;
                    let ours = team(seat) == team(self.dealer);
                    hand_value(hand, suit) + if ours { turned } else { -turned }
                };
                (suit, value)
            }
            Phase::Naming => Suit::ALL
                .iter()
                .filter(|&&suit| suit != self.upcard.suit())
                .map(|&suit| (suit, hand_value(hand, suit)))
                .max_by(|a, b| a.1.total_cmp(&b.1))?,
            _ => return None,
        };
        let stuck = self.phase == Phase::Naming && seat == self.dealer;
        if value < CALL_VALUE && !stuck {
            return Some(Call::Pass);
        }
        Some(Call::Trump {
            suit,
            alone: value >= ALONE_VALUE,
        })
    }

    /// The card the computer would discard from your hand after you pick up as dealer.
    ///
    /// # Returns
    ///
    /// `None` unless you are discarding.
    #[must_use]
    pub fn computer_discard(&self) -> Option<Card> {
        if self.phase != Phase::Discarding {
            return None;
        }
        discard_choice(&self.hands[self.current], self.trump?)
    }

    /// Whether the current player may play `card` now, and if not, why.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] outside the play, [`PlayError::NotHeld`] for a card
    /// not in the hand, or [`PlayError::Illegal`] when the led suit could be followed. The
    /// left bower belongs to the trump suit.
    pub fn check(&self, card: Card) -> Result<(), PlayError> {
        let (Phase::Playing, Some(trump)) = (self.phase, self.trump) else {
            return Err(PlayError::WrongPhase);
        };
        let hand = &self.hands[self.current];
        if !hand.contains(&card) {
            return Err(PlayError::NotHeld);
        }
        let Some(&(_, led)) = self.trick.first() else {
            return Ok(());
        };
        let led = effective_suit(led, trump);
        let can_follow = hand.iter().any(|&held| effective_suit(held, trump) == led);
        if effective_suit(card, trump) != led && can_follow {
            return Err(PlayError::Illegal(
                "you must follow the suit that was led (the left bower is a trump)",
            ));
        }
        Ok(())
    }

    /// Whether the current player may play `card` now.
    #[must_use]
    pub fn is_legal(&self, card: Card) -> bool {
        self.check(card).is_ok()
    }

    /// Play `card` for the current seat. The last card of a trick completes it, and the
    /// fifth trick scores the hand.
    ///
    /// # Errors
    ///
    /// Returns the reason from [`Self::check`] when the card may not be played.
    pub fn play(&mut self, card: Card) -> Result<(), PlayError> {
        self.check(card)?;
        let Some(trump) = self.trump else {
            return Err(PlayError::WrongPhase);
        };
        let seat = self.current;
        self.hands[seat].retain(|&held| held != card);
        self.trick.push((seat, card));
        self.played.push(card);
        if self.trick.len() < self.seats_playing() {
            self.current = self.next_seat(seat);
            return Ok(());
        }
        let led = effective_suit(self.trick[0].1, trump);
        let trick = Trick::close(&mut self.trick, |card| strength(card, trump, led));
        self.tricks_won[team(trick.winner)] += 1;
        self.current = trick.winner;
        self.last_trick = Some(trick);
        if self.tricks_won.iter().sum::<u8>() == TRICKS {
            self.score_hand();
        }
        Ok(())
    }

    /// Players in each trick: four, or three when one sits out.
    fn seats_playing(&self) -> usize {
        if self.alone { PLAYERS - 1 } else { PLAYERS }
    }

    fn score_hand(&mut self) {
        let makers = team(self.maker.unwrap_or_default());
        let maker_tricks = self.tricks_won[makers];
        let (scorers, points) = match maker_tricks {
            TRICKS if self.alone => (makers, 4),
            TRICKS => (makers, 2),
            tricks if tricks >= TRICKS_TO_MAKE => (makers, 1),
            _ => (1 - makers, 2),
        };
        self.scores[scorers] += points;
        self.last_result = Some(HandResult {
            makers,
            maker_tricks,
            scorers,
            points,
        });
        self.phase = if self.scores[scorers] >= GAME_TARGET {
            Phase::GameOver
        } else {
            Phase::HandOver
        };
    }

    /// Whether `card` is the strongest card of its suit still out, counting the current
    /// seat's own cards as safe.
    fn is_boss(&self, card: Card, trump: Suit) -> bool {
        let suit = effective_suit(card, trump);
        let power = strength(card, trump, suit);
        let hand = &self.hands[self.current];
        Suit::ALL
            .iter()
            .flat_map(|&other| RANKS.map(|rank| Card::new(rank, other)))
            .filter(|&other| {
                effective_suit(other, trump) == suit && strength(other, trump, suit) > power
            })
            .all(|higher| self.played.contains(&higher) || hand.contains(&higher))
    }

    /// The card the computer plays for the current seat.
    ///
    /// The makers lead their best trump while it is the highest left, to draw the others';
    /// anyone leads a sure winner in a side suit, and otherwise a low side card. When
    /// following it plays like the Spades computers: low behind a partner who has the trick,
    /// cheaply when it can win, and its lowest card otherwise.
    ///
    /// # Returns
    ///
    /// `None` outside the play.
    #[must_use]
    pub fn computer_card(&self) -> Option<Card> {
        let (Phase::Playing, Some(trump)) = (self.phase, self.trump) else {
            return None;
        };
        let seat = self.current;
        let legal: Vec<Card> = self.hands[seat]
            .iter()
            .copied()
            .filter(|&card| self.is_legal(card))
            .collect();
        let is_trump = |card: Card| effective_suit(card, trump) == trump;
        let own_power = |card: Card| strength(card, trump, effective_suit(card, trump));
        let lowest = legal
            .iter()
            .copied()
            .min_by_key(|&card| (is_trump(card), own_power(card)));
        let Some(&(_, led)) = self.trick.first() else {
            let making = self.maker.map(team) == Some(team(seat));
            let boss = |wanted: bool| {
                legal
                    .iter()
                    .copied()
                    .filter(|&card| is_trump(card) == wanted && self.is_boss(card, trump))
                    .max_by_key(|&card| own_power(card))
            };
            let lead = if making { boss(true) } else { None };
            return lead.or_else(|| boss(false)).or(lowest);
        };
        let led = effective_suit(led, trump);
        let follow = Follow {
            seat,
            trick: &self.trick,
            legal: &legal,
            seats: self.seats_playing(),
        };
        follow.choose(
            |card| strength(card, trump, led),
            |card| self.is_boss(card, trump),
            lowest,
        )
    }
}

/// The suit of the same color as `suit`: clubs and spades, diamonds and hearts.
const fn same_color(suit: Suit) -> Suit {
    match suit {
        Suit::Clubs => Suit::Spades,
        Suit::Spades => Suit::Clubs,
        Suit::Diamonds => Suit::Hearts,
        Suit::Hearts => Suit::Diamonds,
    }
}

/// The suit `card` belongs to once `trump` is chosen: the Jack of the same color as trump
/// (the left bower) counts as a trump.
///
/// # Examples
///
/// ```
/// use gameforge_core::cards::{Card, Rank, Suit};
/// use gameforge_core::euchre::effective_suit;
///
/// let left_bower = Card::new(Rank::Jack, Suit::Diamonds);
/// assert_eq!(effective_suit(left_bower, Suit::Hearts), Suit::Hearts);
/// assert_eq!(effective_suit(left_bower, Suit::Clubs), Suit::Diamonds);
/// ```
#[must_use]
pub fn effective_suit(card: Card, trump: Suit) -> Suit {
    if card.rank() == Rank::Jack && card.suit() == same_color(trump) {
        trump
    } else {
        card.suit()
    }
}

/// How strongly `card` competes in a trick led in `led`: the right bower (Jack of trump),
/// then the left bower, then the other trumps, then the led suit, and other cards not at all.
fn strength(card: Card, trump: Suit, led: Suit) -> u8 {
    let suit = effective_suit(card, trump);
    let rank = card.rank().high_value();
    match (suit == trump, card.rank() == Rank::Jack) {
        (true, true) if card.suit() == trump => 50,
        (true, true) => 49,
        (true, false) => 30 + rank,
        (false, _) if suit == led => rank,
        (false, _) => 0,
    }
}

/// What `card` adds to a hand with `trump` as trump, as the computer counts it.
fn card_value(card: Card, trump: Suit) -> f32 {
    if effective_suit(card, trump) != trump {
        return if card.rank() == Rank::Ace { 1.0 } else { 0.0 };
    }
    match card.rank() {
        Rank::Jack if card.suit() == trump => 3.0,
        Rank::Jack => 2.5,
        Rank::Ace => 2.0,
        Rank::King => 1.6,
        Rank::Queen => 1.3,
        Rank::Ten => 1.1,
        _ => 1.0,
    }
}

/// A hand's worth with `trump` as trump: its cards, plus half a point for each side suit it
/// is void in when it holds two trumps or more to trump with.
fn hand_value(hand: &[Card], trump: Suit) -> f32 {
    let cards: f32 = hand.iter().map(|&card| card_value(card, trump)).sum();
    let trumps = hand
        .iter()
        .filter(|&&card| effective_suit(card, trump) == trump)
        .count();
    let voids = Suit::ALL
        .iter()
        .filter(|&&suit| {
            suit != trump && hand.iter().all(|&card| effective_suit(card, trump) != suit)
        })
        .count();
    #[allow(clippy::cast_precision_loss)] // at most 3 voids
    let void_bonus = if trumps >= 2 { voids as f32 * 0.5 } else { 0.0 };
    cards + void_bonus
}

/// The card a dealer discards after picking up: never a trump if avoidable, keeping side
/// Aces, and preferring to empty a short suit, then the lowest card.
fn discard_choice(hand: &[Card], trump: Suit) -> Option<Card> {
    let length = |suit: Suit| {
        hand.iter()
            .filter(|&&card| effective_suit(card, trump) == suit)
            .count()
    };
    hand.iter().copied().min_by_key(|&card| {
        let suit = effective_suit(card, trump);
        (
            suit == trump,
            card.rank() == Rank::Ace,
            length(suit),
            strength(card, trump, suit),
        )
    })
}

/// Sort a hand by suit with colors alternating, trump (with the left bower) last once
/// chosen, and by strength within each suit.
fn sort_hand(hand: &mut [Card], trump: Option<Suit>) {
    let order: [Suit; 4] = match trump {
        Some(Suit::Spades) | None => [Suit::Hearts, Suit::Clubs, Suit::Diamonds, Suit::Spades],
        Some(Suit::Hearts) => [Suit::Spades, Suit::Diamonds, Suit::Clubs, Suit::Hearts],
        Some(Suit::Clubs) => [Suit::Diamonds, Suit::Spades, Suit::Hearts, Suit::Clubs],
        Some(Suit::Diamonds) => [Suit::Clubs, Suit::Hearts, Suit::Spades, Suit::Diamonds],
    };
    hand.sort_by_key(|&card| {
        let suit = trump.map_or(card.suit(), |trump| effective_suit(card, trump));
        let power = trump.map_or(card.rank().high_value(), |trump| {
            strength(card, trump, suit)
        });
        (order.iter().position(|&place| place == suit), power)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// A game mid-hand with hand-built hands, hearts trump called by seat 0, seat `current`
    /// to play.
    fn with_hands(hands: [Vec<Card>; PLAYERS], current: usize) -> Euchre {
        let mut game = Euchre::new(0);
        game.hands = hands;
        game.trump = Some(Suit::Hearts);
        game.maker = Some(0);
        game.phase = Phase::Playing;
        game.current = current;
        game
    }

    fn run_by_computer(game: &mut Euchre) {
        while matches!(game.phase(), Phase::OrderingUp | Phase::Naming) {
            let call = game.computer_call().expect("calling");
            game.call(call).expect("computer calls are legal");
        }
        if let Some(card) = game.computer_discard() {
            game.discard(card).expect("discard");
        }
        while game.phase() == Phase::Playing {
            let card = game.computer_card().expect("a legal card");
            game.play(card).expect("computer plays are legal");
        }
    }

    #[test]
    fn the_deal_uses_nines_to_aces_and_turns_up_a_fifth_card() {
        let game = Euchre::new(3);

        let mut seen: Vec<Card> = (0..PLAYERS)
            .flat_map(|seat| game.hand(seat).to_vec())
            .collect();
        seen.push(game.upcard());
        seen.sort_by_key(|card| (card.suit(), card.rank().high_value()));
        seen.dedup();

        assert_eq!(seen.len(), 21);
        assert!(seen.iter().all(|card| card.rank().high_value() >= 9));
    }

    #[test]
    fn the_bowers_outrank_the_ace_of_trump_and_the_left_bower_is_a_trump() {
        let right = card(Rank::Jack, Suit::Hearts);
        let left = card(Rank::Jack, Suit::Diamonds);
        let ace = card(Rank::Ace, Suit::Hearts);

        assert!(
            strength(right, Suit::Hearts, Suit::Clubs) > strength(left, Suit::Hearts, Suit::Clubs)
        );
        assert!(
            strength(left, Suit::Hearts, Suit::Clubs) > strength(ace, Suit::Hearts, Suit::Clubs)
        );
        assert_eq!(
            strength(card(Rank::Ace, Suit::Spades), Suit::Hearts, Suit::Clubs),
            0
        );

        let mut game = with_hands(
            [
                vec![card(Rank::Nine, Suit::Hearts)],
                vec![left, card(Rank::Ace, Suit::Diamonds)],
                vec![],
                vec![],
            ],
            0,
        );
        game.play(card(Rank::Nine, Suit::Hearts))
            .expect("lead trump");
        assert!(game.is_legal(left), "the left bower follows hearts");
        assert!(matches!(
            game.check(card(Rank::Ace, Suit::Diamonds)),
            Err(PlayError::Illegal(_))
        ));
    }

    #[test]
    fn ordering_up_makes_a_computer_dealer_pick_up_and_discard() {
        let mut game = Euchre::new(4);
        let suit = game.upcard().suit();

        game.call(Call::Trump { suit, alone: false })
            .expect("order up");

        assert_eq!(game.trump(), Some(suit));
        assert_eq!(game.maker(), Some(0));
        assert_eq!(game.phase(), Phase::Playing);
        assert_eq!(game.hand(3).len(), HAND_SIZE);
        assert_eq!(game.current(), 0, "the seat left of the dealer leads");
    }

    #[test]
    fn as_dealer_you_pick_up_and_choose_the_discard() {
        let mut game = Euchre::new(5);
        game.dealer = 0;
        game.current = 1;
        let upcard = game.upcard();

        game.call(Call::Trump {
            suit: upcard.suit(),
            alone: false,
        })
        .expect("order up");
        assert_eq!(game.phase(), Phase::Discarding);
        assert_eq!(game.hand(0).len(), HAND_SIZE + 1);
        let throw = game.computer_discard().expect("discarding");
        game.discard(throw).expect("discard");

        assert_eq!(game.hand(0).len(), HAND_SIZE);
        assert!(game.hand(0).contains(&upcard) || throw == upcard);
        assert_eq!(game.phase(), Phase::Playing);
    }

    #[test]
    fn four_passes_turn_the_card_down_and_the_dealer_must_name_another_suit() {
        let mut game = Euchre::new(6);
        let refused = game.upcard().suit();
        let other = Suit::ALL
            .into_iter()
            .find(|&suit| suit != refused)
            .expect("three other suits");

        assert!(matches!(
            game.call(Call::Trump {
                suit: other,
                alone: false
            }),
            Err(PlayError::Illegal(_))
        ));
        for _ in 0..PLAYERS {
            game.call(Call::Pass).expect("pass");
        }
        assert_eq!(game.phase(), Phase::Naming);
        assert!(matches!(
            game.call(Call::Trump {
                suit: refused,
                alone: false
            }),
            Err(PlayError::Illegal(_))
        ));
        for _ in 0..PLAYERS - 1 {
            game.call(Call::Pass).expect("pass");
        }
        assert_eq!(game.current(), game.dealer());
        assert!(matches!(game.call(Call::Pass), Err(PlayError::Illegal(_))));
        game.call(Call::Trump {
            suit: other,
            alone: false,
        })
        .expect("name");
        assert_eq!(game.phase(), Phase::Playing);
        assert_eq!(
            game.hand(3).len(),
            HAND_SIZE,
            "no pick-up in the second round"
        );
    }

    #[test]
    fn going_alone_skips_the_partner_and_plays_three_card_tricks() {
        let mut game = Euchre::new(7);
        let suit = game.upcard().suit();

        game.call(Call::Trump { suit, alone: true }).expect("alone");

        assert!(game.sits_out(2));
        for _ in 0..3 {
            let card = game.computer_card().expect("card");
            assert_ne!(game.current(), 2);
            game.play(card).expect("legal");
        }
        assert_eq!(game.last_trick().expect("trick done").cards.len(), 3);
    }

    fn scored(tricks: [u8; TEAMS], alone: bool, maker: usize) -> Euchre {
        let mut game = Euchre::new(8);
        game.maker = Some(maker);
        game.alone = alone;
        game.tricks_won = tricks;
        game.score_hand();
        game
    }

    #[test]
    fn makers_score_one_two_or_four_and_euchred_makers_give_up_two() {
        assert_eq!(scored([3, 2], false, 0).scores(), &[1, 0]);
        assert_eq!(scored([5, 0], false, 2).scores(), &[2, 0]);
        assert_eq!(scored([5, 0], true, 0).scores(), &[4, 0]);
        assert_eq!(scored([4, 1], true, 0).scores(), &[1, 0]);
        let euchred = scored([2, 3], false, 0);
        assert_eq!(euchred.scores(), &[0, 2]);
        assert!(euchred.last_result().expect("scored").euchred());
    }

    #[test]
    fn the_game_ends_at_ten() {
        let mut game = Euchre::new(9);
        game.scores = [9, 4];
        game.maker = Some(1);
        game.tricks_won = [3, 2];

        game.score_hand();

        assert_eq!(game.phase(), Phase::GameOver);
        assert_eq!(game.winning_team(), Some(0));
        assert_eq!(game.next_hand(), Err(PlayError::WrongPhase));
    }

    #[test]
    fn strong_trump_hands_call_and_go_alone_and_weak_ones_pass() {
        let mut game = Euchre::new(10);
        game.upcard = card(Rank::Nine, Suit::Hearts);
        game.hands[0] = vec![
            card(Rank::Jack, Suit::Hearts),
            card(Rank::Jack, Suit::Diamonds),
            card(Rank::Ace, Suit::Hearts),
            card(Rank::King, Suit::Hearts),
            card(Rank::Ace, Suit::Clubs),
        ];
        assert_eq!(
            game.computer_call(),
            Some(Call::Trump {
                suit: Suit::Hearts,
                alone: true
            })
        );
        game.hands[0] = vec![
            card(Rank::Nine, Suit::Clubs),
            card(Rank::Ten, Suit::Spades),
            card(Rank::Queen, Suit::Diamonds),
            card(Rank::Nine, Suit::Spades),
            card(Rank::Ten, Suit::Clubs),
        ];
        assert_eq!(game.computer_call(), Some(Call::Pass));
    }

    #[test]
    fn dealers_discard_short_side_cards_and_keep_trumps() {
        let hand = [
            card(Rank::Nine, Suit::Hearts),
            card(Rank::Ten, Suit::Hearts),
            card(Rank::Jack, Suit::Diamonds),
            card(Rank::King, Suit::Clubs),
            card(Rank::Queen, Suit::Spades),
            card(Rank::Nine, Suit::Spades),
        ];

        assert_eq!(
            discard_choice(&hand, Suit::Hearts),
            Some(card(Rank::King, Suit::Clubs))
        );
    }

    #[test]
    fn computer_games_run_to_ten_and_makers_usually_make() {
        let (mut made, mut hands) = (0u32, 0u32);
        for seed in 0..40 {
            let mut game = Euchre::new(seed);
            let mut rounds = 0;
            while game.phase() != Phase::GameOver {
                run_by_computer(&mut game);
                let result = game.last_result().expect("scored");
                made += u32::from(!result.euchred());
                hands += 1;
                if game.phase() == Phase::HandOver {
                    game.next_hand().expect("next hand");
                }
                rounds += 1;
                assert!(rounds < 40, "seed {seed} does not finish");
            }
        }
        let rate = f64::from(made) / f64::from(hands);
        assert!(rate > 0.6, "makers made {rate:.2} of their hands");
    }
}
