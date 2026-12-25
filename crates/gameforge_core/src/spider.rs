//! Spider Solitaire rules: two decks, 1, 2 or 4 suits, same-suit runs, dealing rows and undo.
//!
//! Cards build down regardless of suit, but only a run of one suit moves as a unit. A full
//! run from King down to Ace in one suit leaves the table at once; clearing all eight wins.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Column, Deck, Rank, Suit};

/// Number of tableau columns.
pub const COLUMNS: usize = 10;

/// Number of King-to-Ace runs to clear, one per 13 of the 104 cards.
pub const RUNS: usize = 8;

/// Score at the start of a game; each move costs one point and each cleared run earns 100.
pub const STARTING_SCORE: i32 = 500;

const RUN_BONUS: i32 = 100;

/// How many suits the two decks use: fewer suits make longer same-suit runs and easier games.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SuitCount {
    /// Eight sets of spades (easiest).
    #[default]
    One,
    /// Four sets each of spades and hearts.
    Two,
    /// Two full decks (hardest).
    Four,
}

impl SuitCount {
    /// Every option, easiest first.
    pub const ALL: [Self; 3] = [Self::One, Self::Two, Self::Four];

    /// Display name, such as "2 suits".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::One => "1 suit",
            Self::Two => "2 suits",
            Self::Four => "4 suits",
        }
    }

    /// The suits in play.
    const fn suits(self) -> &'static [Suit] {
        match self {
            Self::One => &[Suit::Spades],
            Self::Two => &[Suit::Spades, Suit::Hearts],
            Self::Four => &Suit::ALL,
        }
    }
}

/// A card or run to move: the card at `index` in `column` and every card above it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Source {
    /// Column number, 0 to 9.
    pub column: usize,
    /// Position in the column, 0 at the bottom.
    pub index: usize,
}

/// Why an action was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// There is no face-up same-suit run starting there.
    #[error("only a face-up run of one suit can move")]
    NoRun,
    /// The run does not fit on the target column.
    #[error("that move is not allowed")]
    NotAllowed,
    /// All five extra rows have been dealt.
    #[error("the stock is empty")]
    NothingToDeal,
    /// A row may only be dealt when every column holds a card.
    #[error("fill every empty column before dealing a new row")]
    EmptyColumn,
    /// There is no earlier position to return to.
    #[error("there is nothing to undo")]
    NothingToUndo,
}

/// Everything that changes during play, kept separate so undo can snapshot it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Table {
    columns: [Column; COLUMNS],
    stock: Vec<Card>,
    /// The suit of each cleared run, in the order they were cleared.
    cleared: Vec<Suit>,
    moves: u32,
    score: i32,
}

/// A game of Spider Solitaire.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Spider {
    table: Table,
    suit_count: SuitCount,
    history: Vec<Table>,
}

impl Spider {
    /// Deal a new game.
    ///
    /// # Arguments
    ///
    /// * `seed` - Selects the deal; the same seed and suit count always give the same deal.
    /// * `suit_count` - How many suits the 104 cards use.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::spider::{Spider, SuitCount};
    ///
    /// let game = Spider::new(1, SuitCount::Two);
    /// assert_eq!(game.columns()[0].cards().len(), 6);
    /// assert_eq!(game.deals_left(), 5);
    /// ```
    #[must_use]
    pub fn new(seed: u64, suit_count: SuitCount) -> Self {
        let suits: Vec<Suit> = suit_count
            .suits()
            .iter()
            .copied()
            .cycle()
            .take(RUNS)
            .collect();
        let mut deck = Deck::from_suits(&suits);
        deck.shuffle(&mut StdRng::seed_from_u64(seed));
        // The first four columns get six cards and the rest five; only the top one shows.
        let columns = std::array::from_fn(|column| {
            let count = if column < 4 { 6 } else { 5 };
            Column {
                cards: deck.deal(count),
                face_down: count - 1,
            }
        });
        Self {
            table: Table {
                columns,
                stock: deck.deal(deck.len()),
                cleared: Vec::with_capacity(RUNS),
                moves: 0,
                score: STARTING_SCORE,
            },
            suit_count,
            history: Vec::new(),
        }
    }

