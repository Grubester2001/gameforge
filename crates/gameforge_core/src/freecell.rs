//! FreeCell rules: numbered deals, legal moves, supermoves, undo and auto-complete.
//!
//! Every card is dealt face up, so the game is pure planning. A run of cards may move as one
//! "supermove" when the empty free cells and columns could carry it one card at a time.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank};

/// Number of tableau columns.
pub const COLUMNS: usize = 8;

/// Number of free cells, each holding one card.
pub const CELLS: usize = 4;

/// Number of foundations, one per suit.
pub const FOUNDATIONS: usize = 4;

/// Highest deal number offered for random deals; any `u32` is a valid deal.
pub const MAX_DEAL: u32 = 1_000_000;

/// Where a moved card or run comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    /// The card in a free cell, 0 to 3.
    Cell(usize),
    /// The top card of a foundation, 0 to 3.
    Foundation(usize),
    /// The card at `index` in tableau `column` and every card on top of it.
    Column {
        /// Column number, 0 to 7.
        column: usize,
        /// Position in the column, 0 at the bottom.
        index: usize,
    },
}

/// Where a moved card or run goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    /// A free cell, 0 to 3. Only single cards may go there.
    Cell(usize),
    /// A foundation, 0 to 3. Only single cards may go there.
    Foundation(usize),
    /// A tableau column, 0 to 7.
    Column(usize),
}

/// Why a move was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// There is no card there, or the cards from there up do not form a run.
    #[error("there is no card or run there to move")]
    NoCard,
    /// The cards do not fit on the target under the rules.
    #[error("that move is not allowed")]
    NotAllowed,
    /// The run is longer than the empty free cells and columns can carry.
    #[error("moving {count} cards needs more free space: at most {limit} can move now")]
    TooManyCards {
        /// Cards in the run.
        count: usize,
        /// The longest run that could move to that target.
        limit: usize,
    },
    /// There is no earlier position to return to.
    #[error("there is nothing to undo")]
    NothingToUndo,
}

/// Everything that changes during play, kept separate so undo can snapshot it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Table {
    cells: [Option<Card>; CELLS],
    /// The top card of each foundation; the cards below it are implied by the rules.
    foundations: [Option<Card>; FOUNDATIONS],
    columns: [Vec<Card>; COLUMNS],
    moves: u32,
}

/// A game of FreeCell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FreeCell {
    table: Table,
    deal: u32,
    history: Vec<Table>,
}

impl FreeCell {
    /// Deal game number `deal`. The same number always gives the same deal.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::freecell::FreeCell;
    ///
    /// let game = FreeCell::new(7);
    /// assert_eq!(game.columns()[0].len(), 7);
    /// assert_eq!(game.columns()[7].len(), 6);
    /// ```
    #[must_use]
    pub fn new(deal: u32) -> Self {
        let mut deck = Deck::standard();
        deck.shuffle(&mut StdRng::seed_from_u64(u64::from(deal)));
        // Deal round-robin, as at a real table: card i lands in column i % 8.
        let mut columns: [Vec<Card>; COLUMNS] =
            std::array::from_fn(|_| Vec::with_capacity(Rank::ALL.len() + 7));
        for (index, card) in deck.cards().iter().enumerate() {
            columns[index % COLUMNS].push(*card);
        }
        Self {
            table: Table {
                cells: [None; CELLS],
                foundations: [None; FOUNDATIONS],
                columns,
                moves: 0,
            },
            deal,
            history: Vec::new(),
        }
    }

    /// This game's deal number.
    #[must_use]
    pub const fn deal(&self) -> u32 {
        self.deal
    }

    /// The four free cells.
    #[must_use]
    pub const fn cells(&self) -> &[Option<Card>; CELLS] {
        &self.table.cells
    }

    /// The top card of each foundation.
    #[must_use]
    pub const fn foundations(&self) -> &[Option<Card>; FOUNDATIONS] {
        &self.table.foundations
    }

    /// The eight tableau columns, each bottom card first.
    #[must_use]
    pub const fn columns(&self) -> &[Vec<Card>; COLUMNS] {
        &self.table.columns
    }

    /// Number of moves made so far (undone moves excluded).
    #[must_use]
    pub const fn moves(&self) -> u32 {
        self.table.moves
    }

    /// Whether every card is on a foundation.
    #[must_use]
    pub fn is_won(&self) -> bool {
        self.table
            .foundations
            .iter()
            .all(|top| top.is_some_and(|card| card.rank() == Rank::King))
    }

    /// Whether [`Self::undo`] would succeed.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the last move.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NothingToUndo`] at the start of the game.
    pub fn undo(&mut self) -> Result<(), MoveError> {
        self.table = self.history.pop().ok_or(MoveError::NothingToUndo)?;
        Ok(())
    }

