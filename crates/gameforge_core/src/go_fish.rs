//! Go Fish rules for 2 to 4 players: asking by rank, fishing, books of four, and a computer
//! player that remembers what everyone has asked for.
//!
//! Seat 0 is the person at the screen; the other seats are computer players. Every action is
//! recorded as an [`Event`] so the table can narrate the game.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank};

/// Fewest players at the table.
pub const MIN_PLAYERS: usize = 2;

/// Most players at the table.
pub const MAX_PLAYERS: usize = 4;

/// Number of books in a deck, one per rank.
pub const BOOKS: usize = 13;

/// Cards of one rank that make a book.
const BOOK_SIZE: usize = 4;

/// Something that happened, in the order it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// `asker` asked `target` for `rank` and received `received` cards (0 means "Go fish").
    Asked {
        /// The seat that asked.
        asker: usize,
        /// The seat that was asked.
        target: usize,
        /// The rank asked for.
        rank: Rank,
        /// How many cards changed hands.
        received: usize,
    },
    /// `player` went fishing after a refused ask.
    Fished {
        /// The seat that fished.
        player: usize,
        /// The card drawn, or `None` when the stock was empty. Only the drawer and, on a lucky
        /// catch, everyone else may see it.
        card: Option<Card>,
        /// Whether the card was the rank asked for, which earns another turn.
        lucky: bool,
    },
    /// `player` laid down all four cards of `rank`.
    Book {
        /// The seat that made the book.
        player: usize,
        /// The rank of the book.
        rank: Rank,
    },
    /// `player` ran out of cards and drew one from the stock to keep playing.
    Refilled {
        /// The seat that drew.
        player: usize,
    },
}

/// Why a game could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SetupError {
    /// Go Fish needs 2 to 4 players.
    #[error("Go Fish needs {MIN_PLAYERS} to {MAX_PLAYERS} players, not {0}")]
    PlayerCount(usize),
}

/// Why an ask was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AskError {
    /// Every book has been made.
    #[error("the game is over")]
    GameOver,
    /// You may only ask for a rank you already hold.
    #[error("you can only ask for a rank you hold")]
    RankNotHeld,
    /// The target is yourself, not at the table, or has no cards.
    #[error("that player cannot be asked")]
    InvalidTarget,
}

