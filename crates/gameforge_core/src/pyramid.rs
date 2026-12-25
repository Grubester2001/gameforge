//! Pyramid solitaire: 28 cards dealt face up in a pyramid of seven rows. Remove cards in
//! pairs that add up to 13 (Jacks count 11, Queens 12) and Kings on their own, using only
//! cards that no other card covers, plus the top card of the waste pile. Clear the
//! pyramid to win.
//!
//! The pyramid's state is one bit per card, so checking which cards are uncovered costs a
//! couple of bit tests.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank};

/// Rows in the pyramid; row `r` (from 0 at the top) holds `r + 1` cards.
pub const ROWS: usize = 7;

/// Cards in the pyramid.
pub const PYRAMID: usize = ROWS * (ROWS + 1) / 2;

/// Times the player may go through the stock: the first deal and two redeals.
pub const PASSES: u8 = 3;

/// The sum a pair must make. A King makes it alone.
const TARGET: u8 = 13;

/// Every pyramid card cleared.
const ALL_CLEARED: u32 = (1 << PYRAMID) - 1;

/// A card the player can pick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Spot {
    /// A card of the pyramid, numbered row by row from the top, left to right.
    Pyramid(usize),
    /// The top card of the waste pile.
    Waste,
}

/// The pyramid position of card `index`: its row and its place in the row, both from 0.
///
/// # Examples
///
/// ```
/// use gameforge_core::pyramid::row_and_place;
///
/// assert_eq!(row_and_place(0), (0, 0));
/// assert_eq!(row_and_place(4), (2, 1));
/// assert_eq!(row_and_place(27), (6, 6));
/// ```
#[must_use]
pub const fn row_and_place(index: usize) -> (usize, usize) {
    let mut row = 0;
    // Row `row` starts at index row * (row + 1) / 2.
    while (row + 1) * (row + 2) / 2 <= index {
        row += 1;
    }
    (row, index - row * (row + 1) / 2)
}

/// The bits of the two cards resting on card `index`, or 0 on the bottom row.
const fn covering(index: usize) -> u32 {
    let (row, place) = row_and_place(index);
    if row + 1 == ROWS {
        return 0;
    }
    let below = (row + 1) * (row + 2) / 2 + place;
    0b11 << below
}

/// [`covering`] for every card, worked out at compile time.
const COVERING: [u32; PYRAMID] = {
    let mut table = [0; PYRAMID];
    let mut index = 0;
    // `const` blocks allow only simple loops, not iterators.
    while index < PYRAMID {
        table[index] = covering(index);
        index += 1;
    }
    table
};

/// A suggested next step, from [`Pyramid::hint`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    /// Remove this King, or this pair.
    Remove(Spot, Option<Spot>),
    /// Turn the next stock card, or redeal the waste.
    Draw,
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The card is covered, already removed, or the waste is empty.
    #[error("That card is covered: only uncovered cards can be removed.")]
    NotAvailable,
    /// The cards do not add up to 13.
    #[error("Those cards do not add up to 13.")]
    NotThirteen,
    /// The same card was picked twice.
    #[error("Pick two different cards.")]
    SameCard,
    /// The stock is empty and every pass is used up.
    #[error("No redeals are left.")]
    NoRedeal,
    /// There is nothing to undo.
    #[error("Nothing to undo.")]
    NothingToUndo,
}

/// One action, kept so it can be undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Action {
    /// Pyramid cards cleared (as bits) and the waste card removed, if any.
    Removed { cards: u32, waste: Option<Card> },
    /// A stock card turned onto the waste.
    Drew,
    /// The waste turned back over to make the stock.
    Redealt,
}

/// A game of Pyramid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pyramid {
    /// The pyramid as dealt, row by row from the top; `cleared` says which are gone.
    cards: Vec<Card>,
    /// One bit per pyramid card, set once it is removed.
    cleared: u32,
    /// Face-down cards still to turn, the next one last.
    stock: Vec<Card>,
    /// Turned cards, the playable one last.
    waste: Vec<Card>,
    /// Passes through the stock still to come after this one.
    redeals_left: u8,
    history: Vec<Action>,
}