    /// The cards that would move from `source`, bottom card first.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NoCard`] if `source` is empty, or if the cards from a column
    /// position up do not form a run (descending, alternating colors).
    pub fn cards_at(&self, source: Source) -> Result<&[Card], MoveError> {
        let cards: &[Card] = match source {
            Source::Cell(index) => self
                .table
                .cells
                .get(index)
                .ok_or(MoveError::NoCard)?
                .as_slice(),
            Source::Foundation(index) => self
                .table
                .foundations
                .get(index)
                .ok_or(MoveError::NoCard)?
                .as_slice(),
            Source::Column { column, index } => {
                let run = self
                    .table
                    .columns
                    .get(column)
                    .and_then(|cards| cards.get(index..))
                    .unwrap_or_default();
                if !is_run(run) {
                    return Err(MoveError::NoCard);
                }
                run
            }
        };
        if cards.is_empty() {
            return Err(MoveError::NoCard);
        }
        Ok(cards)
    }

    /// The longest run that can move onto `target` right now: one card through each empty
    /// free cell, doubled for each empty column other than the target.
    #[must_use]
    pub fn max_run(&self, target: Target) -> usize {
        let free_cells = self
            .table
            .cells
            .iter()
            .filter(|cell| cell.is_none())
            .count();
        let empty_columns = self
            .table
            .columns
            .iter()
            .enumerate()
            .filter(|&(column, cards)| cards.is_empty() && target != Target::Column(column))
            .count();
        (free_cells + 1) << empty_columns
    }

    /// Check that moving from `source` to `target` is legal.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NoCard`] if there is nothing to move,
    /// [`MoveError::TooManyCards`] if the run is too long for the free space, or
    /// [`MoveError::NotAllowed`] if the target does not accept the cards.
    pub fn check_move(&self, source: Source, target: Target) -> Result<(), MoveError> {
        let cards = self.cards_at(source)?;
        if same_pile(source, target) || !self.accepts(target, cards) {
            return Err(MoveError::NotAllowed);
        }
        let limit = self.max_run(target);
        if cards.len() > limit {
            return Err(MoveError::TooManyCards {
                count: cards.len(),
                limit,
            });
        }
        Ok(())
    }

    /// Whether moving from `source` to `target` is legal.
    #[must_use]
    pub fn can_move(&self, source: Source, target: Target) -> bool {
        self.check_move(source, target).is_ok()
    }

    /// Move a card or run from `source` to `target`.
    ///
    /// # Errors
    ///
    /// Returns the reason from [`Self::check_move`] when the move is illegal.
    pub fn move_cards(&mut self, source: Source, target: Target) -> Result<(), MoveError> {
        self.check_move(source, target)?;
        self.history.push(self.table.clone());
        let table = &mut self.table;
        let moved: Vec<Card> = match source {
            Source::Cell(index) => table.cells[index].take().into_iter().collect(),
            Source::Foundation(index) => {
                let top = table.foundations[index];
                // The card below the top is the same suit one rank lower, or nothing for an Ace.
                table.foundations[index] = top.and_then(|card| {
                    Rank::ALL
                        .iter()
                        .position(|&rank| rank == card.rank())
                        .and_then(|position| position.checked_sub(1))
                        .map(|below| Card::new(Rank::ALL[below], card.suit()))
                });
                top.into_iter().collect()
            }
            Source::Column { column, index } => table.columns[column].split_off(index),
        };
        match target {
            Target::Cell(index) => table.cells[index] = moved.first().copied(),
            Target::Foundation(index) => table.foundations[index] = moved.first().copied(),
            Target::Column(column) => table.columns[column].extend(moved),
        }
        table.moves += 1;
        Ok(())
    }

    /// The best place to send the cards at `source` with a single click: a foundation, then a
    /// column with cards, then an empty column, then a free cell.
    #[must_use]
    pub fn best_target(&self, source: Source) -> Option<Target> {
        let (empty, occupied): (Vec<usize>, Vec<usize>) =
            (0..COLUMNS).partition(|&column| self.table.columns[column].is_empty());
        (0..FOUNDATIONS)
            .map(Target::Foundation)
            .chain(occupied.into_iter().map(Target::Column))
            .chain(empty.into_iter().map(Target::Column))
            .chain((0..CELLS).map(Target::Cell))
            .find(|&target| self.can_move(source, target))
    }

    /// Whether the game can finish itself: every column already descends from bottom to top,
    /// so the lowest remaining card is always free to go to its foundation.
    #[must_use]
    pub fn can_auto_complete(&self) -> bool {
        !self.is_won()
            && self.table.columns.iter().all(|cards| {
                cards
                    .windows(2)
                    .all(|pair| pair[1].rank().value() <= pair[0].rank().value())
            })
    }