/// A game of Go Fish.
#[derive(Debug, Serialize, Deserialize)]
pub struct GoFish {
    /// Each seat's hand, kept sorted by rank so it reads well.
    hands: Vec<Vec<Card>>,
    stock: Vec<Card>,
    books: Vec<Vec<Rank>>,
    current: usize,
    /// `known[seat][rank]`: everyone saw `seat` ask for `rank`, so it holds at least one.
    known: Vec<[bool; BOOKS]>,
    events: Vec<Event>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl GoFish {
    /// Shuffle and deal: 7 cards each for two or three players, 5 each for four.
    ///
    /// # Arguments
    ///
    /// * `seed` - Selects the deal and the computer's random choices.
    /// * `players` - Seats at the table, 2 to 4; seat 0 is you.
    ///
    /// # Errors
    ///
    /// Returns [`SetupError::PlayerCount`] for fewer than 2 or more than 4 players.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::go_fish::GoFish;
    ///
    /// let game = GoFish::new(1, 3)?;
    /// assert_eq!(game.players(), 3);
    /// assert_eq!(game.stock_len(), 52 - 3 * 7);
    /// # Ok::<(), gameforge_core::go_fish::SetupError>(())
    /// ```
    pub fn new(seed: u64, players: usize) -> Result<Self, SetupError> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&players) {
            return Err(SetupError::PlayerCount(players));
        }
        let mut rng = StdRng::seed_from_u64(seed);
        let mut deck = Deck::standard();
        deck.shuffle(&mut rng);
        let hand_size = if players <= 3 { 7 } else { 5 };
        let hands = (0..players).map(|_| deck.deal(hand_size)).collect();
        let mut game = Self {
            hands,
            stock: deck.deal(deck.len()),
            books: vec![Vec::new(); players],
            current: 0,
            known: vec![[false; BOOKS]; players],
            events: Vec::new(),
            rng,
        };
        for seat in 0..players {
            sort_hand(&mut game.hands[seat]);
            for rank in Rank::ALL {
                game.lay_book(seat, rank);
            }
        }
        Ok(game)
    }

    /// Number of seats at the table.
    #[must_use]
    pub fn players(&self) -> usize {
        self.hands.len()
    }

    /// The cards in `seat`'s hand, sorted by rank.
    ///
    /// # Panics
    ///
    /// Panics if `seat` is not at the table.
    #[must_use]
    pub fn hand(&self, seat: usize) -> &[Card] {
        &self.hands[seat]
    }

    /// The ranks of the books `seat` has laid down.
    ///
    /// # Panics
    ///
    /// Panics if `seat` is not at the table.
    #[must_use]
    pub fn books(&self, seat: usize) -> &[Rank] {
        &self.books[seat]
    }

    /// Cards left in the stock (the pond).
    #[must_use]
    pub fn stock_len(&self) -> usize {
        self.stock.len()
    }

    /// The seat whose turn it is.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// Everything that has happened, oldest first.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Whether all 13 books have been made.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.books.iter().map(Vec::len).sum::<usize>() == BOOKS
    }

    /// The seats with the most books; more than one means a tie.
    #[must_use]
    pub fn leaders(&self) -> Vec<usize> {
        let best = self.books.iter().map(Vec::len).max().unwrap_or_default();
        (0..self.players())
            .filter(|&seat| self.books[seat].len() == best)
            .collect()
    }

    /// Whether `seat` may be asked by the current player.
    #[must_use]
    pub fn can_ask(&self, seat: usize) -> bool {
        seat != self.current && self.hands.get(seat).is_some_and(|hand| !hand.is_empty())
    }

    /// The current player asks `target` for every card of `rank`.
    ///
    /// The target hands over all its cards of that rank. If it has none, the asker draws from
    /// the stock ("Go fish"). The asker keeps the turn after a successful ask or a lucky catch;
    /// otherwise play passes to the left. A player who runs out of cards draws one if the stock
    /// has any, and is skipped if not.
    ///
    /// # Returns
    ///
    /// How many cards the target handed over.
    ///
    /// # Errors
    ///
    /// Returns [`AskError::GameOver`] once every book is made, [`AskError::RankNotHeld`] if the
    /// asker holds no card of `rank`, or [`AskError::InvalidTarget`] if `target` cannot be
    /// asked.
    pub fn ask(&mut self, target: usize, rank: Rank) -> Result<usize, AskError> {
        if self.is_over() {
            return Err(AskError::GameOver);
        }
        let asker = self.current;
        if !self.hands[asker].iter().any(|card| card.rank() == rank) {
            return Err(AskError::RankNotHeld);
        }
        if !self.can_ask(target) {
            return Err(AskError::InvalidTarget);
        }

        // `extract_if` would be neater, but a partition keeps the hand order stable too.
        let (given, kept): (Vec<Card>, Vec<Card>) = self.hands[target]
            .iter()
            .partition(|card| card.rank() == rank);
        self.hands[target] = kept;
        let received = given.len();
        self.hands[asker].extend(given);
        sort_hand(&mut self.hands[asker]);
        self.events.push(Event::Asked {
            asker,
            target,
            rank,
            received,
        });
        self.known[asker][rank_index(rank)] = true;
        self.known[target][rank_index(rank)] = false;

        let go_again = if received > 0 {
            true
        } else {
            let card = self.stock.pop();
            let lucky = card.is_some_and(|card| card.rank() == rank);
            if let Some(card) = card {
                self.hands[asker].push(card);
                sort_hand(&mut self.hands[asker]);
            }
            self.events.push(Event::Fished {
                player: asker,
                card,
                lucky,
            });
            if let Some(card) = card {
                self.lay_book(asker, card.rank());
            }
            lucky
        };
        self.lay_book(asker, rank);
        self.next_turn(go_again);
        Ok(received)
    }

    /// The computer's choice for the current seat: who to ask, and for which rank.
    ///
    /// It asks a player known to hold a rank it also holds when it can, and otherwise asks
    /// a random player for the rank it holds most of.
    ///
    /// # Returns
    ///
    /// `None` when the game is over.
    pub fn computer_choice(&mut self) -> Option<(usize, Rank)> {
        if self.is_over() {
            return None;
        }
        if let Some(ask) = self.remembered_ask() {
            return Some(ask);
        }
        let rank = *self.most_held().choose(&mut self.rng)?;
        let targets: Vec<usize> = (0..self.players())
            .filter(|&other| self.can_ask(other))
            .collect();
        let target = *targets.choose(&mut self.rng)?;
        Some((target, rank))
    }

    /// A good ask for the current seat, judged as the computer judges it and only from what
    /// every player has heard: a player known to hold a rank the seat also holds, or else
    /// the rank the seat holds most of, from anyone.
    ///
    /// # Returns
    ///
    /// The player to ask (`None` when any player will do) and the rank, or `None` when the
    /// game is over.
    #[must_use]
    pub fn hint(&self) -> Option<(Option<usize>, Rank)> {
        if self.is_over() {
            return None;
        }
        self.remembered_ask()
            .map(|(target, rank)| (Some(target), rank))
            .or_else(|| self.most_held().first().map(|&rank| (None, rank)))
    }

    /// A player the current seat may ask who is known, from earlier asks, to hold a rank
    /// the seat holds too.
    fn remembered_ask(&self) -> Option<(usize, Rank)> {
        dedup_ranks(&self.hands[self.current])
            .into_iter()
            .find_map(|rank| {
                (0..self.players())
                    .find(|&other| self.can_ask(other) && self.known[other][rank_index(rank)])
                    .map(|other| (other, rank))
            })
    }

    /// The ranks the current seat holds the most cards of, in hand order.
    fn most_held(&self) -> Vec<Rank> {
        let hand = &self.hands[self.current];
        let count = |rank: Rank| hand.iter().filter(|card| card.rank() == rank).count();
        let held = dedup_ranks(hand);
        let most = held
            .iter()
            .map(|&rank| count(rank))
            .max()
            .unwrap_or_default();
        held.into_iter()
            .filter(|&rank| count(rank) == most)
            .collect()
    }

    /// Move `seat`'s four cards of `rank` to its books, if it holds all four.
    fn lay_book(&mut self, seat: usize, rank: Rank) {
        let hand = &mut self.hands[seat];
        if hand.iter().filter(|card| card.rank() == rank).count() < BOOK_SIZE {
            return;
        }
        hand.retain(|card| card.rank() != rank);
        self.books[seat].push(rank);
        for known in &mut self.known {
            known[rank_index(rank)] = false;
        }
        self.events.push(Event::Book { player: seat, rank });
    }

    /// Pass the turn (or keep it, after a catch) to the first seat that can play, refilling an
    /// empty hand from the stock on the way.
    fn next_turn(&mut self, go_again: bool) {
        let players = self.players();
        let first = if go_again {
            self.current
        } else {
            (self.current + 1) % players
        };
        for offset in 0..players {
            let seat = (first + offset) % players;
            if self.hands[seat].is_empty()
                && let Some(card) = self.stock.pop()
            {
                self.hands[seat].push(card);
                self.events.push(Event::Refilled { player: seat });
            }
            // A seat with cards but nobody to ask cannot play either.
            let has_target =
                (0..players).any(|other| other != seat && !self.hands[other].is_empty());
            if !self.hands[seat].is_empty() && has_target {
                self.current = seat;
                return;
            }
        }
        // Nobody can ask anyone: lay down every remaining book so the game finishes.
        for seat in 0..players {
            for rank in Rank::ALL {
                self.lay_book(seat, rank);
            }
        }
    }
}

