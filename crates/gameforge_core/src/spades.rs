//! Spades for four players in two partnerships: bidding (including Nil), spades as trump,
//! breaking spades, bags, and a game to 500 points.
//!
//! You (seat 0) partner the computer across the table (seat 2) against the computers on your
//! left and right (seats 1 and 3). Play moves to the left; see [`crate::tricks`].

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank, Suit};
use crate::tricks::{PLAYERS, Play, Trick, partner, sort_by_suits};

/// Tricks in a hand, and the highest bid.
pub const TRICKS: u8 = 13;

/// The first team to reach this score at the end of a hand wins.
pub const GAME_TARGET: i32 = 500;

/// A team whose score falls this low loses at the end of the hand.
pub const LOSING_SCORE: i32 = -200;

/// Points won for a Nil bid kept (no tricks taken), or lost for one broken.
pub const NIL_POINTS: i32 = 100;

/// Every this many overtricks (bags) a team collects costs it [`BAG_PENALTY`].
pub const BAG_LIMIT: u32 = 10;

/// Points lost each time a team's bags reach [`BAG_LIMIT`].
pub const BAG_PENALTY: i32 = 100;

/// Teams at the table: yours (0) and theirs (1).
pub const TEAMS: usize = 2;

/// Points per trick bid, won when the bid is made and lost when it is not.
const POINTS_PER_TRICK: i32 = 10;

/// Hand suit order, left to right: spades (trump) on the right.
const SUIT_ORDER: [Suit; 4] = [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades];

/// Where the game is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Each player in turn says how many tricks they will take.
    Bidding,
    /// Tricks are being played.
    Playing,
    /// The hand is scored; the next one is waiting.
    HandOver,
    /// A team reached 500 (or fell to -200); see [`Spades::winning_team`].
    GameOver,
}

/// Why an action was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// The action does not belong to the current phase.
    #[error("that is not possible right now")]
    WrongPhase,
    /// Bids run from Nil (0) to 13.
    #[error("bid from Nil to 13 tricks")]
    BadBid,
    /// The card is not in the hand.
    #[error("you do not hold that card")]
    NotHeld,
    /// The card breaks a rule; see [`Spades::check`].
    #[error("{0}")]
    Illegal(&'static str),
}

/// How one team's hand was scored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamResult {
    /// The tricks the team bid, not counting Nil bids.
    pub bid: u8,
    /// Tricks taken by the team's players who did not bid Nil.
    pub tricks: u8,
    /// Points scored this hand, penalties included.
    pub points: i32,
    /// Overtricks added this hand, counting any tricks a Nil bidder took.
    pub bags: u32,
    /// Whether the bags reached [`BAG_LIMIT`] this hand and cost [`BAG_PENALTY`].
    pub bag_penalty: bool,
}

