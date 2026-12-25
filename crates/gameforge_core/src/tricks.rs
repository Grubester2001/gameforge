//! Pieces shared by the four-player trick-taking games (Hearts, Spades and Euchre): who
//! wins a trick, partnerships, and sorting a hand by suit.
//!
//! Seat 0 is the person at the screen; seats 1, 2 and 3 sit to the left, across and to the
//! right, and play moves to the left (seat numbers go up). In the partnership games seats 0
//! and 2 are one team and seats 1 and 3 the other.

use serde::{Deserialize, Serialize};

use crate::cards::{Card, Suit};

/// Players at the table.
pub const PLAYERS: usize = 4;

/// A card played to a trick, with the seat that played it.
pub type Play = (usize, Card);

/// A finished trick, kept so the table can show it until the next one starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trick {
    /// Each card with the seat that played it, in playing order.
    pub cards: Vec<Play>,
    /// The seat that took the trick.
    pub winner: usize,
}

impl Trick {
    /// Close the trick in progress: move its cards into a finished trick and leave an empty
    /// one in their place, so no card is copied.
    ///
    /// # Arguments
    ///
    /// * `trick` - The cards played so far; emptied by this call.
    /// * `strength` - How strongly each card competes, as in [`winner`].
    #[must_use]
    pub fn close(trick: &mut Vec<Play>, strength: impl Fn(Card) -> u8) -> Self {
        let winner = winner(trick, strength);
        // `mem::take` swaps in an empty `Vec` (which does not allocate) and hands back the
        // old one, like Python's `cards, trick = trick, []`.
        let cards = std::mem::take(trick);
        trick.reserve(PLAYERS);
        Self { cards, winner }
    }
}

/// The seat that wins `trick`.
///
/// # Arguments
///
/// * `trick` - The cards played, in order; the first was led.
/// * `strength` - How strongly a card competes: 0 for a card that cannot win (off suit and
///   not trump), and otherwise higher for stronger cards. The led card must score above 0.
///
/// # Returns
///
/// The seat of the strongest card, or 0 for an empty trick.
///
/// # Examples
///
/// ```
/// use gameforge_core::cards::{Card, Rank, Suit};
/// use gameforge_core::tricks::winner;
///
/// let trick = [
///     (1, Card::new(Rank::Ten, Suit::Hearts)),
///     (2, Card::new(Rank::Ace, Suit::Clubs)),
///     (3, Card::new(Rank::Two, Suit::Spades)),
/// ];
/// // Spades are trump; otherwise only the led suit counts.
/// let strength = |card: Card| match card.suit() {
///     Suit::Spades => 20 + card.rank().high_value(),
///     Suit::Hearts => card.rank().high_value(),
///     _ => 0,
/// };
/// assert_eq!(winner(&trick, strength), 3);
/// ```
pub fn winner(trick: &[Play], strength: impl Fn(Card) -> u8) -> usize {
    trick
        .iter()
        .max_by_key(|&&(_, card)| strength(card))
        .map_or(0, |&(seat, _)| seat)
}

/// What a computer player sees when following to a trick: the shared part of how the
/// partnership games choose a card.
#[derive(Debug, Clone, Copy)]
pub struct Follow<'a> {
    /// The seat to play.
    pub seat: usize,
    /// The cards played to the trick so far; at least one.
    pub trick: &'a [Play],
    /// The cards the seat may play.
    pub legal: &'a [Card],
    /// The seats playing this trick: 4, or 3 when a player sits out.
    pub seats: usize,
}

