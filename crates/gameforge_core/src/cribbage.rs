//! Cribbage for you and the computer, to [`GAME_TARGET`] points.
//!
//! Each hand: both players get six cards and lay two away into the dealer's crib, and a
//! starter card is turned (a Jack gives the dealer 2). Then the play: players take turns
//! laying cards with a running count up to 31, scoring for fifteens, thirty-ones, pairs,
//! runs and the last card. Last comes the show: each hand, and then the crib, scores with
//! the starter for fifteens, pairs, runs, flushes and the Jack of the starter's suit.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank};

/// Points that win the game.
pub const GAME_TARGET: u32 = 121;

/// Cards dealt to each player.
pub const DEALT: usize = 6;

/// Cards each player keeps after laying two away.
pub const KEPT: usize = 4;

/// The highest count in the play.
const MAX_COUNT: u32 = 31;

/// You.
pub const YOU: usize = 0;
/// The computer.
pub const COMPUTER: usize = 1;

/// What `card` adds to a count: Aces 1, number cards their number, pictures 10.
#[must_use]
pub const fn count_value(card: Card) -> u32 {
    let value = card.rank().value() as u32;
    if value > 10 { 10 } else { value }
}

/// One reason for points, in the play or the show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Points {
    /// Cards adding up to 15.
    Fifteen,
    /// The count reaching exactly 31.
    ThirtyOne,
    /// Two, three or four cards of a rank; the play scores the latest run of them.
    Pairs(u8),
    /// A run of this many cards (in the show, each run counted separately).
    Run(u8),
    /// Four cards of one suit in the hand, or five with the starter.
    Flush(u8),
    /// The Jack of the starter's suit in the hand.
    Nob,
    /// The last card of a series, when it does not make 31.
    Go,
    /// A Jack turned as the starter, for the dealer.
    StarterJack,
}

impl Points {
    /// What this reason scores.
    #[must_use]
    pub const fn value(self) -> u32 {
        match self {
            Self::Fifteen | Self::ThirtyOne | Self::StarterJack => 2,
            Self::Pairs(cards) => match cards {
                2 => 2,
                3 => 6,
                4 => 12,
                _ => 0,
            },
            Self::Run(cards) | Self::Flush(cards) => cards as u32,
            Self::Nob | Self::Go => 1,
        }
    }
}

/// The points `card` makes when laid on `series` (the cards already in this count).
fn peg_points(series: &[Card], card: Card) -> Vec<Points> {
    let mut points = Vec::new();
    let count: u32 = series.iter().copied().map(count_value).sum::<u32>() + count_value(card);
    match count {
        15 => points.push(Points::Fifteen),
        MAX_COUNT => points.push(Points::ThirtyOne),
        _ => {}
    }
    let same = series
        .iter()
        .rev()
        .take_while(|played| played.rank() == card.rank())
        .count();
    if same > 0 {
        // At most three earlier cards share a rank with this one.
        points.push(Points::Pairs(u8::try_from(same + 1).unwrap_or(4)));
    }
    // The longest run among the latest cards, in any order.
    let run = (3..=series.len() + 1).rev().find(|&length| {
        let mut ranks: Vec<u8> = series[series.len() + 1 - length..]
            .iter()
            .chain([&card])
            .map(|played| played.rank().value())
            .collect();
        ranks.sort_unstable();
        ranks.windows(2).all(|pair| pair[1] == pair[0] + 1)
    });
    if let Some(length) = run {
        points.push(Points::Run(u8::try_from(length).unwrap_or(u8::MAX)));
    }
    points
}

