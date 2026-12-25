//! Klondike solitaire rules: dealing, legal moves, drawing, scoring, undo and
//! auto-complete.
//!
//! The state lives in [`Klondike`]; the user interface only reads it and calls its methods,
//! so every rule is unit-tested here without a window.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use crate::cards::Column;
use crate::cards::{Card, Deck, Rank};

/// Number of tableau columns.
pub const COLUMNS: usize = 7;

/// Number of foundations, one per suit.
pub const FOUNDATIONS: usize = 4;

/// How many cards one click on the stock turns over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DrawMode {
    /// Turn one card at a time (easier).
    #[default]
    One,
    /// Turn three cards at a time (harder); only the top one can be played.
    Three,
}

impl DrawMode {
    const fn count(self) -> usize {
        match self {
            Self::One => 1,
            Self::Three => 3,
        }
    }
}

/// How a game is scored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Scoring {
    /// Points for good moves, less for turning the waste over; never below 0. Unlimited
    /// passes through the stock.
    #[default]
    Standard,
    /// Money: each deal costs [`VEGAS_STAKE`] and each card sent to a foundation pays
    /// [`VEGAS_PER_CARD`]. One pass through the stock in Draw 1, three in Draw 3.
    Vegas,
}

impl Scoring {
    /// Every way of scoring, in the order offered.
    pub const ALL: [Self; 2] = [Self::Standard, Self::Vegas];

    /// The name shown on the scoring choice.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Vegas => "Vegas",
        }
    }
}

/// What a deal costs under [`Scoring::Vegas`].
pub const VEGAS_STAKE: i32 = 52;

/// What each card sent to a foundation pays under [`Scoring::Vegas`].
pub const VEGAS_PER_CARD: i32 = 5;

/// Something that changes the score.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scored {
    /// A card left the waste for the tableau.
    WasteToTableau,
    /// A card reached a foundation.
    ToFoundation,
    /// A face-down tableau card was turned up.
    Turned,
    /// A card came back off a foundation.
    FromFoundation,
    /// The waste was turned over to make a new stock.
    Recycled,
}

/// Where a moved card or run comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    /// The top card of the waste pile.
    Waste,
    /// The top card of a foundation.
    Foundation(usize),
    /// The card at `index` in tableau `column` and every card on top of it.
    Tableau {
        /// Column number, 0 to 6.
        column: usize,
        /// Position in the column, 0 at the bottom.
        index: usize,
    },
}

/// Where a moved card or run goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    /// A foundation, 0 to 3. Only single cards may go there.
    Foundation(usize),
    /// A tableau column, 0 to 6.
    Tableau(usize),
}

/// A suggested next step, from [`Klondike::hint`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    /// Move the card or run at the source onto the target.
    Move(Source, Target),
    /// Turn over the stock (or, when it is empty, the waste back into it).
    Draw,
}

/// Why a move was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The source has no card at that position, or the card is face down.
    #[error("there is no face-up card there to move")]
    NoCard,
    /// The cards do not fit on the target under the rules.
    #[error("that move is not allowed")]
    NotAllowed,
    /// Both the stock and the waste are empty.
    #[error("the stock and waste are both empty")]
    NothingToDraw,
    /// The stock is empty and Vegas scoring allows no more passes through it.
    #[error("no more passes through the stock are allowed")]
    NoPassesLeft,
    /// There is no earlier position to return to.
    #[error("there is nothing to undo")]
    NothingToUndo,
}

/// Everything that changes during play, kept separate so undo can snapshot it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Table {
    stock: Vec<Card>,
    waste: Vec<Card>,
    foundations: [Vec<Card>; FOUNDATIONS],
    tableau: [Column; COLUMNS],
    moves: u32,
    /// The score so far. `default` lets games saved before scoring existed load, at 0.
    #[serde(default)]
    score: i32,
    /// Times the waste has been turned over.
    #[serde(default)]
    recycles: u8,
}

/// A game of Klondike solitaire.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Klondike {
    table: Table,
    draw_mode: DrawMode,
    #[serde(default)]
    scoring: Scoring,
    history: Vec<Table>,
}

