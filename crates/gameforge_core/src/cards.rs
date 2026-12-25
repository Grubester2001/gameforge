//! Playing cards: suits, ranks, cards and a 52-card deck with reproducible shuffles.

use std::fmt;

use rand::Rng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

/// One of the four French suits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Suit {
    /// Black suit, shaped like a clover leaf.
    Clubs,
    /// Red suit, shaped like a rhombus.
    Diamonds,
    /// Red suit, shaped like a heart.
    Hearts,
    /// Black suit, shaped like an upside-down heart with a stem.
    Spades,
}

/// The color of a suit, used by solitaire games that alternate colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SuitColor {
    /// Hearts and diamonds.
    Red,
    /// Clubs and spades.
    Black,
}

impl Suit {
    /// All suits in bridge order (clubs, diamonds, hearts, spades).
    pub const ALL: [Self; 4] = [Self::Clubs, Self::Diamonds, Self::Hearts, Self::Spades];

    /// Whether the suit is red or black.
    #[must_use]
    pub const fn color(self) -> SuitColor {
        match self {
            Self::Diamonds | Self::Hearts => SuitColor::Red,
            Self::Clubs | Self::Spades => SuitColor::Black,
        }
    }

    /// Lower-case plural name, such as "hearts".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Clubs => "clubs",
            Self::Diamonds => "diamonds",
            Self::Hearts => "hearts",
            Self::Spades => "spades",
        }
    }

    /// Plural name with a capital letter, for buttons, such as "Hearts".
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Clubs => "Clubs",
            Self::Diamonds => "Diamonds",
            Self::Hearts => "Hearts",
            Self::Spades => "Spades",
        }
    }
}

/// A card rank from Ace to King.
///
/// The discriminants run Ace = 1 to King = 13. Games that treat the Ace as high use
/// [`Rank::high_value`]; sequence-building games such as solitaire use [`Rank::value`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(missing_docs)] // Variant names are the rank names.
pub enum Rank {
    Ace = 1,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
}

impl Rank {
    /// All ranks from Ace to King.
    pub const ALL: [Self; 13] = [
        Self::Ace,
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Five,
        Self::Six,
        Self::Seven,
        Self::Eight,
        Self::Nine,
        Self::Ten,
        Self::Jack,
        Self::Queen,
        Self::King,
    ];

    /// Value with the Ace low: Ace = 1, Two = 2, ..., King = 13.
    #[must_use]
    pub const fn value(self) -> u8 {
        self as u8
    }

    /// Value with the Ace high: Two = 2, ..., King = 13, Ace = 14.
    #[must_use]
    pub const fn high_value(self) -> u8 {
        match self {
            Self::Ace => 14,
            other => other as u8,
        }
    }

    /// The rank one above this one in Ace-low order, or `None` for the King.
    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::King => None,
            // Discriminants are contiguous, so `value()` (1 to 12 here) indexes the next rank.
            other => Some(Self::ALL[other.value() as usize]),
        }
    }

    /// The rank as said aloud: "Ace", "2" to "10", "Jack", "Queen", "King".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ace => "Ace",
            Self::Jack => "Jack",
            Self::Queen => "Queen",
            Self::King => "King",
            Self::Two
            | Self::Three
            | Self::Four
            | Self::Five
            | Self::Six
            | Self::Seven
            | Self::Eight
            | Self::Nine
            | Self::Ten => self.label(),
        }
    }

    /// Short label printed on the card corner: "A", "2" to "10", "J", "Q", "K".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ace => "A",
            Self::Two => "2",
            Self::Three => "3",
            Self::Four => "4",
            Self::Five => "5",
            Self::Six => "6",
            Self::Seven => "7",
            Self::Eight => "8",
            Self::Nine => "9",
            Self::Ten => "10",
            Self::Jack => "J",
            Self::Queen => "Q",
            Self::King => "K",
        }
    }

    /// Plural name for sentences such as "asked for Sixes".
    #[must_use]
    pub const fn plural(self) -> &'static str {
        match self {
            Self::Ace => "Aces",
            Self::Two => "Twos",
            Self::Three => "Threes",
            Self::Four => "Fours",
            Self::Five => "Fives",
            Self::Six => "Sixes",
            Self::Seven => "Sevens",
            Self::Eight => "Eights",
            Self::Nine => "Nines",
            Self::Ten => "Tens",
            Self::Jack => "Jacks",
            Self::Queen => "Queens",
            Self::King => "Kings",
        }
    }
}

/// A playing card. It is two bytes and `Copy`, so it is passed by value like an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Card {
    rank: Rank,
    suit: Suit,
}

impl Card {
    /// Create a card.
    #[must_use]
    pub const fn new(rank: Rank, suit: Suit) -> Self {
        Self { rank, suit }
    }

    /// The card's rank.
    #[must_use]
    pub const fn rank(self) -> Rank {
        self.rank
    }

    /// The card's suit.
    #[must_use]
    pub const fn suit(self) -> Suit {
        self.suit
    }
}

impl fmt::Display for Card {
    /// Formats as "Queen of hearts" or "7 of clubs".
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} of {}", self.rank.name(), self.suit.name())
    }
}

/// A solitaire tableau column: cards bottom first, of which the first `face_down` are hidden.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Column {
    pub(crate) cards: Vec<Card>,
    pub(crate) face_down: usize,
}

impl Column {
    /// All cards, bottom first.
    #[must_use]
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }

    /// How many cards at the bottom are face down.
    #[must_use]
    pub const fn face_down(&self) -> usize {
        self.face_down
    }

    /// The face-up cards, bottom first.
    #[must_use]
    pub fn face_up(&self) -> &[Card] {
        self.cards.get(self.face_down..).unwrap_or_default()
    }

    /// Turn the top card face up when the face-up cards above it have all left.
    pub(crate) fn reveal_top(&mut self) {
        self.face_down = self.face_down.min(self.cards.len().saturating_sub(1));
    }
}

