//! Poker hand evaluation, shared by Five-Card Draw and Texas Hold 'em.
//!
//! [`evaluate`] finds the best five-card hand among 5 to 7 cards and returns a [`HandValue`]
//! that compares directly: a larger value is a stronger hand, and equal values split the pot.
//! It works on bit masks and rank counts, with no heap allocation, so it is cheap enough to
//! run millions of times when simulating odds, which [`equity`] does in parallel.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck};

/// The kind of poker hand, weakest first, so `<` compares strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[allow(missing_docs)] // Variant names are the standard hand names.
pub enum HandCategory {
    HighCard,
    OnePair,
    TwoPair,
    ThreeOfAKind,
    Straight,
    Flush,
    FullHouse,
    FourOfAKind,
    StraightFlush,
}

impl HandCategory {
    const ALL: [Self; 9] = [
        Self::HighCard,
        Self::OnePair,
        Self::TwoPair,
        Self::ThreeOfAKind,
        Self::Straight,
        Self::Flush,
        Self::FullHouse,
        Self::FourOfAKind,
        Self::StraightFlush,
    ];

    /// Display name, such as "Full house".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::HighCard => "High card",
            Self::OnePair => "One pair",
            Self::TwoPair => "Two pair",
            Self::ThreeOfAKind => "Three of a kind",
            Self::Straight => "Straight",
            Self::Flush => "Flush",
            Self::FullHouse => "Full house",
            Self::FourOfAKind => "Four of a kind",
            Self::StraightFlush => "Straight flush",
        }
    }
}

/// The strength of a poker hand. Compare values with `<`, `>` and `==`.
///
/// Internally the category sits in bits 20 and up, followed by up to five 4-bit ranks in
/// tie-break order, so one integer comparison ranks any two hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HandValue(u32);

impl HandValue {
    const CATEGORY_SHIFT: u32 = 20;

    /// The hand's category, such as [`HandCategory::Flush`].
    #[must_use]
    pub fn category(self) -> HandCategory {
        // The shift leaves only the category index (0 to 8), written by `pack`.
        HandCategory::ALL[(self.0 >> Self::CATEGORY_SHIFT) as usize]
    }
}

/// Why a set of cards could not be evaluated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EvaluateError {
    /// Poker hands are made from 5, 6 or 7 cards.
    #[error("a poker hand needs 5 to 7 cards, but {0} were given")]
    WrongCardCount(usize),
}

/// Find the best five-card poker hand among `cards`.
///
/// # Arguments
///
/// * `cards` - 5 to 7 distinct cards, such as two hole cards plus five community cards.
///
/// # Returns
///
/// The value of the best hand; compare two results to find the winner.
///
/// # Errors
///
/// Returns [`EvaluateError::WrongCardCount`] if fewer than 5 or more than 7 cards are given.
///
/// # Examples
///
/// ```
/// use gameforge_core::cards::{Card, Rank, Suit};
/// use gameforge_core::poker::{HandCategory, evaluate};
///
/// let hand = [
///     Card::new(Rank::Ace, Suit::Hearts),
///     Card::new(Rank::Ace, Suit::Spades),
///     Card::new(Rank::Ace, Suit::Clubs),
///     Card::new(Rank::Nine, Suit::Hearts),
///     Card::new(Rank::Nine, Suit::Diamonds),
/// ];
/// let value = evaluate(&hand)?;
/// assert_eq!(value.category(), HandCategory::FullHouse);
/// # Ok::<(), gameforge_core::poker::EvaluateError>(())
/// ```
pub fn evaluate(cards: &[Card]) -> Result<HandValue, EvaluateError> {
    if !(5..=7).contains(&cards.len()) {
        return Err(EvaluateError::WrongCardCount(cards.len()));
    }
    Ok(value_of(cards))
}