impl Klondike {
    /// Deal a new game.
    ///
    /// # Arguments
    ///
    /// * `seed` - Selects the deal; the same seed always gives the same deal.
    /// * `draw_mode` - Whether the stock turns over one or three cards at a time.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::klondike::{DrawMode, Klondike};
    ///
    /// let game = Klondike::new(1, DrawMode::One);
    /// assert_eq!(game.stock().len(), 24);
    /// assert_eq!(game.tableau()[6].cards().len(), 7);
    /// ```
    #[must_use]
    pub fn new(seed: u64, draw_mode: DrawMode) -> Self {
        let mut deck = Deck::standard();
        deck.shuffle(&mut StdRng::seed_from_u64(seed));
        // `std::array::from_fn` builds the 7 columns; column i gets i + 1 cards, i face down.
        let tableau = std::array::from_fn(|column| Column {
            cards: deck.deal(column + 1),
            face_down: column,
        });
        Self {
            table: Table {
                stock: deck.deal(deck.len()),
                waste: Vec::new(),
                foundations: Default::default(),
                tableau,
                moves: 0,
                score: 0,
                recycles: 0,
            },
            draw_mode,
            scoring: Scoring::Standard,
            history: Vec::new(),
        }
    }

    /// The same deal scored by `scoring`, from its first move.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::klondike::{DrawMode, Klondike, Scoring, VEGAS_STAKE};
    ///
    /// let game = Klondike::new(1, DrawMode::Three).with_scoring(Scoring::Vegas);
    /// assert_eq!(game.score(), -VEGAS_STAKE);
    /// assert_eq!(game.redeals_left(), Some(2));
    /// ```
    #[must_use]
    pub fn with_scoring(mut self, scoring: Scoring) -> Self {
        self.scoring = scoring;
        self.table.score = match scoring {
            Scoring::Standard => 0,
            Scoring::Vegas => -VEGAS_STAKE,
        };
        self
    }

    /// How this game is scored.
    #[must_use]
    pub const fn scoring(&self) -> Scoring {
        self.scoring
    }

    /// The score so far: points under [`Scoring::Standard`], money won (negative while
    /// behind the stake) under [`Scoring::Vegas`].
    #[must_use]
    pub const fn score(&self) -> i32 {
        self.table.score
    }

    /// Times the waste may still be turned over, or `None` when there is no limit.
    #[must_use]
    pub const fn redeals_left(&self) -> Option<u8> {
        match self.scoring {
            Scoring::Standard => None,
            Scoring::Vegas => {
                let allowed: u8 = match self.draw_mode {
                    DrawMode::One => 0,
                    DrawMode::Three => 2,
                };
                Some(allowed.saturating_sub(self.table.recycles))
            }
        }
    }

    /// Change the score for `event`.
    fn score_for(&mut self, event: Scored) {
        let points = match (self.scoring, event) {
            (Scoring::Standard, Scored::WasteToTableau | Scored::Turned) => 5,
            (Scoring::Standard, Scored::ToFoundation) => 10,
            (Scoring::Standard, Scored::FromFoundation) => -15,
            (Scoring::Standard, Scored::Recycled) => match self.draw_mode {
                DrawMode::One => -100,
                DrawMode::Three => -20,
            },
            (Scoring::Vegas, Scored::ToFoundation) => VEGAS_PER_CARD,
            (Scoring::Vegas, Scored::FromFoundation) => -VEGAS_PER_CARD,
            (Scoring::Vegas, Scored::WasteToTableau | Scored::Turned | Scored::Recycled) => 0,
        };
        let score = self.table.score + points;
        self.table.score = match self.scoring {
            // Standard points never drop below 0.
            Scoring::Standard => score.max(0),
            Scoring::Vegas => score,
        };
    }

    /// Face-down cards left to draw, bottom first.
    #[must_use]
    pub fn stock(&self) -> &[Card] {
        &self.table.stock
    }

    /// Drawn cards, bottom first; only the last one can be played.
    #[must_use]
    pub fn waste(&self) -> &[Card] {
        &self.table.waste
    }

    /// The four foundations, each bottom (Ace) first.
    #[must_use]
    pub fn foundations(&self) -> &[Vec<Card>; FOUNDATIONS] {
        &self.table.foundations
    }