/// The points of a four-card `hand` with the `starter`, as the show counts them. A crib
/// scores a flush only when the starter matches too.
///
/// # Examples
///
/// ```
/// use gameforge_core::cards::{Card, Rank, Suit};
/// use gameforge_core::cribbage::{Points, show_points};
///
/// let fives = [
///     Card::new(Rank::Five, Suit::Clubs),
///     Card::new(Rank::Five, Suit::Diamonds),
///     Card::new(Rank::Five, Suit::Hearts),
///     Card::new(Rank::Jack, Suit::Spades),
/// ];
/// let total: u32 = show_points(&fives, Card::new(Rank::Five, Suit::Spades), false)
///     .iter()
///     .map(|points| points.value())
///     .sum();
/// assert_eq!(total, 29);
/// ```
#[must_use]
pub fn show_points(hand: &[Card], starter: Card, crib: bool) -> Vec<Points> {
    let all: Vec<Card> = hand.iter().copied().chain([starter]).collect();
    let mut points = Vec::new();
    // Every subset of the five cards, as bits, for the fifteens.
    for subset in 1..(1_u32 << all.len()) {
        let sum: u32 = (0..all.len())
            .filter(|&index| subset & (1 << index) != 0)
            .map(|index| count_value(all[index]))
            .sum();
        if sum == 15 {
            points.push(Points::Fifteen);
        }
    }
    for (index, first) in all.iter().enumerate() {
        for second in &all[index + 1..] {
            if first.rank() == second.rank() {
                points.push(Points::Pairs(2));
            }
        }
    }
    // Runs: each stretch of three or more ranks in a row, once for every way of picking
    // one card of each rank.
    let mut counts = [0_u8; 14];
    for card in &all {
        counts[usize::from(card.rank().value())] += 1;
    }
    let mut rank = 1;
    while rank <= 13 {
        let start = rank;
        let mut ways = 1;
        while rank <= 13 && counts[rank] > 0 {
            ways *= counts[rank];
            rank += 1;
        }
        let length = rank - start;
        if length >= 3 {
            // Lengths are at most 5 and `ways` at most 8.
            let run = Points::Run(u8::try_from(length).unwrap_or(5));
            points.extend(std::iter::repeat_n(run, usize::from(ways)));
        }
        rank += 1;
    }
    let suit = hand.first().map(|card| card.suit());
    if hand.len() == KEPT && hand.iter().all(|card| Some(card.suit()) == suit) {
        let with_starter = Some(starter.suit()) == suit;
        if with_starter {
            points.push(Points::Flush(5));
        } else if !crib {
            points.push(Points::Flush(4));
        }
    }
    if hand
        .iter()
        .any(|card| card.rank() == Rank::Jack && card.suit() == starter.suit())
    {
        points.push(Points::Nob);
    }
    points
}

fn total(points: &[Points]) -> u32 {
    points.iter().map(|reason| reason.value()).sum()
}

/// Whose turn it is to do what.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// You lay two cards away into the crib (the computer already has).
    Discard,
    /// The play: the player to move lays a card.
    Play,
    /// The hands and crib have been counted; see [`Cribbage::show`].
    Show,
}

/// One hand or crib counted in the show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counted {
    /// Whose points they are.
    pub player: usize,
    /// Whether this is the crib.
    pub crib: bool,
    /// The four cards counted with the starter.
    pub cards: Vec<Card>,
    /// Each reason for points.
    pub points: Vec<Points>,
}

impl Counted {
    /// The points scored.
    #[must_use]
    pub fn total(&self) -> u32 {
        total(&self.points)
    }
}

/// Something that happened, for the commentary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// The starter was turned.
    Starter(Card),
    /// `player` laid `card`, bringing the count to `count` and scoring `points`.
    Played {
        /// Who played.
        player: usize,
        /// The card laid.
        card: Card,
        /// The count after it.
        count: u32,
        /// What it scored.
        points: Vec<Points>,
    },
    /// `player` could not lay a card.
    Go {
        /// Who said go.
        player: usize,
    },
    /// The count started again from 0, after `player` scored for the last card.
    Reset {
        /// Who laid the last card.
        player: usize,
        /// Whether that card scored 1 for go (31 scores on its own).
        point: bool,
    },
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The action does not fit the phase or the turn.
    #[error("that is not possible now")]
    WrongPhase,
    /// The cards are not in your hand, or not two different ones.
    #[error("lay two different cards from your hand away")]
    BadDiscard,
    /// The card would take the count past 31, or is not in the hand.
    #[error("that card would take the count past 31")]
    TooHigh,
}