impl Follow<'_> {
    /// The seat winning the trick so far and the strength of its card.
    #[must_use]
    pub fn best(&self, strength: impl Fn(Card) -> u8) -> (usize, u8) {
        self.trick
            .iter()
            .map(|&(owner, card)| (owner, strength(card)))
            .max_by_key(|&(_, power)| power)
            .unwrap_or((self.seat, 0))
    }

    /// Whether this seat plays the trick's last card.
    #[must_use]
    pub const fn is_last(&self) -> bool {
        self.trick.len() + 1 == self.seats
    }

    /// The legal cards that would take the lead in the trick, weakest first.
    #[must_use]
    pub fn winners(&self, strength: impl Fn(Card) -> u8) -> Vec<Card> {
        let (_, best) = self.best(&strength);
        let mut winners: Vec<Card> = self
            .legal
            .iter()
            .copied()
            .filter(|&card| strength(card) > best)
            .collect();
        winners.sort_by_key(|&card| strength(card));
        winners
    }

    /// The card to play, by the usual partnership habits.
    ///
    /// Play the cheapest card behind a partner who has the trick won (last to play, or with
    /// the best card still out), or when nothing can win. Otherwise win as cheaply as
    /// possible when last or when trumping; play low in second seat unless holding the best
    /// card; and in third seat win with the best card, or else the highest winner.
    ///
    /// # Arguments
    ///
    /// * `strength` - How strongly each card competes in this trick, as in [`winner`].
    /// * `is_boss` - Whether a card is the best of its suit still out.
    /// * `lowest` - The cheapest legal card to give up.
    ///
    /// # Returns
    ///
    /// `None` only when there is no legal card.
    #[must_use]
    pub fn choose(
        &self,
        strength: impl Fn(Card) -> u8,
        is_boss: impl Fn(Card) -> bool,
        lowest: Option<Card>,
    ) -> Option<Card> {
        let (leader, _) = self.best(&strength);
        let winners = self.winners(&strength);
        let mate = partner(self.seat);
        let mate_safe = leader == mate
            && (self.is_last()
                || self
                    .trick
                    .iter()
                    .any(|&(owner, card)| owner == mate && is_boss(card)));
        let led = self.trick.first().map(|&(_, card)| card.suit());
        let Some(&cheapest) = winners.first() else {
            return lowest;
        };
        if mate_safe {
            return lowest;
        }
        if self.is_last() || winners.iter().any(|&card| Some(card.suit()) != led) {
            // Last to play, or trumping: win as cheaply as possible.
            return Some(cheapest);
        }
        let boss = winners.iter().copied().find(|&card| is_boss(card));
        if self.trick.len() == 1 {
            // Second hand low, unless the best card is in hand.
            return boss.or(lowest);
        }
        boss.or_else(|| winners.last().copied())
    }
}

/// The seat across the table from `seat`.
#[must_use]
pub const fn partner(seat: usize) -> usize {
    (seat + 2) % PLAYERS
}

/// The team `seat` plays for: 0 for you and your partner, 1 for the other two.
#[must_use]
pub const fn team(seat: usize) -> usize {
    seat % 2
}

/// Sort a hand by suit in the order given, then by rank with Aces high.
///
/// # Arguments
///
/// * `hand` - The cards to sort in place.
/// * `suits` - The suits from left to right, such as trumps last.
pub fn sort_by_suits(hand: &mut [Card], suits: [Suit; 4]) {
    hand.sort_by_key(|card| {
        let place = suits.iter().position(|&suit| suit == card.suit());
        (place, card.rank().high_value())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Rank;

    fn led_suit_only(card: Card) -> u8 {
        if card.suit() == Suit::Hearts {
            card.rank().high_value()
        } else {
            0
        }
    }

    #[test]
    fn the_strongest_card_wins_and_off_suit_cards_never_do() {
        let trick = [
            (2, Card::new(Rank::Five, Suit::Hearts)),
            (3, Card::new(Rank::Ace, Suit::Clubs)),
            (0, Card::new(Rank::Nine, Suit::Hearts)),
            (1, Card::new(Rank::King, Suit::Diamonds)),
        ];

        assert_eq!(winner(&trick, led_suit_only), 0);
        assert_eq!(winner(&[], led_suit_only), 0);
    }

    #[test]
    fn closing_a_trick_moves_its_cards_and_names_the_winner() {
        let mut trick = vec![
            (1, Card::new(Rank::Queen, Suit::Hearts)),
            (2, Card::new(Rank::Two, Suit::Hearts)),
        ];

        let closed = Trick::close(&mut trick, led_suit_only);

        assert_eq!(closed.winner, 1);
        assert_eq!(closed.cards.len(), 2);
        assert_eq!(trick, Vec::<Play>::new());
    }

    #[test]
    fn partners_sit_across_and_share_a_team() {
        assert_eq!(partner(0), 2);
        assert_eq!(partner(3), 1);
        assert_eq!(team(0), team(2));
        assert_ne!(team(1), team(2));
    }

    #[test]
    fn hands_sort_by_the_given_suit_order_then_rank() {
        let mut hand = [
            Card::new(Rank::Two, Suit::Spades),
            Card::new(Rank::Ace, Suit::Clubs),
            Card::new(Rank::King, Suit::Clubs),
        ];

        sort_by_suits(
            &mut hand,
            [Suit::Spades, Suit::Clubs, Suit::Diamonds, Suit::Hearts],
        );

        assert_eq!(hand[0].suit(), Suit::Spades);
        assert_eq!(hand[1].rank(), Rank::King);
    }
}
