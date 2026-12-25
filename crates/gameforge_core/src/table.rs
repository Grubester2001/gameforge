//! Card games with several people at different computers.
//!
//! One computer, the host, holds the real game. Every other player receives only a view:
//! the game as their seat may see it, with the other players' cards hidden, and turned so
//! that their own seat is seat 0, the seat at the bottom of the screen. Their choices travel
//! back to the host as actions, which the host checks against the rules before playing.

use std::fmt::Debug;

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::cards::{Card, Rank, Suit};

/// A game that seats several players, each seeing only part of it.
///
/// A trait works like an abstract base class in Python: each game supplies these methods,
/// and the network table is written once against them.
pub trait Seated: Sized + Serialize + DeserializeOwned {
    /// One player's choice, such as playing a card.
    type Action: Clone + Debug + PartialEq + Serialize + DeserializeOwned;
    /// Why an action was refused.
    type Refusal: std::error::Error;

    /// The game as `seat` may see it: every hidden card of the other seats replaced by
    /// [`HIDDEN`], and the seats turned so that `seat` becomes seat 0.
    #[must_use]
    fn view(&self, seat: usize) -> Self;

    /// Play `action` for `seat`, if the rules allow it now.
    ///
    /// # Errors
    ///
    /// The reason the action was refused; the game is unchanged.
    fn act(&mut self, seat: usize, action: Self::Action) -> Result<(), Self::Refusal>;
}

/// What a hidden card shows in a view: only how many cards a player holds is public, so
/// every hidden card is this same card.
pub const HIDDEN: Card = Card::new(Rank::Two, Suit::Clubs);

/// The seat `seat` becomes when the table turns `by` places, so that seat `by` becomes 0.
///
/// # Arguments
///
/// * `seat` - The seat as the host numbers it.
/// * `by` - The seat that becomes seat 0.
/// * `seats` - Seats at the table.
///
/// # Examples
///
/// ```
/// use gameforge_core::table::turned_seat;
///
/// assert_eq!(turned_seat(2, 2, 4), 0);
/// assert_eq!(turned_seat(0, 2, 4), 2);
/// assert_eq!(turned_seat(1, 3, 4), 2);
/// ```
#[must_use]
pub const fn turned_seat(seat: usize, by: usize, seats: usize) -> usize {
    (seat + seats - by % seats) % seats
}

/// One value per seat, turned so that seat `by` comes first.
///
/// # Examples
///
/// ```
/// use gameforge_core::table::turned;
///
/// assert_eq!(turned(&[10, 11, 12, 13], 1), [11, 12, 13, 10]);
/// ```
#[must_use]
pub fn turned<T: Clone, const SEATS: usize>(values: &[T; SEATS], by: usize) -> [T; SEATS] {
    // `std::array::from_fn` builds an array from its index, like a list comprehension.
    std::array::from_fn(|seat| values[(seat + by) % SEATS].clone())
}

/// One value per seat, turned so that seat `by` comes first, for tables of any size.
///
/// # Examples
///
/// ```
/// use gameforge_core::table::turned_slice;
///
/// assert_eq!(turned_slice(&[10, 11, 12], 2), [12, 10, 11]);
/// ```
#[must_use]
pub fn turned_slice<T: Clone>(values: &[T], by: usize) -> Vec<T> {
    let by = by % values.len().max(1);
    // Like Python's `values[by:] + values[:by]`.
    values[by..].iter().chain(&values[..by]).cloned().collect()
}

/// A hand as another player sees it: as many [`HIDDEN`] cards as it holds.
#[must_use]
pub fn hidden(hand: &[Card]) -> Vec<Card> {
    vec![HIDDEN; hand.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_and_turning_back_are_inverse() {
        for by in 0..4 {
            for seat in 0..4 {
                let there = turned_seat(seat, by, 4);
                assert_eq!(turned_seat(there, (4 - by) % 4, 4), seat);
            }
            let values = [0, 1, 2, 3];
            assert_eq!(turned(&values, by)[turned_seat(2, by, 4)], 2);
        }
    }

    #[test]
    fn hidden_hands_keep_their_size_only() {
        let hand = [
            Card::new(Rank::Ace, Suit::Spades),
            Card::new(Rank::King, Suit::Hearts),
        ];

        assert_eq!(hidden(&hand), [HIDDEN, HIDDEN]);
    }
}