    /// The seven tableau columns.
    #[must_use]
    pub fn tableau(&self) -> &[Column; COLUMNS] {
        &self.table.tableau
    }

    /// The draw mode chosen for this game.
    #[must_use]
    pub const fn draw_mode(&self) -> DrawMode {
        self.draw_mode
    }

    /// Number of moves made so far (draws included, undone moves excluded).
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
            .all(|foundation| foundation.len() == Rank::ALL.len())
    }

    /// Whether [`Self::undo`] would succeed.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Take back the last move or draw.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NothingToUndo`] at the start of the game.
    pub fn undo(&mut self) -> Result<(), MoveError> {
        self.table = self.history.pop().ok_or(MoveError::NothingToUndo)?;
        Ok(())
    }

    /// Turn cards from the stock onto the waste, or recycle the waste when the stock is empty.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NothingToDraw`] when both piles are empty, and
    /// [`MoveError::NoPassesLeft`] when the stock is empty and the scoring allows no more
    /// passes.
    pub fn draw(&mut self) -> Result<(), MoveError> {
        if self.table.stock.is_empty() && self.table.waste.is_empty() {
            return Err(MoveError::NothingToDraw);
        }
        let recycling = self.table.stock.is_empty();
        if recycling && self.redeals_left() == Some(0) {
            return Err(MoveError::NoPassesLeft);
        }
        self.history.push(self.table.clone());
        let table = &mut self.table;
        if recycling {
            // Turning the waste over puts its bottom card back on top of the stock.
            table.stock.extend(table.waste.drain(..).rev());
            table.recycles = table.recycles.saturating_add(1);
        } else {
            let take = self.draw_mode.count().min(table.stock.len());
            let split = table.stock.len() - take;
            table.waste.extend(table.stock.drain(split..).rev());
        }
        table.moves += 1;
        if recycling {
            self.score_for(Scored::Recycled);
        }
        Ok(())
    }

    /// The cards that would move from `source`, bottom card first.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NoCard`] if there is no face-up card at `source`.
    pub fn cards_at(&self, source: Source) -> Result<&[Card], MoveError> {
        let table = &self.table;
        let cards: &[Card] = match source {
            Source::Waste => last_one(&table.waste),
            Source::Foundation(index) => {
                last_one(table.foundations.get(index).ok_or(MoveError::NoCard)?)
            }
            Source::Tableau { column, index } => {
                let column = table.tableau.get(column).ok_or(MoveError::NoCard)?;
                if index < column.face_down {
                    return Err(MoveError::NoCard);
                }
                column.cards.get(index..).unwrap_or_default()
            }
        };
        if cards.is_empty() {
            return Err(MoveError::NoCard);
        }
        Ok(cards)
    }

    /// Whether moving from `source` to `target` is legal.
    #[must_use]
    pub fn can_move(&self, source: Source, target: Target) -> bool {
        self.cards_at(source)
            .is_ok_and(|cards| self.accepts(target, cards) && !same_pile(source, target))
    }

    /// Move a card or run from `source` to `target`.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::NoCard`] if there is nothing to move, or
    /// [`MoveError::NotAllowed`] if the target does not accept the cards.
    pub fn move_cards(&mut self, source: Source, target: Target) -> Result<(), MoveError> {
        let count = self.cards_at(source)?.len();
        if !self.can_move(source, target) {
            return Err(MoveError::NotAllowed);
        }
        self.history.push(self.table.clone());
        let table = &mut self.table;
        let mut turned = false;
        let moved: Vec<Card> = match source {
            Source::Waste => table.waste.split_off(table.waste.len() - count),
            Source::Foundation(index) => {
                let foundation = &mut table.foundations[index];
                foundation.split_off(foundation.len() - count)
            }
            Source::Tableau { column, index } => {
                let column = &mut table.tableau[column];
                let moved = column.cards.split_off(index);
                let face_down = column.face_down;
                column.reveal_top();
                turned = column.face_down < face_down;
                moved
            }
        };
        match target {
            Target::Foundation(index) => table.foundations[index].extend(moved),
            Target::Tableau(column) => table.tableau[column].cards.extend(moved),
        }
        table.moves += 1;
        let scored = match (source, target) {
            (Source::Waste, Target::Tableau(_)) => Some(Scored::WasteToTableau),
            (Source::Foundation(_), Target::Tableau(_)) => Some(Scored::FromFoundation),
            (Source::Waste | Source::Tableau { .. }, Target::Foundation(_)) => {
                Some(Scored::ToFoundation)
            }
            (Source::Foundation(_), Target::Foundation(_))
            | (Source::Tableau { .. }, Target::Tableau(_)) => None,
        };
        // `chain` adds the turned-up card, when there is one, to the move's own score.
        for event in scored.into_iter().chain(turned.then_some(Scored::Turned)) {
            self.score_for(event);
        }
        Ok(())
    }

    /// The best place to send the cards at `source` with a single click: a foundation for a
    /// single card if one accepts it, otherwise the first tableau column that does.
    #[must_use]
    pub fn best_target(&self, source: Source) -> Option<Target> {
        let foundations = (0..FOUNDATIONS).map(Target::Foundation);
        let columns = (0..COLUMNS).map(Target::Tableau);
        foundations
            .chain(columns)
            .find(|&target| self.can_move(source, target))
    }

    /// A good next step, or `None` when nothing helps (or the game is won). In order of
    /// preference: a card to a foundation, since it never has to come back; a run that
    /// uncovers a face-down card; the waste card onto the tableau; and drawing, when some
    /// card in the stock or waste fits somewhere.
    #[must_use]
    pub fn hint(&self) -> Option<Hint> {
        if self.is_won() {
            return None;
        }
        let table = &self.table;
        let foundations = (0..FOUNDATIONS).map(Target::Foundation);
        let columns = (0..COLUMNS).map(Target::Tableau);
        let column_tops = (0..COLUMNS).filter_map(|column| {
            let index = table.tableau[column].cards.len().checked_sub(1)?;
            Some(Source::Tableau { column, index })
        });
        let to_foundation = std::iter::once(Source::Waste)
            .chain(column_tops)
            .flat_map(|source| foundations.clone().map(move |target| (source, target)));
        let uncovering = (0..COLUMNS)
            .filter(|&column| table.tableau[column].face_down > 0)
            .map(|column| Source::Tableau {
                column,
                index: table.tableau[column].face_down,
            })
            .flat_map(|source| columns.clone().map(move |target| (source, target)));
        let from_waste = columns.clone().map(|target| (Source::Waste, target));
        if let Some((source, target)) = to_foundation
            .chain(uncovering)
            .chain(from_waste)
            .find(|&(source, target)| self.can_move(source, target))
        {
            return Some(Hint::Move(source, target));
        }
        let targets = foundations.chain(columns);
        // Waste cards come round again only if the waste may be turned over.
        let waste: &[Card] = if self.redeals_left() == Some(0) {
            &[]
        } else {
            &table.waste
        };
        let worth_drawing = table.stock.iter().chain(waste).any(|card| {
            // `from_ref` views one card as a one-card slice, without copying it.
            targets
                .clone()
                .any(|target| self.accepts(target, std::slice::from_ref(card)))
        });
        worth_drawing.then_some(Hint::Draw)
    }

    /// Whether the game can finish itself: every card is face up and the stock and waste are
    /// empty, so only foundation moves remain.
    #[must_use]
    pub fn can_auto_complete(&self) -> bool {
        !self.is_won()
            && self.table.stock.is_empty()
            && self.table.waste.is_empty()
            && self
                .table
                .tableau
                .iter()
                .all(|column| column.face_down == 0)
    }

    /// Move one card to a foundation as part of auto-complete.
    ///
    /// # Returns
    ///
    /// `true` if a card moved, `false` if none could.
    pub fn auto_complete_step(&mut self) -> bool {
        let sources = (0..COLUMNS).filter_map(|column| {
            let index = self.table.tableau[column].cards.len().checked_sub(1)?;
            Some(Source::Tableau { column, index })
        });
        let step = sources
            .flat_map(|source| {
                (0..FOUNDATIONS).map(move |index| (source, Target::Foundation(index)))
            })
            .find(|&(source, target)| self.can_move(source, target));
        step.is_some_and(|(source, target)| self.move_cards(source, target).is_ok())
    }

    /// Whether `target` accepts `cards` (bottom card first) under Klondike rules.
    fn accepts(&self, target: Target, cards: &[Card]) -> bool {
        let Some(&bottom) = cards.first() else {
            return false;
        };
        match target {
            Target::Foundation(index) => {
                let Some(foundation) = self.table.foundations.get(index) else {
                    return false;
                };
                cards.len() == 1
                    && match foundation.last() {
                        None => bottom.rank() == Rank::Ace,
                        Some(&top) => {
                            top.suit() == bottom.suit() && top.rank().next() == Some(bottom.rank())
                        }
                    }
            }
            Target::Tableau(column) => {
                let Some(column) = self.table.tableau.get(column) else {
                    return false;
                };
                match column.cards.last() {
                    None => bottom.rank() == Rank::King,
                    Some(&top) => {
                        top.suit().color() != bottom.suit().color()
                            && bottom.rank().next() == Some(top.rank())
                    }
                }
            }
        }
    }
}