/// A game of Spades: hands are played until a team reaches 500 points.
#[derive(Debug, Serialize, Deserialize)]
pub struct Spades {
    hands: [Vec<Card>; PLAYERS],
    /// Each seat's bid once made; 0 is Nil.
    bids: [Option<u8>; PLAYERS],
    tricks_won: [u8; PLAYERS],
    trick: Vec<Play>,
    last_trick: Option<Trick>,
    current: usize,
    dealer: usize,
    /// Whether a spade has been played this hand.
    broken: bool,
    /// Every card played this hand, for the computer's reasoning.
    played: Vec<Card>,
    scores: [i32; TEAMS],
    bags: [u32; TEAMS],
    phase: Phase,
    last_result: Option<[TeamResult; TEAMS]>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Spades {
    /// Start a game and deal the first hand. The seat on your right deals, so you bid first.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::spades::{Phase, Spades};
    ///
    /// let game = Spades::new(1);
    /// assert_eq!(game.hand(0).len(), 13);
    /// assert_eq!(game.phase(), Phase::Bidding);
    /// assert_eq!(game.current(), 0);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            hands: Default::default(),
            bids: [None; PLAYERS],
            tricks_won: [0; PLAYERS],
            trick: Vec::with_capacity(PLAYERS),
            last_trick: None,
            current: 0,
            dealer: PLAYERS - 1,
            broken: false,
            played: Vec::with_capacity(Deck::STANDARD_SIZE),
            scores: [0; TEAMS],
            bags: [0; TEAMS],
            phase: Phase::Bidding,
            last_result: None,
            rng: StdRng::seed_from_u64(seed),
        };
        game.deal();
        game
    }

    fn deal(&mut self) {
        let mut deck = Deck::standard();
        deck.shuffle(&mut self.rng);
        for hand in &mut self.hands {
            *hand = deck.deal(Deck::STANDARD_SIZE / PLAYERS);
            sort_by_suits(hand, SUIT_ORDER);
        }
        self.bids = [None; PLAYERS];
        self.tricks_won = [0; PLAYERS];
        self.trick.clear();
        self.last_trick = None;
        self.broken = false;
        self.played.clear();
        self.current = (self.dealer + 1) % PLAYERS;
        self.phase = Phase::Bidding;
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

    /// The cards in `seat`'s hand, sorted by suit with spades last, then rank.
    ///
    /// # Panics
    ///
    /// Panics if `seat` is 4 or more.
    #[must_use]
    pub fn hand(&self, seat: usize) -> &[Card] {
        &self.hands[seat]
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

    /// The seat whose turn it is to bid or play.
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

    /// Each seat's bid, once made; 0 is Nil.
    #[must_use]
    pub const fn bids(&self) -> &[Option<u8>; PLAYERS] {
        &self.bids
    }

    /// Tricks each seat has taken this hand.
    #[must_use]
    pub const fn tricks_won(&self) -> &[u8; PLAYERS] {
        &self.tricks_won
    }

    /// Each team's total score: yours first.
    #[must_use]
    pub const fn scores(&self) -> &[i32; TEAMS] {
        &self.scores
    }

    /// Each team's bags carried toward the next penalty: yours first.
    #[must_use]
    pub const fn bags(&self) -> &[u32; TEAMS] {
        &self.bags
    }

    /// How each team's last hand was scored, once a hand is over.
    #[must_use]
    pub const fn last_result(&self) -> Option<&[TeamResult; TEAMS]> {
        self.last_result.as_ref()
    }

    /// Whether a spade has been played this hand.
    #[must_use]
    pub const fn spades_broken(&self) -> bool {
        self.broken
    }

    /// The team that won, once the game is over: 0 for yours, 1 for theirs.
    #[must_use]
    pub fn winning_team(&self) -> Option<usize> {
        if self.phase != Phase::GameOver {
            return None;
        }
        Some(usize::from(self.scores[1] > self.scores[0]))
    }

    /// Bid `tricks` for the current seat; 0 bids Nil. The fourth bid starts the play, led by
    /// the seat left of the dealer.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] outside the bidding, or [`PlayError::BadBid`] for a
    /// bid above 13.
    pub fn bid(&mut self, tricks: u8) -> Result<(), PlayError> {
        if self.phase != Phase::Bidding {
            return Err(PlayError::WrongPhase);
        }
        if tricks > TRICKS {
            return Err(PlayError::BadBid);
        }
        self.bids[self.current] = Some(tricks);
        self.current = (self.current + 1) % PLAYERS;
        if self.bids.iter().all(Option::is_some) {
            self.phase = Phase::Playing;
        }
        Ok(())
    }

    /// The bid the computer makes for the current seat.
    ///
    /// It counts likely tricks: Aces, guarded Kings and Queens, top spades, long spades, and
    /// spades left to trump short side suits. A hand worth under one trick, with no high
    /// spade, bids Nil unless the partner already has.
    ///
    /// # Returns
    ///
    /// `None` outside the bidding.
    #[must_use]
    pub fn computer_bid(&self) -> Option<u8> {
        if self.phase != Phase::Bidding {
            return None;
        }
        let hand = &self.hands[self.current];
        let estimate = estimate_tricks(hand);
        let partner_nil = self.bids[partner(self.current)] == Some(0);
        let high_spade = hand
            .iter()
            .any(|card| card.suit() == Suit::Spades && card.rank().high_value() >= 11);
        if estimate < 1.0 && !high_spade && !partner_nil {
            return Some(0);
        }
        // `as` from a float saturates, and the clamp keeps the bid in range.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bid = estimate.round().clamp(1.0, f32::from(TRICKS)) as u8;
        Some(bid)
    }

    /// Whether the current player may play `card` now, and if not, why.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] outside the play, [`PlayError::NotHeld`] for a card
    /// not in the hand, or [`PlayError::Illegal`] with the rule broken: suit must be followed,
    /// and spades may not be led until one has been played, unless you hold only spades.
    pub fn check(&self, card: Card) -> Result<(), PlayError> {
        if self.phase != Phase::Playing {
            return Err(PlayError::WrongPhase);
        }
        let hand = &self.hands[self.current];
        if !hand.contains(&card) {
            return Err(PlayError::NotHeld);
        }
        let Some(&(_, led)) = self.trick.first() else {
            let only_spades = hand.iter().all(|held| held.suit() == Suit::Spades);
            if card.suit() == Suit::Spades && !self.broken && !only_spades {
                return Err(PlayError::Illegal(
                    "spades cannot be led until one is played",
                ));
            }
            return Ok(());
        };
        let can_follow = hand.iter().any(|held| held.suit() == led.suit());
        if card.suit() != led.suit() && can_follow {
            return Err(PlayError::Illegal("you must follow the suit that was led"));
        }
        Ok(())
    }

    /// Whether the current player may play `card` now.
    #[must_use]
    pub fn is_legal(&self, card: Card) -> bool {
        self.check(card).is_ok()
    }

    /// Play `card` for the current seat. The fourth card completes the trick, and the last
    /// trick scores the hand.
    ///
    /// # Errors
    ///
    /// Returns the reason from [`Self::check`] when the card may not be played.
    pub fn play(&mut self, card: Card) -> Result<(), PlayError> {
        self.check(card)?;
        let seat = self.current;
        self.hands[seat].retain(|&held| held != card);
        self.trick.push((seat, card));
        self.played.push(card);
        self.broken |= card.suit() == Suit::Spades;
        if self.trick.len() < PLAYERS {
            self.current = (seat + 1) % PLAYERS;
            return Ok(());
        }
        let led = self.trick[0].1.suit();
        let trick = Trick::close(&mut self.trick, |card| strength(card, led));
        self.tricks_won[trick.winner] += 1;
        self.current = trick.winner;
        self.last_trick = Some(trick);
        if self.hands.iter().all(Vec::is_empty) {
            self.score_hand();
        }
        Ok(())
    }

    fn score_hand(&mut self) {
        let mut results = [TeamResult::default(); TEAMS];
        for (side, result) in results.iter_mut().enumerate() {
            let mut nil_tricks = 0;
            for seat in [side, partner(side)] {
                let bid = self.bids[seat].unwrap_or_default();
                let tricks = self.tricks_won[seat];
                if bid == 0 {
                    result.points += if tricks == 0 { NIL_POINTS } else { -NIL_POINTS };
                    nil_tricks += u32::from(tricks);
                } else {
                    result.bid += bid;
                    result.tricks += tricks;
                }
            }
            let bid = i32::from(result.bid);
            if result.tricks >= result.bid {
                result.points += bid * POINTS_PER_TRICK;
                result.bags = u32::from(result.tricks - result.bid);
            } else {
                result.points -= bid * POINTS_PER_TRICK;
            }
            result.bags += nil_tricks;
            // Each bag scores a point, and every tenth costs a penalty.
            result.points += i32::try_from(result.bags).unwrap_or_default();
            self.bags[side] += result.bags;
            if self.bags[side] >= BAG_LIMIT {
                self.bags[side] -= BAG_LIMIT;
                result.points -= BAG_PENALTY;
                result.bag_penalty = true;
            }
            self.scores[side] += result.points;
        }
        self.last_result = Some(results);
        let [ours, theirs] = self.scores;
        let decided =
            ours != theirs && (ours.max(theirs) >= GAME_TARGET || ours.min(theirs) <= LOSING_SCORE);
        self.phase = if decided {
            Phase::GameOver
        } else {
            Phase::HandOver
        };
    }

    /// Whether `card` is the highest of its suit still out, counting the current seat's own
    /// cards as safe.
    fn is_boss(&self, card: Card) -> bool {
        let hand = &self.hands[self.current];
        Rank::ALL
            .iter()
            .filter(|rank| rank.high_value() > card.rank().high_value())
            .map(|&rank| Card::new(rank, card.suit()))
            .all(|higher| self.played.contains(&higher) || hand.contains(&higher))
    }

    /// The card the computer plays for the current seat.
    ///
    /// A Nil bidder plays the highest card that still loses. A partner of a Nil bidder tries
    /// to win tricks over it. Otherwise it leads its sure winners, then low from its longest
    /// side suit; when following it plays low behind a partner who has the trick, takes a
    /// trick as cheaply as it can (playing low in second seat unless it holds the best card),
    /// and otherwise throws its lowest card, keeping spades.
    ///
    /// # Returns
    ///
    /// `None` outside the play.
    #[must_use]
    pub fn computer_card(&self) -> Option<Card> {
        if self.phase != Phase::Playing {
            return None;
        }
        let seat = self.current;
        let legal: Vec<Card> = self.hands[seat]
            .iter()
            .copied()
            .filter(|&card| self.is_legal(card))
            .collect();
        // The cheapest card to give up: side suits before spades, then low before high.
        let cheapness = |card: &&Card| (card.suit() == Suit::Spades, card.rank().high_value());
        let lowest = legal.iter().min_by_key(cheapness).copied();
        let nil = self.bids[seat] == Some(0);
        let Some(&(_, led)) = self.trick.first() else {
            if nil {
                return lowest;
            }
            return self.computer_lead(&legal).or(lowest);
        };
        let led = led.suit();
        let (leader, best) = self
            .trick
            .iter()
            .map(|&(owner, card)| (owner, strength(card, led)))
            .max_by_key(|&(_, power)| power)?;
        let power = |card: &Card| strength(*card, led);
        let winners: Vec<Card> = legal
            .iter()
            .copied()
            .filter(|card| power(card) > best)
            .collect();
        let cheapest_winner = winners.iter().min_by_key(|card| power(card)).copied();
        if nil {
            // Duck as high as possible, or, if every card wins, get rid of the biggest.
            return legal
                .iter()
                .filter(|card| power(card) <= best)
                .max_by_key(|card| power(card))
                .or_else(|| legal.iter().max_by_key(|card| power(card)))
                .copied();
        }
        let last = self.trick.len() == PLAYERS - 1;
        let mate = partner(seat);
        let mate_played = self.trick.iter().any(|&(owner, _)| owner == mate);
        if self.bids[mate] == Some(0) && (leader == mate || !mate_played) {
            // Cover the Nil partner: win the trick, high if the partner plays after us.
            let cover = if mate_played || last {
                cheapest_winner
            } else {
                winners.iter().max_by_key(|card| power(card)).copied()
            };
            return cover.or(lowest);
        }
        let mate_safe = leader == mate
            && (last
                || self
                    .trick
                    .iter()
                    .any(|&(owner, card)| owner == mate && self.is_boss(card)));
        if mate_safe || winners.is_empty() {
            return lowest;
        }
        if last || winners.iter().any(|&card| card.suit() != led) {
            // Fourth seat, or trumping: win as cheaply as possible.
            return cheapest_winner;
        }
        let boss = winners
            .iter()
            .filter(|&&card| self.is_boss(card))
            .min_by_key(|card| power(card))
            .copied();
        if self.trick.len() == 1 {
            // Second hand low, unless the best card is in hand.
            return boss.or(lowest);
        }
        boss.or_else(|| winners.iter().max_by_key(|card| power(card)).copied())
    }

    /// The computer's lead from `legal`: a sure winner in a side suit, the top spade once
    /// spades are broken, or a low card from the longest side suit.
    fn computer_lead(&self, legal: &[Card]) -> Option<Card> {
        let hand = &self.hands[self.current];
        let length = |suit: Suit| hand.iter().filter(|card| card.suit() == suit).count();
        let boss_side = legal
            .iter()
            .filter(|card| card.suit() != Suit::Spades && self.is_boss(**card))
            .max_by_key(|card| card.rank().high_value());
        let boss_spade = legal
            .iter()
            .filter(|card| card.suit() == Suit::Spades && self.is_boss(**card))
            .max_by_key(|card| card.rank().high_value());
        let low_side = legal
            .iter()
            .filter(|card| card.suit() != Suit::Spades)
            .min_by_key(|card| {
                (
                    std::cmp::Reverse(length(card.suit())),
                    card.rank().high_value(),
                )
            });
        boss_side.or(boss_spade).or(low_side).copied()
    }
}

/// How strongly `card` competes in a trick led in `led`: spades (trump) above the led suit,
/// and other cards not at all.
fn strength(card: Card, led: Suit) -> u8 {
    let rank = card.rank().high_value();
    if card.suit() == Suit::Spades {
        20 + rank
    } else if card.suit() == led {
        rank
    } else {
        0
    }
}

/// The tricks a hand is likely to take, as the computer bids it.
fn estimate_tricks(hand: &[Card]) -> f32 {
    let holds = |rank: Rank, suit: Suit| hand.contains(&Card::new(rank, suit));
    let length = |suit: Suit| hand.iter().filter(|card| card.suit() == suit).count();
    let spades = length(Suit::Spades);
    let mut tricks = 0.0;
    // Top spades win; length past three wins once the others run out.
    if holds(Rank::Ace, Suit::Spades) {
        tricks += 1.0;
    }
    if holds(Rank::King, Suit::Spades) {
        tricks += if spades >= 2 { 1.0 } else { 0.5 };
    }
    if holds(Rank::Queen, Suit::Spades) {
        tricks += if spades >= 3 { 0.8 } else { 0.3 };
    }
    #[allow(clippy::cast_precision_loss)] // at most 13 cards
    let long_spades = spades.saturating_sub(3) as f32;
    tricks += long_spades;
    // Spades not needed for length can trump short side suits.
    let mut spare = spades.min(3);
    for suit in [Suit::Clubs, Suit::Diamonds, Suit::Hearts] {
        let suit_length = length(suit);
        if holds(Rank::Ace, suit) {
            tricks += if suit_length <= 5 { 1.0 } else { 0.7 };
        }
        if holds(Rank::King, suit) && suit_length >= 2 {
            tricks += if holds(Rank::Ace, suit) { 0.9 } else { 0.7 };
        }
        if holds(Rank::Queen, suit)
            && suit_length >= 3
            && (holds(Rank::Ace, suit) || holds(Rank::King, suit))
        {
            tricks += 0.4;
        }
        let ruffs = 2usize.saturating_sub(suit_length).min(spare);
        spare -= ruffs;
        #[allow(clippy::cast_precision_loss)] // at most 2
        let ruff_tricks = ruffs as f32 * 0.7;
        tricks += ruff_tricks;
    }
    tricks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// A game mid-hand with hand-built hands and bids, seat `current` to play.
    fn with_hands(hands: [Vec<Card>; PLAYERS], bids: [u8; PLAYERS], current: usize) -> Spades {
        let mut game = Spades::new(0);
        game.hands = hands;
        game.bids = bids.map(Some);
        game.phase = Phase::Playing;
        game.current = current;
        game
    }

    fn play_out_by_computer(game: &mut Spades) {
        while game.phase() == Phase::Bidding {
            let bid = game.computer_bid().expect("bidding");
            game.bid(bid).expect("computer bids are legal");
        }
        while game.phase() == Phase::Playing {
            let card = game.computer_card().expect("a legal card");
            game.play(card).expect("computer plays are legal");
        }
    }

    #[test]
    fn four_bids_in_turn_start_the_play_left_of_the_dealer() {
        let mut game = Spades::new(1);

        for bid in [3, 0, 4, 2] {
            assert_eq!(game.phase(), Phase::Bidding);
            game.bid(bid).expect("bid");
        }

        assert_eq!(game.bids(), &[Some(3), Some(0), Some(4), Some(2)]);
        assert_eq!(game.phase(), Phase::Playing);
        assert_eq!(game.current(), 0);
        assert_eq!(game.bid(1), Err(PlayError::WrongPhase));
    }

    #[test]
    fn bids_above_thirteen_are_refused() {
        let mut game = Spades::new(2);

        assert_eq!(game.bid(14), Err(PlayError::BadBid));
        assert_eq!(game.current(), 0);
    }

    #[test]
    fn spades_cannot_be_led_until_broken() {
        let game = with_hands(
            [
                vec![
                    card(Rank::Two, Suit::Spades),
                    card(Rank::Three, Suit::Clubs),
                ],
                vec![],
                vec![],
                vec![],
            ],
            [1; PLAYERS],
            0,
        );
        let only_spades = with_hands(
            [vec![card(Rank::Two, Suit::Spades)], vec![], vec![], vec![]],
            [1; PLAYERS],
            0,
        );

        assert!(!game.is_legal(card(Rank::Two, Suit::Spades)));
        assert!(only_spades.is_legal(card(Rank::Two, Suit::Spades)));
    }

    #[test]
    fn a_low_spade_trumps_the_led_suit_and_breaks_spades() {
        let mut game = with_hands(
            [
                vec![card(Rank::Ace, Suit::Hearts)],
                vec![card(Rank::Two, Suit::Spades), card(Rank::Five, Suit::Clubs)],
                vec![card(Rank::King, Suit::Hearts)],
                vec![card(Rank::Three, Suit::Hearts)],
            ],
            [1; PLAYERS],
            0,
        );

        game.play(card(Rank::Ace, Suit::Hearts)).expect("lead");
        game.play(card(Rank::Two, Suit::Spades))
            .expect("void, trump");
        assert_eq!(
            game.check(card(Rank::Ace, Suit::Hearts)),
            Err(PlayError::NotHeld)
        );
        game.play(card(Rank::King, Suit::Hearts)).expect("follow");
        game.play(card(Rank::Three, Suit::Hearts)).expect("follow");

        assert_eq!(game.last_trick().expect("done").winner, 1);
        assert_eq!(game.tricks_won(), &[0, 1, 0, 0]);
        assert_eq!(game.current(), 1);
        assert!(game.spades_broken());
    }

    #[test]
    fn suit_must_be_followed() {
        let mut game = with_hands(
            [
                vec![card(Rank::Five, Suit::Clubs)],
                vec![card(Rank::King, Suit::Clubs), card(Rank::Two, Suit::Spades)],
                vec![],
                vec![],
            ],
            [1; PLAYERS],
            0,
        );

        game.play(card(Rank::Five, Suit::Clubs)).expect("lead");

        assert!(matches!(
            game.check(card(Rank::Two, Suit::Spades)),
            Err(PlayError::Illegal(_))
        ));
    }

    fn scored(bids: [u8; PLAYERS], tricks: [u8; PLAYERS]) -> Spades {
        let mut game = Spades::new(3);
        game.bids = bids.map(Some);
        game.tricks_won = tricks;
        game.score_hand();
        game
    }

    #[test]
    fn made_bids_score_ten_a_trick_plus_a_point_a_bag_and_sets_lose_ten_a_trick() {
        let game = scored([3, 2, 2, 4], [4, 1, 2, 6]);
        let [ours, theirs] = *game.last_result().expect("scored");

        assert_eq!((ours.bid, ours.tricks, ours.bags), (5, 6, 1));
        assert_eq!(ours.points, 51);
        assert_eq!((theirs.bid, theirs.tricks), (6, 7));
        assert_eq!(theirs.points, 61);
        assert_eq!(game.scores(), &[51, 61]);

        let set = scored([5, 3, 4, 1], [3, 4, 4, 2]);
        assert_eq!(set.scores(), &[-90, 42]);
        assert_eq!(set.bags(), &[0, 2]);
    }

    #[test]
    fn nil_scores_one_hundred_either_way_and_its_tricks_are_bags() {
        let kept = scored([0, 4, 5, 4], [0, 4, 5, 4]);
        assert_eq!(kept.scores(), &[150, 80]);

        let broken = scored([0, 4, 5, 4], [2, 3, 5, 3]);
        assert_eq!(broken.scores(), &[-100 + 50 + 2, -80]);
        assert_eq!(broken.bags(), &[2, 0]);
    }

    #[test]
    fn the_tenth_bag_costs_one_hundred() {
        let mut game = Spades::new(4);
        game.bags = [8, 0];
        game.bids = [2, 3, 2, 3].map(Some);
        game.tricks_won = [3, 3, 4, 3];

        game.score_hand();

        let ours = game.last_result().expect("scored")[0];
        assert!(ours.bag_penalty);
        assert_eq!(ours.points, 40 + 3 - 100);
        assert_eq!(game.bags(), &[1, 0]);
    }

    #[test]
    fn the_game_ends_at_five_hundred_or_minus_two_hundred_but_not_on_a_tie() {
        let mut game = Spades::new(5);
        game.scores = [470, 300];
        game.bids = [2, 3, 2, 3].map(Some);
        game.tricks_won = [2, 4, 2, 5];
        game.score_hand();
        assert_eq!(game.phase(), Phase::GameOver);
        assert_eq!(game.winning_team(), Some(0));
        assert_eq!(game.next_hand(), Err(PlayError::WrongPhase));

        let mut low = Spades::new(6);
        low.scores = [-150, 0];
        low.bids = [4, 3, 4, 3].map(Some);
        low.tricks_won = [2, 4, 2, 5];
        low.score_hand();
        assert_eq!(low.winning_team(), Some(1));

        let mut tied = Spades::new(7);
        tied.scores = [460, 460];
        tied.bids = [2, 2, 2, 2].map(Some);
        tied.tricks_won = [2, 2, 2, 2];
        tied.score_hand();
        assert_eq!(tied.phase(), Phase::HandOver);
    }

    #[test]
    fn strong_hands_bid_high_and_empty_hands_bid_nil() {
        let mut strong = Spades::new(8);
        strong.hands[0] = vec![
            card(Rank::Ace, Suit::Spades),
            card(Rank::King, Suit::Spades),
            card(Rank::Queen, Suit::Spades),
            card(Rank::Jack, Suit::Spades),
            card(Rank::Ten, Suit::Spades),
            card(Rank::Ace, Suit::Hearts),
            card(Rank::King, Suit::Hearts),
            card(Rank::Ace, Suit::Clubs),
            card(Rank::Two, Suit::Clubs),
            card(Rank::Three, Suit::Clubs),
            card(Rank::Four, Suit::Diamonds),
            card(Rank::Five, Suit::Diamonds),
            card(Rank::Six, Suit::Diamonds),
        ];
        let mut weak = Spades::new(9);
        weak.hands[0] = [Suit::Clubs, Suit::Diamonds, Suit::Hearts]
            .iter()
            .flat_map(|&suit| {
                [Rank::Two, Rank::Three, Rank::Four, Rank::Five].map(|rank| card(rank, suit))
            })
            .chain([card(Rank::Two, Suit::Spades)])
            .collect();

        assert!(strong.computer_bid().expect("bidding") >= 7);
        assert_eq!(weak.computer_bid(), Some(0));
        weak.bids[2] = Some(0);
        assert_eq!(weak.computer_bid(), Some(1), "one Nil per team");
    }

    #[test]
    fn computers_play_low_behind_a_winning_partner_and_trump_cheaply() {
        let mut game = with_hands(
            [
                vec![card(Rank::Ace, Suit::Diamonds)],
                vec![card(Rank::Four, Suit::Diamonds)],
                vec![
                    card(Rank::King, Suit::Diamonds),
                    card(Rank::Three, Suit::Diamonds),
                ],
                vec![
                    card(Rank::Two, Suit::Spades),
                    card(Rank::Nine, Suit::Spades),
                    card(Rank::Five, Suit::Clubs),
                ],
            ],
            [1; PLAYERS],
            0,
        );
        game.played.push(card(Rank::King, Suit::Diamonds));
        game.play(card(Rank::Ace, Suit::Diamonds)).expect("lead");
        game.play(card(Rank::Four, Suit::Diamonds)).expect("follow");

        assert_eq!(
            game.computer_card(),
            Some(card(Rank::Three, Suit::Diamonds))
        );
        game.play(card(Rank::Three, Suit::Diamonds))
            .expect("partner low");
        assert_eq!(game.computer_card(), Some(card(Rank::Two, Suit::Spades)));
    }

    #[test]
    fn a_nil_bidder_ducks_under_the_winning_card() {
        let mut game = with_hands(
            [
                vec![card(Rank::Ten, Suit::Hearts)],
                vec![
                    card(Rank::Nine, Suit::Hearts),
                    card(Rank::Jack, Suit::Hearts),
                    card(Rank::Two, Suit::Hearts),
                ],
                vec![],
                vec![],
            ],
            [3, 0, 3, 3],
            0,
        );
        game.play(card(Rank::Ten, Suit::Hearts)).expect("lead");

        assert_eq!(game.computer_card(), Some(card(Rank::Nine, Suit::Hearts)));
    }

    #[test]
    fn computer_games_run_to_the_end() {
        for seed in 0..20 {
            let mut game = Spades::new(seed);
            let mut hands = 0;
            while game.phase() != Phase::GameOver {
                play_out_by_computer(&mut game);
                assert_eq!(game.tricks_won().iter().sum::<u8>(), TRICKS);
                if game.phase() == Phase::HandOver {
                    game.next_hand().expect("next hand");
                }
                hands += 1;
                assert!(hands < 80, "seed {seed} does not finish");
            }
            assert!(game.winning_team().is_some());
        }
    }

    #[test]
    fn computer_bids_are_roughly_right() {
        let (mut bid, mut taken) = (0u32, 0u32);
        for seed in 0..200 {
            let mut game = Spades::new(seed);
            play_out_by_computer(&mut game);
            for seat in 0..PLAYERS {
                bid += u32::from(game.bids()[seat].unwrap_or_default());
                taken += u32::from(game.tricks_won()[seat]);
            }
        }
        let ratio = f64::from(bid) / f64::from(taken);
        assert!((0.7..=1.0).contains(&ratio), "bids / tricks = {ratio:.2}");
    }
}
