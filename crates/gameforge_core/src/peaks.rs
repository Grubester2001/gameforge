//! Three Peaks solitaire: 28 cards in three overlapping peaks of four rows. Play any
//! uncovered card one rank above or below the waste card (Kings and Aces are next to each
//! other), or turn the next stock card onto the waste. Clear the peaks to win.
//!
//! Covered cards lie face down until both cards resting on them are gone. Each play
//! lengthens the run and scores its length, so long runs score most; turning a stock card
//! ends the run.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank};

/// Cards in the peaks.
pub const PEAKS: usize = 28;

/// Rows of the peaks, from the three tops to the bottom row of ten.
pub const ROWS: usize = 4;

/// Cards in each row, from the top.
const ROW_LENGTHS: [usize; ROWS] = [3, 6, 9, 10];

/// Every card cleared.
const ALL_CLEARED: u32 = (1 << PEAKS) - 1;

/// Each card's row (from 0 at the tops) and left edge in half card widths, row by row
/// from the top, left to right. A card rests on the two cards of the row above whose
/// left edges are one half card either side of its own.
pub const PLACES: [(usize, usize); PEAKS] = places();

/// The cards resting on each card, as bits.
const COVERING: [u32; PEAKS] = covering();

// `const fn`s run at compile time when used for a `const`, so the tables cost nothing at
// run time. Only simple loops are allowed in them, not iterators.
const fn places() -> [(usize, usize); PEAKS] {
    // Left edges of the top two rows: three peaks, each two half cards wider per row.
    const TOPS: [usize; 3] = [3, 9, 15];
    let mut table = [(0, 0); PEAKS];
    let mut index = 0;
    let mut row = 0;
    while row < ROWS {
        let mut place = 0;
        while place < ROW_LENGTHS[row] {
            let x = match row {
                0 => TOPS[place],
                // Each peak's second row: one half card either side of its top.
                1 => TOPS[place / 2] - 1 + 2 * (place % 2),
                // The third row runs across all three peaks, then the full bottom row.
                2 => 1 + 2 * place,
                _ => 2 * place,
            };
            table[index] = (row, x);
            index += 1;
            place += 1;
        }
        row += 1;
    }
    table
}

const fn covering() -> [u32; PEAKS] {
    let mut table = [0; PEAKS];
    let mut index = 0;
    while index < PEAKS {
        let (row, x) = PLACES[index];
        let mut other = 0;
        while other < PEAKS {
            let (other_row, other_x) = PLACES[other];
            if other_row == row + 1 && (other_x + 1 == x || x + 1 == other_x) {
                table[index] |= 1 << other;
            }
            other += 1;
        }
        index += 1;
    }
    table
}

/// Whether `a` and `b` are next to each other in rank, Kings and Aces included.
///
/// # Examples
///
/// ```
/// use gameforge_core::cards::Rank;
/// use gameforge_core::peaks::ranks_touch;
///
/// assert!(ranks_touch(Rank::Five, Rank::Six));
/// assert!(ranks_touch(Rank::King, Rank::Ace));
/// assert!(!ranks_touch(Rank::Five, Rank::Seven));
/// ```
#[must_use]
pub const fn ranks_touch(a: Rank, b: Rank) -> bool {
    let difference = (a.value() + 13 - b.value()) % 13;
    difference == 1 || difference == 12
}

/// A suggested next step, from [`Peaks::hint`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    /// Play this peak card onto the waste.
    Play(usize),
    /// Turn the next stock card.
    Draw,
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The card is covered or already played.
    #[error("That card is covered: play an uncovered card.")]
    Covered,
    /// The card is not one rank from the waste card.
    #[error("Play a card one rank above or below the waste card.")]
    NotNext,
    /// The stock is empty.
    #[error("The stock is empty.")]
    StockEmpty,
    /// There is nothing to undo.
    #[error("Nothing to undo.")]
    NothingToUndo,
}

/// One action, kept so it can be undone, with the run length before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Action {
    Played { index: u8, run: u32 },
    Drew { run: u32 },
}

/// A game of Three Peaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peaks {
    /// The peaks as dealt, in [`PLACES`] order; `cleared` says which are gone.
    cards: Vec<Card>,
    /// One bit per peak card, set once it is played.
    cleared: u32,
    /// Face-down cards still to turn, the next one last.
    stock: Vec<Card>,
    /// Turned and played cards, the one to play on last. Never empty.
    waste: Vec<Card>,
    /// Cards played since the last stock card was turned.
    run: u32,
    score: u32,
    history: Vec<Action>,
}