    /// Move one card to a foundation as part of auto-complete.
    ///
    /// # Returns
    ///
    /// `true` if a card moved, `false` if none could.
    pub fn auto_complete_step(&mut self) -> bool {
        let cells = (0..CELLS).map(Source::Cell);
        let tops = (0..COLUMNS).filter_map(|column| {
            let index = self.table.columns[column].len().checked_sub(1)?;
            Some(Source::Column { column, index })
        });
        let step = cells
            .chain(tops)
            .flat_map(|source| {
                (0..FOUNDATIONS).map(move |index| (source, Target::Foundation(index)))
            })
            .find(|&(source, target)| self.can_move(source, target));
        step.is_some_and(|(source, target)| self.move_cards(source, target).is_ok())
    }

    /// Whether `target` accepts `cards` (bottom card first), ignoring the run-length limit.
    fn accepts(&self, target: Target, cards: &[Card]) -> bool {
        let Some(&bottom) = cards.first() else {
            return false;
        };
        match target {
            Target::Cell(index) => {
                cards.len() == 1 && self.table.cells.get(index).is_some_and(Option::is_none)
            }
            Target::Foundation(index) => {
                cards.len() == 1
                    && self
                        .table
                        .foundations
                        .get(index)
                        .is_some_and(|top| match top {
                            None => bottom.rank() == Rank::Ace,
                            Some(top) => {
                                top.suit() == bottom.suit()
                                    && top.rank().next() == Some(bottom.rank())
                            }
                        })
            }
            Target::Column(column) => self
                .table
                .columns
                .get(column)
                .is_some_and(|cards| cards.last().is_none_or(|&top| stacks_on(bottom, top))),
        }
    }
}

/// Whether `card` may sit on `below` in a column: one rank lower and the other color.
fn stacks_on(card: Card, below: Card) -> bool {
    card.suit().color() != below.suit().color() && card.rank().next() == Some(below.rank())
}

/// Whether `cards` (bottom first) descend one rank at a time in alternating colors.
fn is_run(cards: &[Card]) -> bool {
    cards.windows(2).all(|pair| stacks_on(pair[1], pair[0]))
}