/// The best hand among `cards`, which the caller has checked are 5 to 7.
fn value_of(cards: &[Card]) -> HandValue {
    // Bit i of a mask stands for rank index i: 0 = Two, ..., 12 = Ace.
    let mut suit_masks = [0_u16; 4];
    let mut counts = [0_u8; 13];
    for card in cards {
        let index = card.rank().high_value() - 2;
        suit_masks[card.suit() as usize] |= 1 << index;
        counts[usize::from(index)] += 1;
    }
    let all_ranks = suit_masks.iter().fold(0, |acc, mask| acc | mask);

    let flush = suit_masks
        .iter()
        .copied()
        .find(|mask| mask.count_ones() >= 5);
    if let Some(top) = flush.and_then(straight_top) {
        return pack(HandCategory::StraightFlush, &[top]);
    }

    // Ranks grouped by how many copies were dealt, each list highest first.
    let mut quads = None;
    let mut trips = [None; 2];
    let mut pairs = [None; 3];
    for index in (0..13_u8).rev() {
        match counts[usize::from(index)] {
            4 => quads = Some(index),
            3 => push(&mut trips, index),
            2 => push(&mut pairs, index),
            _ => {}
        }
    }

    if let Some(quad) = quads {
        return with_kickers(HandCategory::FourOfAKind, &[quad], all_ranks, 1);
    }
    if let Some(high_trips) = trips[0] {
        // The pair part can come from a second set of trips.
        if let Some(pair) = trips[1].max(pairs[0]) {
            return pack(HandCategory::FullHouse, &[high_trips, pair]);
        }
    }
    if let Some(mask) = flush {
        return with_kickers(HandCategory::Flush, &[], mask, 5);
    }
    if let Some(top) = straight_top(all_ranks) {
        return pack(HandCategory::Straight, &[top]);
    }
    if let Some(trip) = trips[0] {
        return with_kickers(HandCategory::ThreeOfAKind, &[trip], all_ranks, 2);
    }
    match pairs {
        [Some(high), Some(low), _] => {
            with_kickers(HandCategory::TwoPair, &[high, low], all_ranks, 1)
        }
        [Some(pair), None, _] => with_kickers(HandCategory::OnePair, &[pair], all_ranks, 3),
        _ => with_kickers(HandCategory::HighCard, &[], all_ranks, 5),
    }
}

/// A hand as one player sees it, for [`equity`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot<'a> {
    /// The player's own cards; every opponent holds as many unseen cards.
    pub hole: &'a [Card],
    /// Community cards dealt so far.
    pub board: &'a [Card],
    /// Community cards there will be in the end: 5 in Hold 'em, 0 in Five-Card Draw.
    pub board_size: usize,
    /// Opponents still in the hand.
    pub opponents: usize,
}

/// Deals simulated per parallel task: enough to outweigh the cost of starting one.
const SAMPLES_PER_TASK: u32 = 512;