impl Peaks {
    /// Deal a game from `seed`, turning the first stock card onto the waste.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::peaks::Peaks;
    ///
    /// let game = Peaks::new(5);
    /// assert_eq!(game.stock_len(), 23);
    /// assert_eq!(game.score(), 0);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut deck = Deck::standard();
        deck.shuffle(&mut StdRng::seed_from_u64(seed));
        let cards = deck.deal(PEAKS);
        let waste = deck.deal(1);
        let stock = deck.deal(deck.len());
        Self {
            cards,
            cleared: 0,
            stock,
            waste,
            run: 0,
            score: 0,
            history: Vec::new(),
        }
    }

    /// The peak card at `index` while it is on the table, face up or down.
    #[must_use]
    pub fn card(&self, index: usize) -> Option<Card> {
        (self.cleared & (1 << index) == 0)
            .then(|| self.cards.get(index).copied())
            .flatten()
    }

    /// Whether peak card `index` is on the table with nothing resting on it, and so face
    /// up and playable.
    #[must_use]
    pub fn is_uncovered(&self, index: usize) -> bool {
        index < PEAKS
            && self.cleared & (1 << index) == 0
            && self.cleared & COVERING[index] == COVERING[index]
    }

    /// The card to play on.
    #[must_use]
    pub fn waste_card(&self) -> Option<Card> {
        self.waste.last().copied()
    }

    /// Cards left in the stock.
    #[must_use]
    pub fn stock_len(&self) -> usize {
        self.stock.len()
    }

    /// Cards played since the last stock card was turned.
    #[must_use]
    pub const fn run(&self) -> u32 {
        self.run
    }

    /// The score: each play scores the length of the run it extends.
    #[must_use]
    pub const fn score(&self) -> u32 {
        self.score
    }

    /// Peak cards played so far.
    #[must_use]
    pub const fn cleared_count(&self) -> u32 {
        self.cleared.count_ones()
    }

    /// Actions taken (plays and draws), less those undone.
    #[must_use]
    pub fn moves(&self) -> u32 {
        // A game has at most 52 actions.
        u32::try_from(self.history.len()).unwrap_or(u32::MAX)
    }

    /// Whether every peak card is played.
    #[must_use]
    pub const fn is_won(&self) -> bool {
        self.cleared == ALL_CLEARED
    }

    /// Whether peak card `index` can be played now.
    #[must_use]
    pub fn can_play(&self, index: usize) -> bool {
        self.is_uncovered(index)
            && self
                .card(index)
                .zip(self.waste_card())
                .is_some_and(|(card, waste)| ranks_touch(card.rank(), waste.rank()))
    }

    /// Play peak card `index` onto the waste.
    ///
    /// # Errors
    ///
    /// [`MoveError::Covered`] for a covered or played card and [`MoveError::NotNext`] for
    /// one not next in rank to the waste card.
    pub fn play(&mut self, index: usize) -> Result<(), MoveError> {
        let card = self
            .card(index)
            .filter(|_| self.is_uncovered(index))
            .ok_or(MoveError::Covered)?;
        if !self.can_play(index) {
            return Err(MoveError::NotNext);
        }
        self.history.push(Action::Played {
            // Indices are below 28.
            index: u8::try_from(index).map_err(|_| MoveError::Covered)?,
            run: self.run,
        });
        self.cleared |= 1 << index;
        self.waste.push(card);
        self.run += 1;
        self.score += self.run;
        Ok(())
    }

    /// Turn the next stock card onto the waste, ending the run.
    ///
    /// # Errors
    ///
    /// [`MoveError::StockEmpty`] when no stock card is left.
    pub fn draw(&mut self) -> Result<(), MoveError> {
        let card = self.stock.pop().ok_or(MoveError::StockEmpty)?;
        self.waste.push(card);
        self.history.push(Action::Drew { run: self.run });
        self.run = 0;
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
            Action::Played { index, run } => {
                self.score -= self.run;
                self.run = run;
                self.cleared &= !(1 << index);
                self.waste.pop();
            }
            Action::Drew { run } => {
                self.run = run;
                self.stock.extend(self.waste.pop());
            }
        }
        Ok(())
    }

    /// The first play of the longest run the face-up cards allow (cards it would uncover
    /// are unknown, so they do not count), or a draw when nothing plays. `None` when
    /// nothing is left to do.
    #[must_use]
    pub fn hint(&self) -> Option<Hint> {
        if self.is_won() {
            return None;
        }
        let uncovered: Vec<usize> = (0..PEAKS).filter(|&i| self.is_uncovered(i)).collect();
        uncovered
            .iter()
            .filter(|&&index| self.can_play(index))
            .max_by_key(|&&index| {
                // `Reverse` makes the first of equally long runs win `max_by_key`.
                let length = self.longest_run(&uncovered, 1 << index, self.cards[index]);
                (length, std::cmp::Reverse(index))
            })
            .map(|&index| Hint::Play(index))
            .or_else(|| (!self.stock.is_empty()).then_some(Hint::Draw))
    }

    /// How many plays in a row the cards in `uncovered` allow after `used` (bits) have
    /// been played, ending with `last` on the waste; the plays in `used` count.
    fn longest_run(&self, uncovered: &[usize], used: u32, last: Card) -> u32 {
        let further = uncovered
            .iter()
            .filter(|&&index| {
                used & (1 << index) == 0 && ranks_touch(self.cards[index].rank(), last.rank())
            })
            .map(|&index| self.longest_run(uncovered, used | (1 << index), self.cards[index]))
            .max();
        further.unwrap_or_else(|| used.count_ones())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Suit;

    fn card(rank: Rank) -> Card {
        Card::new(rank, Suit::Hearts)
    }

    /// A game with `ranks(index)` in the peaks, `waste` to play on and `stock`.
    fn game(ranks: impl Fn(usize) -> Rank, waste: Rank, stock: &[Rank]) -> Peaks {
        Peaks {
            cards: (0..PEAKS).map(|index| card(ranks(index))).collect(),
            cleared: 0,
            stock: stock.iter().copied().map(card).collect(),
            waste: vec![card(waste)],
            run: 0,
            score: 0,
            history: Vec::new(),
        }
    }

    #[test]
    fn the_peaks_rest_on_the_rows_below() {
        assert_eq!(PLACES[0], (0, 3));
        assert_eq!(
            PLACES[3..9].iter().map(|p| p.1).collect::<Vec<_>>(),
            [2, 4, 8, 10, 14, 16]
        );
        assert_eq!(PLACES[9], (2, 1));
        assert_eq!(PLACES[27], (3, 18));
        // The left top rests on the first two cards of the second row.
        assert_eq!(COVERING[0], 0b11 << 3);
        // The third row's first card rests on the bottom row's first two.
        assert_eq!(COVERING[9], 0b11 << 18);
        assert_eq!(COVERING[27], 0);
        let game = Peaks::new(1);
        let uncovered = (0..PEAKS).filter(|&i| game.is_uncovered(i)).count();
        assert_eq!(uncovered, 10, "only the bottom row is face up");
    }

    #[test]
    fn plays_go_one_rank_up_or_down_and_runs_score() {
        let mut game = game(
            |index| match index {
                18 => Rank::Ace,
                19 => Rank::Two,
                _ => Rank::Nine,
            },
            Rank::King,
            &[Rank::Five],
        );

        assert_eq!(game.play(0), Err(MoveError::Covered));
        assert_eq!(game.play(20), Err(MoveError::NotNext));
        game.play(18).expect("an Ace on a King");
        game.play(19).expect("a Two on the Ace");
        assert_eq!((game.run(), game.score()), (2, 3));
        assert!(game.is_uncovered(9), "both cards below it are gone");

        game.draw().expect("a stock card");
        assert_eq!(game.run(), 0);
        assert_eq!(game.draw(), Err(MoveError::StockEmpty));

        game.undo().expect("the draw");
        assert_eq!(game.run(), 2);
        game.undo().expect("the Two");
        assert_eq!((game.run(), game.score()), (1, 1));
        assert_eq!(game.waste_card(), Some(card(Rank::Ace)));
        assert!(!game.is_uncovered(9));
    }

    #[test]
    fn the_hint_starts_the_longest_run() {
        // On a Five: a lone Four, or a Six that leads on to a Seven and an Eight.
        let game = game(
            |index| match index {
                18 => Rank::Four,
                20 => Rank::Six,
                22 => Rank::Seven,
                24 => Rank::Eight,
                _ => Rank::Queen,
            },
            Rank::Five,
            &[Rank::Two],
        );
        assert_eq!(game.hint(), Some(Hint::Play(20)));

        let stuck = self::game(|_| Rank::Queen, Rank::Five, &[Rank::Two]);
        assert_eq!(stuck.hint(), Some(Hint::Draw));
        let over = self::game(|_| Rank::Queen, Rank::Five, &[]);
        assert_eq!(over.hint(), None);
    }

    #[test]
    fn following_hints_never_breaks_the_rules() {
        for seed in 0..50 {
            let mut game = Peaks::new(seed);
            while let Some(hint) = game.hint() {
                match hint {
                    Hint::Play(index) => game.play(index).expect("a legal play"),
                    Hint::Draw => game.draw().expect("a stock card"),
                }
            }
            assert!(game.is_won() || game.stock_len() == 0);
        }
    }
}