/// An ordered pile of cards; the top of the deck is the end of the vector. The default deck
/// is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deck {
    cards: Vec<Card>,
}

impl Deck {
    /// Number of cards in a standard deck.
    pub const STANDARD_SIZE: usize = 52;

    /// A standard 52-card deck in suit-then-rank order, unshuffled.
    #[must_use]
    pub fn standard() -> Self {
        Self::from_suits(&Suit::ALL)
    }

    /// One full set of 13 ranks for each entry of `suits`, in order, unshuffled.
    ///
    /// Repeating suits builds multi-deck games: Spider Solitaire with one suit uses eight
    /// sets of spades.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::cards::{Deck, Suit};
    ///
    /// let two_decks = Deck::from_suits(&[Suit::ALL, Suit::ALL].concat());
    /// assert_eq!(two_decks.len(), 104);
    /// ```
    #[must_use]
    pub fn from_suits(suits: &[Suit]) -> Self {
        let cards = suits
            .iter()
            .flat_map(|&suit| Rank::ALL.iter().map(move |&rank| Card::new(rank, suit)))
            .collect();
        Self { cards }
    }

    /// Shuffle uniformly (Fisher-Yates) using `rng`.
    ///
    /// Pass a seeded generator, such as `StdRng::seed_from_u64(42)`, to get the same deal
    /// every time, which numbered deals and tests rely on.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::cards::Deck;
    /// use rand::{SeedableRng, rngs::StdRng};
    ///
    /// let mut first = Deck::standard();
    /// let mut second = Deck::standard();
    /// first.shuffle(&mut StdRng::seed_from_u64(7));
    /// second.shuffle(&mut StdRng::seed_from_u64(7));
    /// assert_eq!(first, second);
    /// ```
    pub fn shuffle<R: Rng + ?Sized>(&mut self, rng: &mut R) {
        self.cards.shuffle(rng);
    }

    /// Remove and return the top card, or `None` when the deck is empty.
    pub fn draw(&mut self) -> Option<Card> {
        self.cards.pop()
    }

    /// Remove up to `count` cards from the top, returned top card first.
    pub fn deal(&mut self, count: usize) -> Vec<Card> {
        let split = self.cards.len().saturating_sub(count);
        let mut dealt = self.cards.split_off(split);
        dealt.reverse();
        dealt
    }

    /// Number of cards left.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cards.len()
    }

    /// Whether no cards are left.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// The remaining cards, bottom first.
    #[must_use]
    pub fn cards(&self) -> &[Card] {
        &self.cards
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn standard_deck_has_52_distinct_cards() {
        let deck = Deck::standard();

        let distinct: HashSet<Card> = deck.cards().iter().copied().collect();

        assert_eq!(deck.len(), Deck::STANDARD_SIZE);
        assert_eq!(distinct.len(), Deck::STANDARD_SIZE);
    }

    #[test]
    fn shuffle_is_reproducible_per_seed_and_keeps_every_card() {
        let mut first = Deck::standard();
        let mut second = Deck::standard();
        let mut other_seed = Deck::standard();

        first.shuffle(&mut StdRng::seed_from_u64(1));
        second.shuffle(&mut StdRng::seed_from_u64(1));
        other_seed.shuffle(&mut StdRng::seed_from_u64(2));

        assert_eq!(first, second);
        assert_ne!(first, other_seed);
        let cards: HashSet<Card> = first.cards().iter().copied().collect();
        assert_eq!(cards.len(), Deck::STANDARD_SIZE);
    }

    #[test]
    fn deal_takes_from_the_top_in_order_and_stops_when_empty() {
        let mut deck = Deck::standard();
        let top_two = [deck.cards()[51], deck.cards()[50]];

        let dealt = deck.deal(2);
        let rest = deck.deal(100);

        assert_eq!(dealt, top_two);
        assert_eq!(rest.len(), 50);
        assert!(deck.is_empty());
        assert_eq!(deck.draw(), None);
    }

    #[test]
    fn two_decks_hold_104_cards_with_each_card_twice() {
        let deck = Deck::from_suits(&[Suit::ALL, Suit::ALL].concat());

        let ace_of_spades = Card::new(Rank::Ace, Suit::Spades);
        let copies = deck
            .cards()
            .iter()
            .filter(|&&card| card == ace_of_spades)
            .count();

        assert_eq!(deck.len(), 104);
        assert_eq!(copies, 2);
    }

    #[test]
    fn rank_values_next_and_labels() {
        assert_eq!(Rank::Ace.value(), 1);
        assert_eq!(Rank::Ace.high_value(), 14);
        assert_eq!(Rank::King.high_value(), 13);
        assert_eq!(Rank::Ten.next(), Some(Rank::Jack));
        assert_eq!(Rank::King.next(), None);
        assert_eq!(Rank::Ten.label(), "10");
        assert_eq!(Rank::Six.plural(), "Sixes");
        assert!(
            Rank::ALL
                .iter()
                .enumerate()
                .all(|(i, r)| usize::from(r.value()) == i + 1)
        );
    }

    #[test]
    fn suit_colors_and_card_display() {
        assert_eq!(Suit::Hearts.color(), SuitColor::Red);
        assert_eq!(Suit::Spades.color(), SuitColor::Black);
        assert_eq!(
            Card::new(Rank::Queen, Suit::Hearts).to_string(),
            "Queen of hearts"
        );
        assert_eq!(Card::new(Rank::Ten, Suit::Clubs).to_string(), "10 of clubs");
    }
}