/// Estimate the chance of winning from `spot` by dealing the unseen cards at random.
///
/// Each sample deals the opponents' cards and the rest of the board from the cards the
/// player cannot see, and scores 1 for a win and 1/n for an n-way tie. Samples run in
/// parallel on every core, each task with its own generator seeded from `seed`, so the same
/// arguments always give the same answer.
///
/// # Arguments
///
/// * `spot` - The player's cards, the board and the number of opponents. Opponents are
///   limited to what the remaining cards can deal.
/// * `samples` - Deals to simulate; 0 counts as 1. The error shrinks as 1/sqrt(samples).
/// * `seed` - Seed for the deals.
///
/// # Returns
///
/// The share of the pot expected, from 0 to 1; 1 with no opponents.
///
/// # Errors
///
/// Returns [`EvaluateError::WrongCardCount`] unless there is at least one hole card and the
/// hole cards plus the final board make 5 to 7 cards.
///
/// # Examples
///
/// ```
/// use gameforge_core::cards::{Card, Rank, Suit};
/// use gameforge_core::poker::{Spot, equity};
///
/// let aces = [Card::new(Rank::Ace, Suit::Hearts), Card::new(Rank::Ace, Suit::Spades)];
/// let spot = Spot { hole: &aces, board: &[], board_size: 5, opponents: 1 };
/// let chance = equity(spot, 20_000, 7)?;
/// assert!((0.82..0.88).contains(&chance), "pocket aces win about 85%");
/// # Ok::<(), gameforge_core::poker::EvaluateError>(())
/// ```
pub fn equity(spot: Spot<'_>, samples: u32, seed: u64) -> Result<f64, EvaluateError> {
    let hand_size = spot.hole.len() + spot.board_size;
    let Some(&first_hole) = spot.hole.first() else {
        return Err(EvaluateError::WrongCardCount(hand_size));
    };
    if !(5..=7).contains(&hand_size) || spot.board.len() > spot.board_size {
        return Err(EvaluateError::WrongCardCount(hand_size));
    }
    let hole_size = spot.hole.len();
    let unseen: Vec<Card> = Deck::standard()
        .cards()
        .iter()
        .copied()
        .filter(|card| !spot.hole.contains(card) && !spot.board.contains(card))
        .collect();
    let runout = spot.board_size - spot.board.len();
    let opponents = spot.opponents.min((unseen.len() - runout) / hole_size);
    if opponents == 0 {
        return Ok(1.0);
    }
    let needed = runout + opponents * hole_size;
    let samples = samples.max(1);

    // `into_par_iter` (from rayon) spreads the tasks across a thread pool, like a
    // multiprocessing pool map in Python; `sum` adds the results from every thread.
    let total: f64 = (0..samples.div_ceil(SAMPLES_PER_TASK))
        .into_par_iter()
        .map(|task| {
            let mut rng = StdRng::seed_from_u64(seed ^ (u64::from(task) << 32));
            let mut deck = unseen.clone();
            // Fixed-size buffers on the stack; only the first `hand_size` cards are used.
            let mut mine = [first_hole; 7];
            mine[..hole_size].copy_from_slice(spot.hole);
            mine[hole_size..hole_size + spot.board.len()].copy_from_slice(spot.board);
            let mut theirs = mine;
            let count = SAMPLES_PER_TASK.min(samples - task * SAMPLES_PER_TASK);
            (0..count)
                .map(|_| {
                    // Shuffle just the cards needed to the end of the deck and use those.
                    let (dealt, _) = deck.partial_shuffle(&mut rng, needed);
                    let (board_cards, hole_cards) = dealt.split_at(runout);
                    mine[hole_size + spot.board.len()..hand_size].copy_from_slice(board_cards);
                    theirs[hole_size..hand_size].copy_from_slice(&mine[hole_size..hand_size]);
                    let my_value = value_of(&mine[..hand_size]);
                    let mut ties = 1_u32;
                    for opponent in hole_cards.chunks_exact(hole_size) {
                        theirs[..hole_size].copy_from_slice(opponent);
                        match value_of(&theirs[..hand_size]).cmp(&my_value) {
                            std::cmp::Ordering::Greater => return 0.0,
                            std::cmp::Ordering::Equal => ties += 1,
                            std::cmp::Ordering::Less => {}
                        }
                    }
                    1.0 / f64::from(ties)
                })
                .sum::<f64>()
        })
        .sum();
    Ok(total / f64::from(samples))
}

/// Put `value` into the first empty slot, keeping earlier (higher) entries.
fn push<const N: usize>(slots: &mut [Option<u8>; N], value: u8) {
    if let Some(slot) = slots.iter_mut().find(|slot| slot.is_none()) {
        *slot = Some(value);
    }
}