    /// The ten tableau columns.
    #[must_use]
    pub const fn columns(&self) -> &[Column; COLUMNS] {
        &self.table.columns
    }

    /// How many more rows of ten can be dealt from the stock.
    #[must_use]
    pub fn deals_left(&self) -> usize {
        self.table.stock.len() / COLUMNS
    }

    /// The suit of each cleared run, in the order they were cleared.
    #[must_use]
    pub fn cleared(&self) -> &[Suit] {
        &self.table.cleared
    }

    /// The suit count chosen for this game.
    #[must_use]
    pub const fn suit_count(&self) -> SuitCount {
        self.suit_count
    }

    /// Number of moves and deals made so far (undone ones excluded).
    #[must_use]
    pub const fn moves(&self) -> u32 {
        self.table.moves
    }

    /// The score: [`STARTING_SCORE`], minus one per move, plus 100 per cleared run.
    #[must_use]
    pub const fn score(&self) -> i32 {
        self.table.score
    }

    /// Whether all eight runs have been cleared.
    #[must_use]
    pub fn is_won(&self) -> bool {
        self.table.cleared.len() == RUNS
    }

    /// Whether [`Self::undo`] would succeed.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the last move or deal.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NothingToUndo`] at the start of the game.
    pub fn undo(&mut self) -> Result<(), MoveError> {
        self.table = self.history.pop().ok_or(MoveError::NothingToUndo)?;
        Ok(())
    }

    /// The run that would move from `source`, bottom card first.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NoRun`] unless the cards from `source` up are face up and descend
    /// one rank at a time in a single suit.
    pub fn cards_at(&self, source: Source) -> Result<&[Card], MoveError> {
        let column = self
            .table
            .columns
            .get(source.column)
            .ok_or(MoveError::NoRun)?;
        if source.index < column.face_down() {
            return Err(MoveError::NoRun);
        }
        let run = column.cards().get(source.index..).unwrap_or_default();
        if run.is_empty() || !is_suited_run(run) {
            return Err(MoveError::NoRun);
        }
        Ok(run)
    }

    /// Whether moving the run at `source` onto column `target` is legal.
    #[must_use]
    pub fn can_move(&self, source: Source, target: usize) -> bool {
        source.column != target
            && self.cards_at(source).is_ok_and(|run| {
                self.table.columns.get(target).is_some_and(|column| {
                    column
                        .cards()
                        .last()
                        .is_none_or(|top| run[0].rank().next() == Some(top.rank()))
                })
            })
    }

    /// Move the run at `source` onto column `target`, then clear a finished run if one formed.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NoRun`] if there is no run at `source`, or
    /// [`MoveError::NotAllowed`] if the target's top card is not one rank higher.
    pub fn move_cards(&mut self, source: Source, target: usize) -> Result<(), MoveError> {
        self.cards_at(source)?;
        if !self.can_move(source, target) {
            return Err(MoveError::NotAllowed);
        }
        self.history.push(self.table.clone());
        let table = &mut self.table;
        let from = &mut table.columns[source.column];
        let moved = from.cards.split_off(source.index);
        from.reveal_top();
        table.columns[target].cards.extend(moved);
        table.moves += 1;
        table.score -= 1;
        table.clear_run(target);
        Ok(())
    }

    /// Deal one face-up card from the stock onto every column.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NothingToDeal`] when the stock is empty, or
    /// [`MoveError::EmptyColumn`] while any column is empty.
    pub fn deal(&mut self) -> Result<(), MoveError> {
        if self.table.stock.len() < COLUMNS {
            return Err(MoveError::NothingToDeal);
        }
        if self
            .table
            .columns
            .iter()
            .any(|column| column.cards().is_empty())
        {
            return Err(MoveError::EmptyColumn);
        }
        self.history.push(self.table.clone());
        let table = &mut self.table;
        let row = table.stock.split_off(table.stock.len() - COLUMNS);
        for (column, card) in table.columns.iter_mut().zip(row) {
            column.cards.push(card);
        }
        table.moves += 1;
        table.score -= 1;
        for column in 0..COLUMNS {
            table.clear_run(column);
        }
        Ok(())
    }