/// A game of Cribbage between you and the computer.
#[derive(Debug, Serialize, Deserialize)]
pub struct Cribbage {
    /// The cards each player holds: six before the discard, the four kept after.
    hands: [Vec<Card>; 2],
    /// The cards each player has still to lay in the play.
    unplayed: [Vec<Card>; 2],
    crib: Vec<Card>,
    starter: Option<Card>,
    /// The rest of the deck, for the starter.
    deck: Vec<Card>,
    dealer: usize,
    current: usize,
    phase: Phase,
    /// The cards laid since the count last started from 0.
    series: Vec<Card>,
    /// Who laid the latest card.
    last_player: Option<usize>,
    scores: [u32; 2],
    show: Vec<Counted>,
    events: Vec<Event>,
    hand_number: u32,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Cribbage {
    /// Start a game whose shuffles come from `seed`. The computer deals first, so you
    /// play first.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::cribbage::{Cribbage, DEALT, Phase, YOU};
    ///
    /// let game = Cribbage::new(1);
    /// assert_eq!(game.hand(YOU).len(), DEALT);
    /// assert_eq!(game.phase(), Phase::Discard);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            hands: [Vec::new(), Vec::new()],
            unplayed: [Vec::new(), Vec::new()],
            crib: Vec::new(),
            starter: None,
            deck: Vec::new(),
            dealer: COMPUTER,
            current: YOU,
            phase: Phase::Discard,
            series: Vec::new(),
            last_player: None,
            scores: [0; 2],
            show: Vec::new(),
            events: Vec::new(),
            hand_number: 0,
            rng: StdRng::seed_from_u64(seed),
        };
        game.deal();
        game
    }

    /// Deal six cards each; the computer lays its two away at once.
    fn deal(&mut self) {
        let mut deck = Deck::standard();
        deck.shuffle(&mut self.rng);
        for hand in &mut self.hands {
            *hand = deck.deal(DEALT);
            hand.sort_by_key(|card| (card.rank().value(), card.suit()));
        }
        self.deck = deck.deal(deck.len());
        self.crib.clear();
        self.starter = None;
        self.series.clear();
        self.last_player = None;
        self.show.clear();
        self.events.clear();
        self.phase = Phase::Discard;
        let [first, second] = self.computer_discard();
        self.lay_away(COMPUTER, first, second);
    }

    /// Deal the next hand, once the show is over and nobody has won.
    pub fn next_hand(&mut self) {
        if self.phase == Phase::Show && self.winner().is_none() {
            self.hand_number += 1;
            self.dealer = 1 - self.dealer;
            self.deal();
        }
    }

    /// The cards `player` holds: six while discarding, then the four kept.
    #[must_use]
    pub fn hand(&self, player: usize) -> &[Card] {
        &self.hands[player]
    }

    /// The cards `player` has still to lay in the play.
    #[must_use]
    pub fn unplayed(&self, player: usize) -> &[Card] {
        &self.unplayed[player]
    }

    /// The starter, once turned.
    #[must_use]
    pub const fn starter(&self) -> Option<Card> {
        self.starter
    }

    /// The crib's cards (face down until the show).
    #[must_use]
    pub fn crib(&self) -> &[Card] {
        &self.crib
    }

    /// The dealer, who owns the crib.
    #[must_use]
    pub const fn dealer(&self) -> usize {
        self.dealer
    }

    /// The player to lay a card in the play.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// What happens now.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// The cards laid since the count last started from 0.
    #[must_use]
    pub fn series(&self) -> &[Card] {
        &self.series
    }

    /// The running count of the play.
    #[must_use]
    pub fn count(&self) -> u32 {
        self.series.iter().copied().map(count_value).sum()
    }

    /// Each player's points.
    #[must_use]
    pub const fn scores(&self) -> [u32; 2] {
        self.scores
    }

    /// The hands and crib counted in the show, in counting order.
    #[must_use]
    pub fn show(&self) -> &[Counted] {
        &self.show
    }

    /// What happened this hand, oldest first.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The player who reached [`GAME_TARGET`], once one has.
    #[must_use]
    pub fn winner(&self) -> Option<usize> {
        (0..2).find(|&player| self.scores[player] >= GAME_TARGET)
    }

    /// Add `points` to `player`, unless the game is already won.
    fn score(&mut self, player: usize, points: u32) {
        if self.winner().is_none() {
            self.scores[player] = (self.scores[player] + points).min(GAME_TARGET);
        }
    }

    /// Lay your cards `first` and `second` away into the crib and start the play.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] outside the discard, and [`MoveError::BadDiscard`] for
    /// cards not in your hand or the same card twice.
    pub fn discard(&mut self, first: Card, second: Card) -> Result<(), MoveError> {
        if self.phase != Phase::Discard {
            return Err(MoveError::WrongPhase);
        }
        let hand = &self.hands[YOU];
        if first == second || !hand.contains(&first) || !hand.contains(&second) {
            return Err(MoveError::BadDiscard);
        }
        self.lay_away(YOU, first, second);
        self.start_play();
        Ok(())
    }

    fn lay_away(&mut self, player: usize, first: Card, second: Card) {
        self.hands[player].retain(|&card| card != first && card != second);
        self.crib.extend([first, second]);
    }

    /// Turn the starter and hand the first lay to the player who did not deal.
    fn start_play(&mut self) {
        let starter = self.deck.pop();
        self.starter = starter;
        if let Some(card) = starter {
            self.events.push(Event::Starter(card));
            if card.rank() == Rank::Jack {
                self.score(self.dealer, Points::StarterJack.value());
            }
        }
        self.unplayed = self.hands.clone();
        self.current = 1 - self.dealer;
        self.phase = Phase::Play;
    }

    /// Whether `player` holds a card that fits under 31.
    fn can_lay(&self, player: usize) -> bool {
        let count = self.count();
        self.unplayed[player]
            .iter()
            .any(|&card| count + count_value(card) <= MAX_COUNT)
    }

    /// Whether the player to move may lay `card` now.
    #[must_use]
    pub fn can_play(&self, card: Card) -> bool {
        self.phase == Phase::Play
            && self.unplayed[self.current].contains(&card)
            && self.count() + count_value(card) <= MAX_COUNT
    }

    /// Lay `card` for the player to move. Afterwards play passes on (with any go scored)
    /// until a player can lay a card, or moves to the show once every card is laid.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] outside the play and [`MoveError::TooHigh`] for a card that
    /// is not held or does not fit under 31.
    pub fn play(&mut self, card: Card) -> Result<(), MoveError> {
        if self.phase != Phase::Play {
            return Err(MoveError::WrongPhase);
        }
        if !self.can_play(card) {
            return Err(MoveError::TooHigh);
        }
        let player = self.current;
        let points = peg_points(&self.series, card);
        self.score(player, total(&points));
        self.unplayed[player].retain(|&held| held != card);
        self.series.push(card);
        self.last_player = Some(player);
        let count = self.count();
        self.events.push(Event::Played {
            player,
            card,
            count,
            points,
        });
        self.pass_on(player);
        Ok(())
    }

    /// Pass the turn on after `player` laid a card.
    fn pass_on(&mut self, player: usize) {
        let other = 1 - player;
        let count = self.count();
        if count < MAX_COUNT && self.can_lay(other) {
            self.current = other;
            return;
        }
        if count < MAX_COUNT && self.can_lay(player) {
            // The other player cannot go on, so this one keeps laying.
            if !self.unplayed[other].is_empty() {
                self.events.push(Event::Go { player: other });
            }
            self.current = player;
            return;
        }
        // Nobody can lay: the last card scores 1, unless it made 31.
        let point = count < MAX_COUNT;
        if point {
            self.score(player, Points::Go.value());
        }
        self.events.push(Event::Reset { player, point });
        self.series.clear();
        if self.unplayed.iter().all(Vec::is_empty) {
            self.count_show();
        } else {
            // The other player leads the next series, if they have cards left.
            self.current = if self.unplayed[other].is_empty() {
                player
            } else {
                other
            };
        }
    }

    /// Count the hand of the player who did not deal, then the dealer's, then the crib.
    fn count_show(&mut self) {
        let Some(starter) = self.starter else {
            return;
        };
        let pone = 1 - self.dealer;
        let order = [
            (pone, false, self.hands[pone].clone()),
            (self.dealer, false, self.hands[self.dealer].clone()),
            (self.dealer, true, self.crib.clone()),
        ];
        for (player, crib, cards) in order {
            let points = show_points(&cards, starter, crib);
            self.score(player, total(&points));
            self.show.push(Counted {
                player,
                crib,
                cards,
                points,
            });
        }
        self.phase = Phase::Show;
    }

    /// The two cards the computer would lay away from `player`'s six: those keeping the
    /// best four on average over every possible starter, give or take what they are
    /// likely to add to the crib.
    fn best_discard(&self, player: usize) -> [Card; 2] {
        let hand = &self.hands[player];
        let own_crib = self.dealer == player;
        // This player sees only their own cards: any other card may be the starter.
        let starters: Vec<Card> = Deck::standard()
            .cards()
            .iter()
            .copied()
            .filter(|card| !hand.contains(card))
            .collect();
        let mut best = (f64::MIN, [hand[0], hand[1]]);
        for first in 0..hand.len() {
            for second in first + 1..hand.len() {
                let kept: Vec<Card> = (0..hand.len())
                    .filter(|&index| index != first && index != second)
                    .map(|index| hand[index])
                    .collect();
                let laid = [hand[first], hand[second]];
                let sum: u32 = starters
                    .iter()
                    .map(|&starter| total(&show_points(&kept, starter, false)))
                    .sum();
                #[allow(clippy::cast_precision_loss)] // small counts
                let average = f64::from(sum) / starters.len() as f64;
                let crib = f64::from(crib_value(laid));
                let value = if own_crib {
                    average + crib
                } else {
                    average - crib
                };
                if value > best.0 {
                    best = (value, laid);
                }
            }
        }
        best.1
    }

    /// The computer's own discard.
    fn computer_discard(&self) -> [Card; 2] {
        self.best_discard(COMPUTER)
    }

    /// The two cards the computer would lay away in your place.
    #[must_use]
    pub fn suggested_discard(&self) -> Option<[Card; 2]> {
        (self.phase == Phase::Discard && self.hands[YOU].len() == DEALT)
            .then(|| self.best_discard(YOU))
    }

    /// The card the computer would lay as the player to move: the most points now, less
    /// a point for leaving a count the other player can easily turn into 15 or 31, and
    /// otherwise the highest card.
    #[must_use]
    pub fn suggested_play(&self) -> Option<Card> {
        let count = self.count();
        self.unplayed[self.current]
            .iter()
            .copied()
            .filter(|&card| self.can_play(card))
            .max_by_key(|&card| {
                let after = count + count_value(card);
                let points = total(&peg_points(&self.series, card));
                // A ten-card makes 15 from 5 and 31 from 21.
                let risky = u32::from(after == 5 || after == 21);
                (points * 2 + 2 - risky * 2, count_value(card))
            })
    }

    /// Let the computer lay its card, when it is its turn in the play.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] when it is not the computer's turn.
    pub fn computer_play(&mut self) -> Result<(), MoveError> {
        if self.phase != Phase::Play || self.current != COMPUTER {
            return Err(MoveError::WrongPhase);
        }
        let card = self.suggested_play().ok_or(MoveError::WrongPhase)?;
        self.play(card)
    }
}