/// The high card of the best straight in `mask`, or `None`.
///
/// The Ace also counts low, so A-2-3-4-5 (the "wheel") is a straight with Five high.
fn straight_top(mask: u16) -> Option<u8> {
    // Shift up one bit and copy the Ace (bit 12) into bit 0, so bit k means value k + 1.
    let extended = (mask << 1) | ((mask >> 12) & 1);
    (0..=9_u8)
        .rev()
        .find(|&low| (extended >> low) & 0b1_1111 == 0b1_1111)
        // The top card of a run starting at bit `low` sits at bit low + 4; store it as an
        // index comparable with other straights (wheel = 3, Ace-high = 12).
        .map(|low| low + 3)
}

/// Pack `ranks` plus the `kicker_count` highest ranks in `available` not already used.
fn with_kickers(
    category: HandCategory,
    ranks: &[u8],
    available: u16,
    kicker_count: usize,
) -> HandValue {
    let used = ranks.iter().fold(0_u16, |acc, &rank| acc | (1 << rank));
    let mut all = [0_u8; 5];
    all[..ranks.len()].copy_from_slice(ranks);
    let kickers = (0..13_u8)
        .rev()
        .filter(|&rank| available & !used & (1 << rank) != 0)
        .take(kicker_count);
    let mut length = ranks.len();
    for kicker in kickers {
        all[length] = kicker;
        length += 1;
    }
    pack(category, &all[..length])
}