/// Index of `rank` in [`Rank::ALL`], 0 for Ace to 12 for King.
fn rank_index(rank: Rank) -> usize {
    usize::from(rank.value() - 1)
}

/// Sort a hand by rank, then suit, so equal ranks sit together.
fn sort_hand(hand: &mut [Card]) {
    hand.sort_by_key(|card| (card.rank().value(), card.suit() as u8));
}

/// The distinct ranks in a sorted hand, lowest first.
fn dedup_ranks(hand: &[Card]) -> Vec<Rank> {
    let mut ranks: Vec<Rank> = hand.iter().map(|card| card.rank()).collect();
    ranks.dedup();
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::Suit;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// A two-player game with hand-built hands and stock (stock top last).
    fn with_hands(hands: Vec<Vec<Card>>, stock: Vec<Card>) -> GoFish {
        let players = hands.len();
        let mut game = GoFish::new(0, players).expect("valid player count");
        game.hands = hands;
        game.stock = stock;
        game.books = vec![Vec::new(); players];
        game.events.clear();
        game
    }

    #[test]
    fn deal_size_depends_on_player_count() {
        let two = GoFish::new(1, 2).expect("two");
        let four = GoFish::new(1, 4).expect("four");

        let held = |game: &GoFish| {
            (0..game.players())
                .map(|seat| game.hand(seat).len() + game.books(seat).len() * BOOK_SIZE)
                .sum::<usize>()
        };

        assert_eq!(held(&two) + two.stock_len(), 52);
        assert_eq!(two.stock_len(), 38);
        assert_eq!(four.stock_len(), 32);
        assert_eq!(held(&four) + four.stock_len(), 52);
        assert_eq!(
            GoFish::new(1, 5).map(|_| ()),
            Err(SetupError::PlayerCount(5))
        );
        assert_eq!(
            GoFish::new(1, 1).map(|_| ()),
            Err(SetupError::PlayerCount(1))
        );
    }

    #[test]
    fn a_successful_ask_takes_every_card_and_keeps_the_turn() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Five, Suit::Clubs)],
                vec![
                    card(Rank::Five, Suit::Hearts),
                    card(Rank::Five, Suit::Spades),
                    card(Rank::Two, Suit::Clubs),
                ],
            ],
            vec![card(Rank::Nine, Suit::Clubs)],
        );

        let received = game.ask(1, Rank::Five).expect("ask");

        assert_eq!(received, 2);
        assert_eq!(game.hand(0).len(), 3);
        assert_eq!(game.hand(1), [card(Rank::Two, Suit::Clubs)]);
        assert_eq!(game.current(), 0);
    }

    #[test]
    fn hint_asks_a_player_heard_asking_for_a_rank_you_hold() {
        let mut game = with_hands(
            vec![
                vec![
                    card(Rank::Five, Suit::Clubs),
                    card(Rank::Nine, Suit::Clubs),
                    card(Rank::Nine, Suit::Hearts),
                ],
                vec![card(Rank::Two, Suit::Clubs)],
                vec![card(Rank::Three, Suit::Clubs)],
            ],
            vec![card(Rank::Ace, Suit::Clubs)],
        );
        assert_eq!(game.hint(), Some((None, Rank::Nine)), "the rank held most");

        game.known[2][rank_index(Rank::Five)] = true;

        assert_eq!(game.hint(), Some((Some(2), Rank::Five)));
    }

    #[test]
    fn a_refused_ask_fishes_and_passes_the_turn() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Five, Suit::Clubs)],
                vec![card(Rank::Two, Suit::Clubs)],
            ],
            vec![card(Rank::Nine, Suit::Clubs)],
        );

        let received = game.ask(1, Rank::Five).expect("ask");

        assert_eq!(received, 0);
        assert_eq!(game.hand(0).len(), 2);
        assert_eq!(game.current(), 1);
        assert_eq!(
            game.events().last(),
            Some(&Event::Fished {
                player: 0,
                card: Some(card(Rank::Nine, Suit::Clubs)),
                lucky: false
            })
        );
    }

    #[test]
    fn fishing_the_asked_rank_earns_another_turn() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Five, Suit::Clubs)],
                vec![card(Rank::Two, Suit::Clubs)],
            ],
            vec![card(Rank::Five, Suit::Hearts)],
        );

        game.ask(1, Rank::Five).expect("ask");

        assert_eq!(game.current(), 0);
    }

    #[test]
    fn four_of_a_rank_become_a_book() {
        let fives = Suit::ALL.map(|suit| card(Rank::Five, suit));
        let mut game = with_hands(
            vec![
                vec![fives[0], fives[1], fives[2], card(Rank::Ace, Suit::Clubs)],
                vec![fives[3], card(Rank::Two, Suit::Clubs)],
            ],
            vec![card(Rank::Nine, Suit::Clubs)],
        );

        game.ask(1, Rank::Five).expect("ask");

        assert_eq!(game.books(0), [Rank::Five]);
        assert_eq!(game.hand(0), [card(Rank::Ace, Suit::Clubs)]);
        assert!(game.events().contains(&Event::Book {
            player: 0,
            rank: Rank::Five
        }));
    }

    #[test]
    fn asks_are_checked() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Five, Suit::Clubs)],
                vec![card(Rank::Two, Suit::Clubs)],
            ],
            Vec::new(),
        );

        assert_eq!(game.ask(1, Rank::Two), Err(AskError::RankNotHeld));
        assert_eq!(game.ask(0, Rank::Five), Err(AskError::InvalidTarget));
        assert_eq!(game.ask(7, Rank::Five), Err(AskError::InvalidTarget));
    }

    #[test]
    fn an_emptied_hand_draws_from_the_stock() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Five, Suit::Clubs)],
                vec![card(Rank::Five, Suit::Hearts), card(Rank::Two, Suit::Clubs)],
            ],
            vec![card(Rank::Nine, Suit::Clubs)],
        );
        game.ask(1, Rank::Five).expect("ask");
        // Seat 0 now holds two fives; seat 1 holds only the two. Seat 0 asks for fives again.
        game.hands[1].clear();
        game.hands[1].push(card(Rank::Five, Suit::Spades));

        game.ask(1, Rank::Five).expect("ask");

        assert!(game.events().contains(&Event::Refilled { player: 1 }));
        assert_eq!(game.hand(1), [card(Rank::Nine, Suit::Clubs)]);
    }

    #[test]
    fn the_computer_asks_for_a_rank_it_saw_someone_ask_for() {
        let mut game = with_hands(
            vec![
                vec![
                    card(Rank::Seven, Suit::Clubs),
                    card(Rank::Queen, Suit::Clubs),
                ],
                vec![
                    card(Rank::Seven, Suit::Hearts),
                    card(Rank::King, Suit::Hearts),
                    card(Rank::King, Suit::Clubs),
                ],
            ],
            vec![card(Rank::Two, Suit::Clubs)],
        );
        // You ask for sevens and take the computer's; then a refused ask for queens passes the
        // turn. The computer saw you ask for sevens.
        game.ask(1, Rank::Seven).expect("sevens");
        game.hands[1].push(card(Rank::Seven, Suit::Spades));
        game.ask(1, Rank::Queen).expect("queens");

        assert_eq!(game.current(), 1);
        assert_eq!(game.computer_choice(), Some((0, Rank::Seven)));
    }

    #[test]
    fn computer_games_always_finish_with_thirteen_books() {
        for seed in 0..100 {
            let players = MIN_PLAYERS + usize::try_from(seed).unwrap_or_default() % 3;
            let mut game = GoFish::new(seed, players).expect("valid");
            let mut asks = 0;
            while let Some((target, rank)) = game.computer_choice() {
                game.ask(target, rank).expect("computer asks are legal");
                asks += 1;
                assert!(asks < 2000, "seed {seed} does not finish");
            }

            let books: usize = (0..players).map(|seat| game.books(seat).len()).sum();
            assert_eq!(books, BOOKS);
            assert_ne!(game.leaders(), Vec::<usize>::new());
        }
    }
}