/// Whether moving from `source` to `target` would leave the cards where they are.
const fn same_pile(source: Source, target: Target) -> bool {
    match (source, target) {
        (Source::Cell(from), Target::Cell(to))
        | (Source::Foundation(from), Target::Foundation(to)) => from == to,
        (Source::Column { column, .. }, Target::Column(to)) => column == to,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::cards::Suit;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// A game with every pile empty, for hand-built positions.
    fn empty_game() -> FreeCell {
        FreeCell {
            table: Table {
                cells: [None; CELLS],
                foundations: [None; FOUNDATIONS],
                columns: Default::default(),
                moves: 0,
            },
            deal: 0,
            history: Vec::new(),
        }
    }

    /// A five-card run from black 9 down to black 5.
    fn run_of_five() -> Vec<Card> {
        vec![
            card(Rank::Nine, Suit::Spades),
            card(Rank::Eight, Suit::Hearts),
            card(Rank::Seven, Suit::Clubs),
            card(Rank::Six, Suit::Diamonds),
            card(Rank::Five, Suit::Spades),
        ]
    }

    #[test]
    fn deal_places_every_card_once_in_eight_columns() {
        let game = FreeCell::new(11);

        let cards: HashSet<Card> = game.columns().iter().flatten().copied().collect();
        let lengths: Vec<usize> = game.columns().iter().map(Vec::len).collect();

        assert_eq!(cards.len(), 52);
        assert_eq!(lengths, [7, 7, 7, 7, 6, 6, 6, 6]);
        assert_eq!(game.deal(), 11);
    }

    #[test]
    fn same_number_gives_same_deal() {
        assert_eq!(FreeCell::new(5).table, FreeCell::new(5).table);
        assert_ne!(FreeCell::new(5).table, FreeCell::new(6).table);
    }

    #[test]
    fn cells_hold_one_card_each() {
        let mut game = empty_game();
        game.table.columns[0] = vec![card(Rank::Two, Suit::Clubs), card(Rank::Ace, Suit::Hearts)];
        let top = Source::Column {
            column: 0,
            index: 1,
        };

        game.move_cards(top, Target::Cell(2)).expect("to cell");

        assert_eq!(game.cells()[2], Some(card(Rank::Ace, Suit::Hearts)));
        assert_eq!(
            game.move_cards(
                Source::Column {
                    column: 0,
                    index: 0
                },
                Target::Cell(2)
            ),
            Err(MoveError::NotAllowed)
        );
    }

    #[test]
    fn foundations_build_up_by_suit_and_cards_can_come_back() {
        let mut game = empty_game();
        game.table.cells = [
            Some(card(Rank::Ace, Suit::Spades)),
            Some(card(Rank::Two, Suit::Spades)),
            Some(card(Rank::Two, Suit::Hearts)),
            None,
        ];

        assert!(!game.can_move(Source::Cell(1), Target::Foundation(0)));
        game.move_cards(Source::Cell(0), Target::Foundation(0))
            .expect("ace");
        assert!(!game.can_move(Source::Cell(2), Target::Foundation(0)));
        game.move_cards(Source::Cell(1), Target::Foundation(0))
            .expect("two");
        game.move_cards(Source::Foundation(0), Target::Column(3))
            .expect("back down");

        assert_eq!(game.foundations()[0], Some(card(Rank::Ace, Suit::Spades)));
        assert_eq!(game.columns()[3], [card(Rank::Two, Suit::Spades)]);
    }

    #[test]
    fn any_card_fills_an_empty_column() {
        let mut game = empty_game();
        game.table.cells[0] = Some(card(Rank::Four, Suit::Diamonds));

        game.move_cards(Source::Cell(0), Target::Column(5))
            .expect("empty column");

        assert_eq!(game.columns()[5].len(), 1);
    }

    #[test]
    fn only_runs_can_be_picked_up() {
        let mut game = empty_game();
        game.table.columns[0] = vec![
            card(Rank::Nine, Suit::Spades),
            card(Rank::Eight, Suit::Clubs),
            card(Rank::Seven, Suit::Hearts),
        ];

        let broken = Source::Column {
            column: 0,
            index: 0,
        };
        let run = Source::Column {
            column: 0,
            index: 1,
        };

        assert_eq!(game.cards_at(broken), Err(MoveError::NoCard));
        assert_eq!(game.cards_at(run).map(<[Card]>::len), Ok(2));
    }

    #[test]
    fn run_length_is_limited_by_free_cells_and_empty_columns() {
        let mut game = empty_game();
        game.table.columns[0] = run_of_five();
        game.table.columns[1] = vec![card(Rank::Ten, Suit::Hearts)];
        // Fill three cells and six columns so one cell and one column stay empty.
        game.table.cells = [
            Some(card(Rank::King, Suit::Spades)),
            Some(card(Rank::King, Suit::Hearts)),
            Some(card(Rank::King, Suit::Clubs)),
            None,
        ];
        for cards in &mut game.table.columns[2..7] {
            *cards = vec![card(Rank::Ace, Suit::Diamonds)];
        }
        let whole_run = Source::Column {
            column: 0,
            index: 0,
        };

        assert_eq!(game.max_run(Target::Column(1)), 4);
        assert_eq!(
            game.max_run(Target::Column(7)),
            2,
            "the target column does not count"
        );
        assert_eq!(
            game.check_move(whole_run, Target::Column(1)),
            Err(MoveError::TooManyCards { count: 5, limit: 4 })
        );

        game.table.cells[2] = None;
        game.move_cards(whole_run, Target::Column(1))
            .expect("two cells and a column carry six");
        assert_eq!(game.columns()[1].len(), 6);
    }

    #[test]
    fn undo_restores_the_previous_position() {
        let mut game = FreeCell::new(3);
        let start = game.table.clone();
        let top = Source::Column {
            column: 0,
            index: 6,
        };

        game.move_cards(top, Target::Cell(0)).expect("to cell");
        game.undo().expect("undo");

        assert_eq!(game.table, start);
        assert_eq!(game.undo(), Err(MoveError::NothingToUndo));
    }

    #[test]
    fn best_target_prefers_foundation_then_column_then_cell() {
        let mut game = empty_game();
        game.table.columns[0] = vec![card(Rank::Ace, Suit::Clubs)];
        game.table.columns[1] = vec![card(Rank::Five, Suit::Hearts)];
        game.table.columns[2] = vec![card(Rank::Four, Suit::Spades)];
        game.table.columns[3] = vec![card(Rank::Jack, Suit::Hearts)];
        for cards in &mut game.table.columns[4..] {
            *cards = vec![card(Rank::King, Suit::Diamonds)];
        }
        let top = |column| Source::Column { column, index: 0 };

        assert_eq!(game.best_target(top(0)), Some(Target::Foundation(0)));
        assert_eq!(game.best_target(top(2)), Some(Target::Column(1)));
        assert_eq!(game.best_target(top(3)), Some(Target::Cell(0)));
    }

    #[test]
    fn auto_complete_finishes_sorted_columns() {
        let mut game = empty_game();
        for (index, suit) in Suit::ALL.into_iter().enumerate() {
            game.table.columns[index] = Rank::ALL
                .iter()
                .rev()
                .map(|&rank| card(rank, suit))
                .collect();
        }

        assert!(game.can_auto_complete());
        let mut steps = 0;
        while game.auto_complete_step() {
            steps += 1;
        }

        assert_eq!(steps, 52);
        assert!(game.is_won());
        assert!(!FreeCell::new(1).can_auto_complete());
    }
}