/// Combine a category and tie-break ranks into one comparable integer.
fn pack(category: HandCategory, ranks: &[u8]) -> HandValue {
    let ranks_bits = ranks
        .iter()
        .enumerate()
        .fold(0_u32, |acc, (position, &rank)| {
            // Position 0 is the most significant tie-breaker.
            acc | (u32::from(rank) << (16 - 4 * position))
        });
    HandValue(((category as u32) << HandValue::CATEGORY_SHIFT) | ranks_bits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{Deck, Rank, Suit};

    /// Parse "AS KH 10D" style card lists.
    fn hand(text: &str) -> Vec<Card> {
        text.split_whitespace()
            .map(|token| {
                let (rank, suit) = token.split_at(token.len() - 1);
                let rank = Rank::ALL
                    .into_iter()
                    .find(|candidate| candidate.label() == rank)
                    .expect("test rank label");
                let suit = match suit {
                    "C" => Suit::Clubs,
                    "D" => Suit::Diamonds,
                    "H" => Suit::Hearts,
                    "S" => Suit::Spades,
                    other => panic!("unknown suit {other}"),
                };
                Card::new(rank, suit)
            })
            .collect()
    }

    fn value(text: &str) -> HandValue {
        evaluate(&hand(text)).expect("valid test hand")
    }

    #[test]
    fn recognizes_every_category() {
        let cases = [
            ("AS KS QS JS 10S", HandCategory::StraightFlush),
            ("9C 9D 9H 9S 2C", HandCategory::FourOfAKind),
            ("3C 3D 3H 7S 7C", HandCategory::FullHouse),
            ("2H 7H 9H JH KH", HandCategory::Flush),
            ("5C 6D 7H 8S 9C", HandCategory::Straight),
            ("QC QD QH 4S 2C", HandCategory::ThreeOfAKind),
            ("JC JD 4H 4S AC", HandCategory::TwoPair),
            ("10C 10D 4H 6S AC", HandCategory::OnePair),
            ("2C 5D 9H JS KC", HandCategory::HighCard),
        ];

        for (text, category) in cases {
            assert_eq!(value(text).category(), category, "{text}");
        }
    }

    #[test]
    fn wheel_is_the_lowest_straight() {
        let wheel = value("AC 2D 3H 4S 5C");
        let six_high = value("2D 3H 4S 5C 6D");

        assert_eq!(wheel.category(), HandCategory::Straight);
        assert!(wheel < six_high);
        assert!(value("AH 2H 3H 4H 5H") < value("2H 3H 4H 5H 6H"));
    }

    #[test]
    fn kickers_break_ties_and_equal_hands_split() {
        assert!(value("AC AD KH 8S 3C") > value("AH AS QD JC 10C"));
        assert!(value("KC KD 5H 5S 9C") > value("KH KS 5D 5C 8C"));
        assert_eq!(value("2C 5D 9H JS KC"), value("2D 5H 9S JC KD"));
    }

    #[test]
    fn seven_cards_use_the_best_five() {
        let board_full_house = value("3C 3D 3H 7S 7C 7D 2C");
        let flush_over_straight = value("4H 5H 6H 7C 8H 2H 3D");

        assert_eq!(board_full_house.category(), HandCategory::FullHouse);
        assert_eq!(board_full_house, value("7S 7C 7D 3C 3D"));
        assert_eq!(flush_over_straight.category(), HandCategory::Flush);
    }

    #[test]
    fn three_pairs_keep_the_best_kicker() {
        assert_eq!(value("AC AD KH KS QC QD 2C"), value("AC AD KH KS QC"));
    }

    #[test]
    fn rejects_wrong_card_counts() {
        let four = hand("AC AD KH KS");
        let eight = hand("AC AD KH KS QC QD 2C 3C");

        assert_eq!(evaluate(&four), Err(EvaluateError::WrongCardCount(4)));
        assert_eq!(evaluate(&eight), Err(EvaluateError::WrongCardCount(8)));
    }

    #[test]
    fn all_five_card_hands_match_known_category_counts() {
        let deck = Deck::standard();
        let cards = deck.cards();
        let mut counts = [0_u32; 9];

        for a in 0..52 {
            for b in a + 1..52 {
                for c in b + 1..52 {
                    for d in c + 1..52 {
                        for e in d + 1..52 {
                            let five = [cards[a], cards[b], cards[c], cards[d], cards[e]];
                            let category = evaluate(&five).expect("five cards").category();
                            counts[category as usize] += 1;
                        }
                    }
                }
            }
        }

        assert_eq!(
            counts,
            [
                1_302_540, 1_098_240, 123_552, 54_912, 10_200, 5_108, 3_744, 624, 40
            ]
        );
    }

    #[test]
    fn equity_matches_known_matchups() {
        let aces = hand("AS AH");
        let heads_up = Spot {
            hole: &aces,
            board: &[],
            board_size: 5,
            opponents: 1,
        };
        let against_five = Spot {
            opponents: 5,
            ..heads_up
        };

        let one = equity(heads_up, 40_000, 1).expect("valid spot");
        let five = equity(against_five, 40_000, 1).expect("valid spot");

        assert!((0.83..0.87).contains(&one), "{one}");
        assert!((0.45..0.53).contains(&five), "{five}");
    }

    #[test]
    fn equity_is_certain_with_the_nuts_and_repeatable() {
        let royal = hand("AS KS");
        let board = hand("QS JS 10S 2H 3D");
        let spot = Spot {
            hole: &royal,
            board: &board,
            board_size: 5,
            opponents: 3,
        };
        let draw_spot = Spot {
            hole: &royal,
            board: &[],
            board_size: 5,
            opponents: 0,
        };

        assert!((equity(spot, 1000, 9).expect("valid") - 1.0).abs() < f64::EPSILON);
        assert!((equity(draw_spot, 10, 9).expect("valid") - 1.0).abs() < f64::EPSILON);
        assert_eq!(
            equity(spot, 3000, 4).expect("valid").to_bits(),
            equity(spot, 3000, 4).expect("valid").to_bits()
        );
    }

    #[test]
    fn equity_handles_five_card_hands_and_rejects_bad_sizes() {
        let full_house = hand("KS KH KD 2S 2H");
        let five_card = Spot {
            hole: &full_house,
            board: &[],
            board_size: 0,
            opponents: 2,
        };
        let too_few = Spot {
            hole: &full_house[..2],
            board: &[],
            board_size: 0,
            opponents: 1,
        };

        assert!(equity(five_card, 5000, 2).expect("valid") > 0.98);
        assert_eq!(
            equity(too_few, 10, 0),
            Err(EvaluateError::WrongCardCount(2))
        );
    }
}
