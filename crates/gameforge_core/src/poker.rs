//! Poker hand evaluation, shared by Five-Card Draw and Texas Hold 'em.
//!
//! [`evaluate`] finds the best five-card hand among 5 to 7 cards and returns a [`HandValue`]
//! that compares directly: a larger value is a stronger hand, and equal values split the pot.
//! It works on bit masks and rank counts, with no heap allocation, so it is cheap enough to
//! run millions of times when simulating odds.

use thiserror::Error;

use crate::cards::Card;

/// The kind of poker hand, weakest first, so `<` compares strength.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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
        return Ok(pack(HandCategory::StraightFlush, &[top]));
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
        return Ok(with_kickers(
            HandCategory::FourOfAKind,
            &[quad],
            all_ranks,
            1,
        ));
    }
    if let Some(high_trips) = trips[0] {
        // The pair part can come from a second set of trips.
        if let Some(pair) = trips[1].max(pairs[0]) {
            return Ok(pack(HandCategory::FullHouse, &[high_trips, pair]));
        }
    }
    if let Some(mask) = flush {
        return Ok(with_kickers(HandCategory::Flush, &[], mask, 5));
    }
    if let Some(top) = straight_top(all_ranks) {
        return Ok(pack(HandCategory::Straight, &[top]));
    }
    if let Some(trip) = trips[0] {
        return Ok(with_kickers(
            HandCategory::ThreeOfAKind,
            &[trip],
            all_ranks,
            2,
        ));
    }
    Ok(match pairs {
        [Some(high), Some(low), _] => {
            with_kickers(HandCategory::TwoPair, &[high, low], all_ranks, 1)
        }
        [Some(pair), None, _] => with_kickers(HandCategory::OnePair, &[pair], all_ranks, 3),
        _ => with_kickers(HandCategory::HighCard, &[], all_ranks, 5),
    })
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
}