    /// The best column for the run at `source` on a single click: one whose top card has the
    /// same suit, then any other card that fits, then an empty column.
    #[must_use]
    pub fn best_target(&self, source: Source) -> Option<usize> {
        let suit = self.cards_at(source).ok()?.first()?.suit();
        let top_suit = |column: usize| {
            self.table.columns[column]
                .cards()
                .last()
                .map(|card| card.suit())
        };
        let fits = |column: &usize| self.can_move(source, *column);
        (0..COLUMNS)
            .filter(fits)
            .min_by_key(|&column| match top_suit(column) {
                Some(top) if top == suit => 0,
                Some(_) => 1,
                None => 2,
            })
    }
}

impl Table {
    /// If `column` ends with a face-up King-to-Ace run of one suit, remove it and score it.
    fn clear_run(&mut self, column: usize) {
        let Some(cards) = self.columns.get_mut(column) else {
            return;
        };
        let Some(start) = cards.cards.len().checked_sub(Rank::ALL.len()) else {
            return;
        };
        let tail = &cards.cards[start..];
        if start < cards.face_down || tail[0].rank() != Rank::King || !is_suited_run(tail) {
            return;
        }
        self.cleared.push(tail[0].suit());
        cards.cards.truncate(start);
        cards.reveal_top();
        self.score += RUN_BONUS;
    }
}