/// A rough worth of two cards laid into a crib: a fifteen or a pair between them, a five,
/// and ranks close enough to join a run.
fn crib_value([first, second]: [Card; 2]) -> u32 {
    let fifteen = u32::from(count_value(first) + count_value(second) == 15) * 2;
    let pair = u32::from(first.rank() == second.rank()) * 2;
    let fives = u32::from(first.rank() == Rank::Five) + u32::from(second.rank() == Rank::Five);
    let close = u32::from(first.rank().value().abs_diff(second.rank().value()) <= 2);
    fifteen + pair + fives + close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Suit;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    fn points_of(hand: &[Card], starter: Card, crib: bool) -> u32 {
        total(&show_points(hand, starter, crib))
    }

    #[test]
    fn the_show_counts_fifteens_pairs_runs_flushes_and_nob() {
        let hand = [
            card(Rank::Four, Suit::Clubs),
            card(Rank::Five, Suit::Clubs),
            card(Rank::Five, Suit::Hearts),
            card(Rank::Six, Suit::Diamonds),
        ];
        // A double run of 4-5-6 (6), the pair of 5s (2), and fifteens: each 5 with the
        // King and 4+5+6 with each 5 (8): 16.
        assert_eq!(points_of(&hand, card(Rank::King, Suit::Spades), false), 16);
        let flush = [
            card(Rank::Two, Suit::Hearts),
            card(Rank::Four, Suit::Hearts),
            card(Rank::Eight, Suit::Hearts),
            card(Rank::Jack, Suit::Hearts),
        ];
        // With a heart starter: a flush of five and the Jack of the starter's suit.
        assert_eq!(
            points_of(&flush, card(Rank::Queen, Suit::Hearts), false),
            5 + 1
        );
        // Otherwise a flush of four, which a crib does not score.
        assert_eq!(points_of(&flush, card(Rank::Six, Suit::Spades), false), 4);
        assert_eq!(points_of(&flush, card(Rank::Six, Suit::Spades), true), 0);
    }

    #[test]
    fn the_play_scores_fifteens_pairs_and_runs() {
        let five = card(Rank::Five, Suit::Clubs);
        let ten = card(Rank::Ten, Suit::Hearts);
        assert_eq!(peg_points(&[ten], five), [Points::Fifteen]);
        let fives = [five, card(Rank::Five, Suit::Hearts)];
        assert_eq!(
            peg_points(&fives, card(Rank::Five, Suit::Spades)),
            [Points::Fifteen, Points::Pairs(3)]
        );
        let out_of_order = [
            card(Rank::Three, Suit::Clubs),
            card(Rank::Five, Suit::Clubs),
        ];
        assert_eq!(
            peg_points(&out_of_order, card(Rank::Four, Suit::Hearts)),
            [Points::Run(3)]
        );
        // A card between breaks the older run.
        let broken = [
            card(Rank::Three, Suit::Clubs),
            card(Rank::Four, Suit::Clubs),
            card(Rank::King, Suit::Clubs),
        ];
        assert_eq!(peg_points(&broken, card(Rank::Five, Suit::Hearts)), []);
    }

    #[test]
    fn a_game_plays_through_discard_play_and_show() {
        let mut game = Cribbage::new(3);
        assert_eq!(game.crib().len(), 2, "the computer lays away at once");
        let [first, second] = game.suggested_discard().expect("six cards to choose from");
        assert_eq!(game.discard(first, first), Err(MoveError::BadDiscard));
        game.discard(first, second).expect("two of your cards");
        assert_eq!(game.phase(), Phase::Play);
        assert_eq!(game.hand(YOU).len(), KEPT);
        assert_eq!(
            game.current(),
            YOU,
            "the player who did not deal lays first"
        );

        while game.phase() == Phase::Play {
            if game.current() == COMPUTER {
                game.computer_play().expect("the computer's turn");
            } else {
                let card = game.suggested_play().expect("a card that fits");
                game.play(card).expect("a legal card");
            }
            assert!(game.count() <= MAX_COUNT);
        }
        assert_eq!(game.phase(), Phase::Show);
        assert_eq!(game.show().len(), 3);
        assert!(game.show()[2].crib);
        assert_eq!(game.show()[2].player, game.dealer());
        let laid: usize = game
            .events()
            .iter()
            .filter(|event| matches!(event, Event::Played { .. }))
            .count();
        assert_eq!(laid, 2 * KEPT);

        let dealer = game.dealer();
        game.next_hand();
        assert_eq!(game.dealer(), 1 - dealer);
        assert_eq!(game.phase(), Phase::Discard);
    }

    #[test]
    fn computer_games_reach_121() {
        for seed in 0..3 {
            let mut game = Cribbage::new(seed);
            for _ in 0..1000 {
                if game.winner().is_some() {
                    break;
                }
                match game.phase() {
                    Phase::Discard => {
                        let [first, second] = game.suggested_discard().expect("six cards");
                        game.discard(first, second).expect("legal");
                    }
                    Phase::Play if game.current() == COMPUTER => {
                        game.computer_play().expect("legal");
                    }
                    Phase::Play => {
                        let card = game.suggested_play().expect("a card");
                        game.play(card).expect("legal");
                    }
                    Phase::Show => game.next_hand(),
                }
            }
            assert!(game.winner().is_some(), "seed {seed} finished");
            assert_eq!(game.scores().iter().max(), Some(&GAME_TARGET));
        }
    }
}