/// The last card of `pile` as a one-card slice, or an empty slice.
fn last_one(pile: &[Card]) -> &[Card] {
    &pile[pile.len().saturating_sub(1)..]
}

/// Whether moving from `source` to `target` would leave the cards where they are.
const fn same_pile(source: Source, target: Target) -> bool {
    match (source, target) {
        (Source::Foundation(from), Target::Foundation(to)) => from == to,
        (Source::Tableau { column, .. }, Target::Tableau(to)) => column == to,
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

    /// A game whose table is replaced by a hand-built position.
    fn with_table(table: Table) -> Klondike {
        Klondike {
            table,
            draw_mode: DrawMode::One,
            scoring: Scoring::Standard,
            history: Vec::new(),
        }
    }

    fn empty_table() -> Table {
        Table {
            stock: Vec::new(),
            waste: Vec::new(),
            foundations: Default::default(),
            tableau: Default::default(),
            moves: 0,
            score: 0,
            recycles: 0,
        }
    }

    #[test]
    fn standard_scoring_rewards_progress_and_charges_for_recycling() {
        let mut table = empty_table();
        table.tableau[0] = Column {
            cards: vec![card(Rank::Two, Suit::Clubs), card(Rank::Ace, Suit::Hearts)],
            face_down: 1,
        };
        table.tableau[1] = face_up(&[card(Rank::Three, Suit::Hearts)]);
        table.waste = vec![card(Rank::King, Suit::Spades)];
        let mut game = with_table(table);

        game.move_cards(
            Source::Tableau {
                column: 0,
                index: 1,
            },
            Target::Foundation(0),
        )
        .expect("an Ace to a foundation");
        assert_eq!(
            game.score(),
            15,
            "10 for the foundation, 5 for the turned card"
        );
        game.move_cards(Source::Foundation(0), Target::Tableau(0))
            .expect("the Ace back on the Two");
        assert_eq!(game.score(), 0);
        game.undo().expect("the move back");
        assert_eq!(game.score(), 15);

        game.draw().expect("turning the waste over");
        assert_eq!(game.score(), 0, "the charge stops at 0");
    }

    #[test]
    fn vegas_scoring_pays_per_card_and_limits_passes() {
        let mut game = Klondike::new(2, DrawMode::One).with_scoring(Scoring::Vegas);
        assert_eq!(game.score(), -VEGAS_STAKE);
        while !game.stock().is_empty() {
            game.draw().expect("a stock card");
        }
        assert_eq!(game.redeals_left(), Some(0));
        assert_eq!(game.draw(), Err(MoveError::NoPassesLeft));

        let mut table = empty_table();
        table.waste = vec![card(Rank::Ace, Suit::Clubs)];
        let mut vegas = with_table(table).with_scoring(Scoring::Vegas);
        vegas
            .move_cards(Source::Waste, Target::Foundation(0))
            .expect("an Ace to a foundation");
        assert_eq!(vegas.score(), VEGAS_PER_CARD - VEGAS_STAKE);

        // Draw 3 allows three passes: two turns of the waste.
        let mut three = Klondike::new(2, DrawMode::Three).with_scoring(Scoring::Vegas);
        for _ in 0..2 {
            while !three.stock().is_empty() {
                three.draw().expect("a stock card");
            }
            three.draw().expect("a pass is left");
        }
        while !three.stock().is_empty() {
            three.draw().expect("a stock card");
        }
        assert_eq!(three.draw(), Err(MoveError::NoPassesLeft));
        assert_eq!(
            three.score(),
            -VEGAS_STAKE,
            "turning the waste costs nothing"
        );
    }

    fn face_up(cards: &[Card]) -> Column {
        Column {
            cards: cards.to_vec(),
            face_down: 0,
        }
    }

    fn all_cards(game: &Klondike) -> HashSet<Card> {
        let table = &game.table;
        table
            .stock
            .iter()
            .chain(&table.waste)
            .chain(table.foundations.iter().flatten())
            .chain(table.tableau.iter().flat_map(|column| &column.cards))
            .copied()
            .collect()
    }

    #[test]
    fn hint_prefers_a_foundation_move_then_uncovering_a_card() {
        let mut table = empty_table();
        table.tableau[0] = Column {
            cards: vec![card(Rank::Two, Suit::Clubs), card(Rank::Nine, Suit::Hearts)],
            face_down: 1,
        };
        table.tableau[1] = face_up(&[card(Rank::Ten, Suit::Spades)]);
        table.waste = vec![card(Rank::Ace, Suit::Diamonds)];
        let mut game = with_table(table);

        assert_eq!(
            game.hint(),
            Some(Hint::Move(Source::Waste, Target::Foundation(0)))
        );
        game.table.waste.clear();
        assert_eq!(
            game.hint(),
            Some(Hint::Move(
                Source::Tableau {
                    column: 0,
                    index: 1
                },
                Target::Tableau(1)
            ))
        );
    }

    #[test]
    fn hint_draws_only_when_a_hidden_card_fits_somewhere() {
        let mut table = empty_table();
        table.tableau[0] = face_up(&[card(Rank::Five, Suit::Clubs)]);
        table.stock = vec![card(Rank::Four, Suit::Hearts)];
        let mut game = with_table(table);

        assert_eq!(game.hint(), Some(Hint::Draw));
        game.table.stock = vec![card(Rank::Four, Suit::Spades)];
        assert_eq!(game.hint(), None);
    }

    #[test]
    fn deal_places_every_card_once_with_one_face_up_per_column() {
        let game = Klondike::new(42, DrawMode::One);

        assert_eq!(all_cards(&game).len(), 52);
        assert_eq!(game.stock().len(), 24);
        for (index, column) in game.tableau().iter().enumerate() {
            assert_eq!(column.cards().len(), index + 1);
            assert_eq!(column.face_down(), index);
        }
    }

    #[test]
    fn same_seed_gives_same_deal() {
        let first = Klondike::new(9, DrawMode::One);
        let second = Klondike::new(9, DrawMode::Three);

        assert_eq!(first.table, second.table);
    }

    #[test]
    fn draw_turns_one_or_three_cards_then_recycles() {
        let mut one = Klondike::new(3, DrawMode::One);
        let mut three = Klondike::new(3, DrawMode::Three);
        let top_of_stock = *one.stock().last().expect("stock has cards");

        one.draw().expect("draw");
        three.draw().expect("draw");

        assert_eq!(one.waste(), [top_of_stock]);
        assert_eq!(three.waste().len(), 3);
        assert_eq!(three.waste()[0], top_of_stock);

        for _ in 0..7 {
            three.draw().expect("draw");
        }
        assert_eq!(three.stock(), []);
        three.draw().expect("recycle");
        assert_eq!(three.stock().len(), 24);
        assert_eq!(*three.stock().last().expect("stock"), top_of_stock);
    }

    #[test]
    fn drawing_from_two_empty_piles_fails() {
        let mut game = with_table(empty_table());

        assert_eq!(game.draw(), Err(MoveError::NothingToDraw));
    }

    #[test]
    fn foundations_build_up_by_suit_from_ace() {
        let mut table = empty_table();
        table.waste = vec![card(Rank::Two, Suit::Hearts), card(Rank::Ace, Suit::Hearts)];
        let mut game = with_table(table);

        assert!(!game.can_move(Source::Waste, Target::Tableau(0)));
        game.move_cards(Source::Waste, Target::Foundation(2))
            .expect("ace");
        game.move_cards(Source::Waste, Target::Foundation(2))
            .expect("two");

        assert_eq!(game.foundations()[2].len(), 2);
        assert_eq!(game.waste(), []);
    }

    #[test]
    fn tableau_builds_down_in_alternating_colors_and_kings_fill_gaps() {
        let mut table = empty_table();
        table.tableau[0] = face_up(&[card(Rank::Ten, Suit::Spades)]);
        table.waste = vec![
            card(Rank::King, Suit::Clubs),
            card(Rank::Nine, Suit::Clubs),
            card(Rank::Nine, Suit::Hearts),
        ];
        let mut game = with_table(table);

        assert!(game.can_move(Source::Waste, Target::Tableau(0)));
        assert!(
            !game.can_move(Source::Waste, Target::Tableau(1)),
            "only Kings on empty"
        );
        game.move_cards(Source::Waste, Target::Tableau(0))
            .expect("red 9 on black 10");
        assert_eq!(
            game.move_cards(Source::Waste, Target::Tableau(0)),
            Err(MoveError::NotAllowed),
            "black 9 cannot follow red 9"
        );
        game.undo().expect("undo");
        game.undo().expect_err("only one move was made");
        game.move_cards(Source::Waste, Target::Tableau(0))
            .expect("9 again");
        game.move_cards(Source::Waste, Target::Tableau(1))
            .expect_err("9 of clubs on empty");
    }

    #[test]
    fn moving_a_run_reveals_the_card_beneath() {
        let mut table = empty_table();
        table.tableau[0] = Column {
            cards: vec![
                card(Rank::Two, Suit::Clubs),
                card(Rank::Queen, Suit::Hearts),
                card(Rank::Jack, Suit::Spades),
            ],
            face_down: 1,
        };
        table.tableau[1] = face_up(&[card(Rank::King, Suit::Spades)]);
        let mut game = with_table(table);

        let run = Source::Tableau {
            column: 0,
            index: 1,
        };
        game.move_cards(run, Target::Tableau(1))
            .expect("Q-J onto black K");

        assert_eq!(game.tableau()[1].cards().len(), 3);
        assert_eq!(game.tableau()[0].face_down(), 0);
        assert_eq!(game.moves(), 1);
        assert!(
            game.cards_at(Source::Tableau {
                column: 0,
                index: 0
            })
            .is_ok()
        );
    }

    #[test]
    fn face_down_cards_and_runs_onto_foundations_are_refused() {
        let game = Klondike::new(5, DrawMode::One);

        let hidden = Source::Tableau {
            column: 6,
            index: 0,
        };
        let run = Source::Tableau {
            column: 1,
            index: 0,
        };

        assert_eq!(game.cards_at(hidden), Err(MoveError::NoCard));
        assert!(!game.can_move(run, Target::Foundation(0)));
    }

    #[test]
    fn best_target_prefers_a_foundation() {
        let mut table = empty_table();
        table.waste = vec![card(Rank::Ace, Suit::Diamonds)];
        let game = with_table(table);

        assert_eq!(game.best_target(Source::Waste), Some(Target::Foundation(0)));
    }

    #[test]
    fn auto_complete_finishes_an_open_position() {
        let mut table = empty_table();
        for (index, suit) in Suit::ALL.into_iter().enumerate() {
            table.tableau[index] = face_up(
                &Rank::ALL
                    .iter()
                    .rev()
                    .map(|&rank| card(rank, suit))
                    .collect::<Vec<_>>(),
            );
        }
        let mut game = with_table(table);

        assert!(game.can_auto_complete());
        let mut steps = 0;
        while game.auto_complete_step() {
            steps += 1;
        }

        assert_eq!(steps, 52);
        assert!(game.is_won());
        assert!(!game.can_auto_complete());
    }
}