/// Whether `cards` (bottom first) descend one rank at a time in a single suit.
fn is_suited_run(cards: &[Card]) -> bool {
    cards.windows(2).all(|pair| {
        pair[0].suit() == pair[1].suit() && pair[1].rank().next() == Some(pair[0].rank())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    fn face_up(cards: Vec<Card>) -> Column {
        Column {
            cards,
            face_down: 0,
        }
    }

    /// A game with empty columns and stock, for hand-built positions.
    fn empty_game() -> Spider {
        Spider {
            table: Table {
                columns: Default::default(),
                stock: Vec::new(),
                cleared: Vec::new(),
                moves: 0,
                score: STARTING_SCORE,
            },
            suit_count: SuitCount::Four,
            history: Vec::new(),
        }
    }

    /// King down to `lowest` in `suit`, bottom first.
    fn run_down_to(lowest: Rank, suit: Suit) -> Vec<Card> {
        Rank::ALL
            .iter()
            .rev()
            .take_while(|&&rank| rank.value() >= lowest.value())
            .map(|&rank| card(rank, suit))
            .collect()
    }

    #[test]
    fn deal_uses_104_cards_of_the_chosen_suits() {
        for suit_count in SuitCount::ALL {
            let game = Spider::new(3, suit_count);

            let cards = game
                .columns()
                .iter()
                .flat_map(Column::cards)
                .chain(&game.table.stock);
            let mut suits: Vec<Suit> = cards.map(|card| card.suit()).collect();
            let total = suits.len();
            suits.sort_by_key(|suit| suit.name());
            suits.dedup();

            assert_eq!(total, 104);
            assert_eq!(suits.len(), suit_count.suits().len());
            assert_eq!(game.table.stock.len(), 50);
            assert_eq!(game.columns()[9].face_down(), 4);
        }
    }

    #[test]
    fn same_seed_gives_same_deal() {
        assert_eq!(
            Spider::new(8, SuitCount::Two).table,
            Spider::new(8, SuitCount::Two).table
        );
    }

    #[test]
    fn cards_build_down_on_any_suit_but_only_suited_runs_move() {
        let mut game = empty_game();
        game.table.columns[0] = face_up(vec![
            card(Rank::Nine, Suit::Hearts),
            card(Rank::Eight, Suit::Spades),
            card(Rank::Seven, Suit::Spades),
        ]);
        game.table.columns[1] = face_up(vec![card(Rank::Nine, Suit::Clubs)]);

        let mixed = Source {
            column: 0,
            index: 0,
        };
        let suited = Source {
            column: 0,
            index: 1,
        };

        assert_eq!(game.cards_at(mixed), Err(MoveError::NoRun));
        game.move_cards(suited, 1)
            .expect("8-7 of spades on the 9 of clubs");
        assert_eq!(game.columns()[1].cards().len(), 3);
        assert_eq!(game.score(), STARTING_SCORE - 1);
        assert_eq!(
            game.move_cards(
                Source {
                    column: 1,
                    index: 0
                },
                0
            ),
            Err(MoveError::NoRun),
            "9 of clubs under spades is not one suit"
        );
        game.move_cards(
            Source {
                column: 1,
                index: 1,
            },
            0,
        )
        .expect("the spades run fits on the 9 of hearts");
    }

    #[test]
    fn moving_a_run_turns_the_card_beneath_face_up() {
        let mut game = empty_game();
        game.table.columns[0] = Column {
            cards: vec![card(Rank::Two, Suit::Clubs), card(Rank::Five, Suit::Hearts)],
            face_down: 1,
        };

        game.move_cards(
            Source {
                column: 0,
                index: 1,
            },
            3,
        )
        .expect("any card fills an empty column");

        assert_eq!(game.columns()[0].face_down(), 0);
    }

    #[test]
    fn a_finished_run_is_cleared_and_scores() {
        let mut game = empty_game();
        game.table.columns[0] = Column {
            cards: [
                vec![card(Rank::Four, Suit::Diamonds)],
                run_down_to(Rank::Two, Suit::Spades),
            ]
            .concat(),
            face_down: 1,
        };
        game.table.columns[1] = face_up(vec![card(Rank::Ace, Suit::Spades)]);

        game.move_cards(
            Source {
                column: 1,
                index: 0,
            },
            0,
        )
        .expect("ace onto the two");

        assert_eq!(game.cleared(), [Suit::Spades]);
        assert_eq!(
            game.columns()[0].cards(),
            [card(Rank::Four, Suit::Diamonds)]
        );
        assert_eq!(game.columns()[0].face_down(), 0);
        assert_eq!(game.score(), STARTING_SCORE - 1 + RUN_BONUS);
    }

    #[test]
    fn dealing_needs_every_column_filled_and_a_stock() {
        let mut game = Spider::new(4, SuitCount::One);
        let before: Vec<usize> = game
            .columns()
            .iter()
            .map(|column| column.cards().len())
            .collect();

        game.deal().expect("deal a row");

        for (column, count) in game.columns().iter().zip(before) {
            assert_eq!(column.cards().len(), count + 1);
        }
        assert_eq!(game.deals_left(), 4);

        game.table.columns[2].cards.clear();
        assert_eq!(game.deal(), Err(MoveError::EmptyColumn));
        game.table.stock.clear();
        assert_eq!(game.deal(), Err(MoveError::NothingToDeal));
    }

    #[test]
    fn undo_restores_moves_deals_and_score() {
        let mut game = Spider::new(6, SuitCount::Two);
        let start = game.table.clone();

        game.deal().expect("deal");
        game.undo().expect("undo");

        assert_eq!(game.table, start);
        assert_eq!(game.undo(), Err(MoveError::NothingToUndo));
    }

    #[test]
    fn best_target_prefers_the_same_suit_then_any_card_then_empty() {
        let mut game = empty_game();
        game.table.columns[0] = face_up(vec![card(Rank::Six, Suit::Hearts)]);
        game.table.columns[1] = face_up(vec![card(Rank::Seven, Suit::Clubs)]);
        game.table.columns[2] = face_up(vec![card(Rank::Seven, Suit::Hearts)]);
        let six = Source {
            column: 0,
            index: 0,
        };

        assert_eq!(game.best_target(six), Some(2));
        game.table.columns[2] = face_up(vec![card(Rank::King, Suit::Hearts)]);
        assert_eq!(game.best_target(six), Some(1));
        game.table.columns[1] = face_up(vec![card(Rank::King, Suit::Clubs)]);
        assert_eq!(game.best_target(six), Some(3));
    }

    #[test]
    fn clearing_eight_runs_wins() {
        let mut game = empty_game();
        for (column, suit) in Suit::ALL.into_iter().cycle().take(RUNS).enumerate() {
            game.table.columns[column] = face_up(run_down_to(Rank::Two, suit));
            game.table.columns[COLUMNS - 1] = face_up(vec![card(Rank::Ace, suit)]);
            game.move_cards(
                Source {
                    column: COLUMNS - 1,
                    index: 0,
                },
                column,
            )
            .expect("ace completes the run");
        }

        assert!(game.is_won());
    }
}