impl Pyramid {
    /// Deal a game from `seed`.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::pyramid::{PYRAMID, Pyramid};
    ///
    /// let game = Pyramid::new(7);
    /// assert_eq!(game.stock_len(), 52 - PYRAMID);
    /// assert!(!game.is_won());
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut deck = Deck::standard();
        deck.shuffle(&mut StdRng::seed_from_u64(seed));
        let pyramid = deck.deal(PYRAMID);
        let stock = deck.deal(deck.len());
        Self {
            cards: pyramid,
            cleared: 0,
            stock,
            waste: Vec::new(),
            redeals_left: PASSES - 1,
            history: Vec::new(),
        }
    }

    /// The pyramid card at `index` while it is on the table, covered or not.
    #[must_use]
    pub fn pyramid_card(&self, index: usize) -> Option<Card> {
        (self.cleared & (1 << index) == 0)
            .then(|| self.cards.get(index).copied())
            .flatten()
    }

    /// Whether pyramid card `index` is on the table with nothing resting on it.
    #[must_use]
    pub fn is_uncovered(&self, index: usize) -> bool {
        index < PYRAMID
            && self.cleared & (1 << index) == 0
            && self.cleared & COVERING[index] == COVERING[index]
    }

    /// The card at `spot` if it can be removed now: uncovered, or the waste's top card.
    #[must_use]
    pub fn available(&self, spot: Spot) -> Option<Card> {
        match spot {
            Spot::Pyramid(index) => self
                .is_uncovered(index)
                .then(|| self.pyramid_card(index))
                .flatten(),
            Spot::Waste => self.waste.last().copied(),
        }
    }

    /// The cards turned from the stock, the playable one last.
    #[must_use]
    pub fn waste(&self) -> &[Card] {
        &self.waste
    }

    /// Cards left in the stock.
    #[must_use]
    pub fn stock_len(&self) -> usize {
        self.stock.len()
    }

    /// Passes through the stock still to come once it runs out.
    #[must_use]
    pub const fn redeals_left(&self) -> u8 {
        self.redeals_left
    }

    /// Pyramid cards removed so far.
    #[must_use]
    pub const fn cleared_count(&self) -> u32 {
        self.cleared.count_ones()
    }

    /// Actions taken (removals, draws and redeals), less those undone.
    #[must_use]
    pub fn moves(&self) -> u32 {
        // A game has far fewer than `u32::MAX` actions.
        u32::try_from(self.history.len()).unwrap_or(u32::MAX)
    }

    /// Whether the pyramid is cleared.
    #[must_use]
    pub const fn is_won(&self) -> bool {
        self.cleared == ALL_CLEARED
    }

    /// Whether anything is left to do: a removal, a draw or a redeal.
    #[must_use]
    pub fn has_move(&self) -> bool {
        self.hint().is_some()
    }

    /// Remove a King at `first` alone, or the pair at `first` and `second`.
    ///
    /// # Errors
    ///
    /// [`MoveError::NotAvailable`] for a covered or missing card, [`MoveError::SameCard`]
    /// for one spot named twice, and [`MoveError::NotThirteen`] when the cards do not add
    /// up to 13.
    pub fn remove(&mut self, first: Spot, second: Option<Spot>) -> Result<(), MoveError> {
        if second == Some(first) {
            return Err(MoveError::SameCard);
        }
        let mut sum = 0;
        for spot in std::iter::once(first).chain(second) {
            sum += self
                .available(spot)
                .ok_or(MoveError::NotAvailable)?
                .rank()
                .value();
        }
        if sum != TARGET {
            return Err(MoveError::NotThirteen);
        }
        let mut cards = 0;
        let mut waste = None;
        for spot in std::iter::once(first).chain(second) {
            match spot {
                Spot::Pyramid(index) => cards |= 1 << index,
                Spot::Waste => waste = self.waste.pop(),
            }
        }
        self.cleared |= cards;
        self.history.push(Action::Removed { cards, waste });
        Ok(())
    }

    /// Turn the next stock card onto the waste, or, with the stock empty, turn the waste
    /// back over as a new stock while redeals are left.
    ///
    /// # Errors
    ///
    /// [`MoveError::NoRedeal`] when the stock is empty and no redeal is left (or there is
    /// nothing to redeal).
    pub fn draw(&mut self) -> Result<(), MoveError> {
        if let Some(card) = self.stock.pop() {
            self.waste.push(card);
            self.history.push(Action::Drew);
            return Ok(());
        }
        if self.redeals_left == 0 || self.waste.is_empty() {
            return Err(MoveError::NoRedeal);
        }
        self.redeals_left -= 1;
        // The waste's bottom card becomes the next one turned, as when the pile is flipped.
        self.stock.extend(self.waste.drain(..).rev());
        self.history.push(Action::Redealt);
        Ok(())
    }

    /// Whether there is an action to undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the last action.
    ///
    /// # Errors
    ///
    /// [`MoveError::NothingToUndo`] at the start of the game.
    pub fn undo(&mut self) -> Result<(), MoveError> {
        match self.history.pop().ok_or(MoveError::NothingToUndo)? {
            Action::Removed { cards, waste } => {
                self.cleared &= !cards;
                self.waste.extend(waste);
            }
            Action::Drew => self.stock.extend(self.waste.pop()),
            Action::Redealt => {
                self.redeals_left += 1;
                self.waste.extend(self.stock.drain(..).rev());
            }
        }
        Ok(())
    }

    /// A good next step: a King first, then a pair within the pyramid, then one using the
    /// waste card, and otherwise a draw. `None` when nothing is left to do.
    #[must_use]
    pub fn hint(&self) -> Option<Hint> {
        let uncovered: Vec<(Spot, u8)> = (0..PYRAMID)
            .filter_map(|index| {
                let spot = Spot::Pyramid(index);
                self.available(spot).map(|card| (spot, card.rank().value()))
            })
            .collect();
        let waste = self
            .available(Spot::Waste)
            .map(|card| (Spot::Waste, card.rank().value()));
        let king = uncovered
            .iter()
            .chain(&waste)
            .find(|&&(_, value)| value == Rank::King.value())
            .map(|&(spot, _)| Hint::Remove(spot, None));
        let pair = || {
            uncovered
                .iter()
                .enumerate()
                .find_map(|(at, &(first, value))| {
                    uncovered[at + 1..]
                        .iter()
                        .chain(&waste)
                        .find(|&&(_, other)| value + other == TARGET)
                        .map(|&(second, _)| Hint::Remove(first, Some(second)))
                })
        };
        let can_draw = !self.stock.is_empty() || (self.redeals_left > 0 && !self.waste.is_empty());
        king.or_else(pair)
            .or_else(|| can_draw.then_some(Hint::Draw))
            .filter(|_| !self.is_won())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Suit;

    /// A game with `cards` as the pyramid and `stock` as the stock (the next card last).
    fn game(cards: impl Fn(usize) -> Card, stock: Vec<Card>) -> Pyramid {
        Pyramid {
            cards: (0..PYRAMID).map(cards).collect(),
            cleared: 0,
            stock,
            waste: Vec::new(),
            redeals_left: PASSES - 1,
            history: Vec::new(),
        }
    }

    fn card(rank: Rank) -> Card {
        Card::new(rank, Suit::Spades)
    }

    #[test]
    fn rows_and_covering_cards_follow_the_pyramid() {
        assert_eq!(row_and_place(1), (1, 0));
        assert_eq!(row_and_place(2), (1, 1));
        assert_eq!(row_and_place(21), (6, 0));
        assert_eq!(COVERING[0], 0b110);
        assert_eq!(COVERING[4], (1 << 7) | (1 << 8));
        assert_eq!(COVERING[21], 0);
    }

    #[test]
    fn a_deal_uses_every_card_once() {
        let game = Pyramid::new(3);
        let mut all: Vec<Card> = game.cards.iter().chain(&game.stock).copied().collect();
        all.sort_by_key(|card| (card.suit() as u8, card.rank().value()));
        all.dedup();
        assert_eq!(all.len(), 52);
        let uncovered = (0..PYRAMID)
            .filter(|&index| game.is_uncovered(index))
            .count();
        assert_eq!(uncovered, ROWS, "only the bottom row is uncovered");
    }

    #[test]
    fn pairs_must_add_up_to_13_and_be_uncovered() {
        // Bottom row: K, 6, 7, 2, J, 3, 4.
        let bottom = [
            Rank::King,
            Rank::Six,
            Rank::Seven,
            Rank::Two,
            Rank::Jack,
            Rank::Three,
            Rank::Four,
        ];
        let mut game = game(
            |index| {
                card(
                    bottom
                        .get(index.wrapping_sub(21))
                        .copied()
                        .unwrap_or(Rank::Ace),
                )
            },
            Vec::new(),
        );

        assert_eq!(
            game.remove(Spot::Pyramid(0), None),
            Err(MoveError::NotAvailable)
        );
        assert_eq!(
            game.remove(Spot::Pyramid(22), Some(Spot::Pyramid(25))),
            Err(MoveError::NotThirteen)
        );
        assert_eq!(
            game.remove(Spot::Pyramid(22), Some(Spot::Pyramid(22))),
            Err(MoveError::SameCard)
        );
        assert_eq!(
            game.remove(Spot::Pyramid(22), None),
            Err(MoveError::NotThirteen),
            "only a King goes alone"
        );
        game.remove(Spot::Pyramid(21), None).expect("a King alone");
        game.remove(Spot::Pyramid(22), Some(Spot::Pyramid(23)))
            .expect("6 + 7");
        assert!(game.is_uncovered(15), "both cards below it are gone");
        assert!(!game.is_uncovered(17), "the 2 below it is still there");
        assert_eq!(game.cleared_count(), 3);

        game.undo().expect("a removal to undo");
        assert!(!game.is_uncovered(15));
        assert_eq!(game.cleared_count(), 1);
    }

    #[test]
    fn the_stock_turns_and_redeals_twice() {
        let mut game = game(
            |_| card(Rank::Ace),
            vec![card(Rank::Two), card(Rank::Three)],
        );

        for _ in 0..PASSES {
            game.draw().expect("a stock card");
            assert_eq!(game.available(Spot::Waste), Some(card(Rank::Three)));
            game.draw().expect("a stock card");
            assert_eq!(game.waste(), [card(Rank::Three), card(Rank::Two)]);
            if game.redeals_left() > 0 {
                game.draw().expect("a redeal");
                assert_eq!(game.stock_len(), 2);
            }
        }
        assert_eq!(game.draw(), Err(MoveError::NoRedeal));
        assert_eq!(
            game.hint(),
            None,
            "nothing pairs and nothing is left to draw"
        );
        assert!(!game.has_move());

        game.undo().expect("a draw to undo");
        assert_eq!(game.stock_len(), 1);
        while game.can_undo() {
            game.undo().expect("history");
        }
        assert_eq!(game.stock_len(), 2);
        assert_eq!(game.redeals_left(), PASSES - 1);
        assert_eq!(game.undo(), Err(MoveError::NothingToUndo));
    }

    #[test]
    fn the_waste_card_pairs_and_comes_back_on_undo() {
        let mut game = game(
            |index| card(if index == 21 { Rank::Queen } else { Rank::Five }),
            vec![card(Rank::Ace)],
        );
        game.draw().expect("a stock card");

        assert_eq!(
            game.hint(),
            Some(Hint::Remove(Spot::Pyramid(21), Some(Spot::Waste)))
        );
        game.remove(Spot::Pyramid(21), Some(Spot::Waste))
            .expect("Queen + Ace");
        assert_eq!(game.waste(), []);

        game.undo().expect("the removal");
        assert_eq!(game.waste(), [card(Rank::Ace)]);
    }

    #[test]
    fn hints_prefer_kings_then_pairs_then_drawing() {
        let mut kings = game(|_| card(Rank::King), vec![card(Rank::Two)]);
        assert_eq!(kings.hint(), Some(Hint::Remove(Spot::Pyramid(21), None)));
        let mut sevens_and_sixes = game(
            |index| {
                card(if index % 2 == 0 {
                    Rank::Six
                } else {
                    Rank::Seven
                })
            },
            vec![card(Rank::Two)],
        );
        assert_eq!(
            sevens_and_sixes.hint(),
            Some(Hint::Remove(Spot::Pyramid(21), Some(Spot::Pyramid(22))))
        );
        let fives = game(|_| card(Rank::Five), vec![card(Rank::Two)]);
        assert_eq!(fives.hint(), Some(Hint::Draw));

        // Following the hints clears a pyramid of Kings.
        while let Some(Hint::Remove(first, second)) = kings.hint() {
            kings.remove(first, second).expect("the hint is legal");
        }
        assert!(kings.is_won());
        assert_eq!(kings.hint(), None);
        while let Some(Hint::Remove(first, second)) = sevens_and_sixes.hint() {
            sevens_and_sixes
                .remove(first, second)
                .expect("the hint is legal");
        }
        assert!(sevens_and_sixes.cleared_count() > 0);
    }
}
