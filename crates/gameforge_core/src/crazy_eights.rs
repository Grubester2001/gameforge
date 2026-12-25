//! Crazy Eights rules for 2 to 4 players: match the top card by suit or rank, eights are
//! wild, draw when stuck, and score the cards left in the other hands.
//!
//! Seat 0 is the person at the screen; the other seats are computer players. Scores carry
//! over from hand to hand until a new game.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank, Suit};

/// Fewest players at the table.
pub const MIN_PLAYERS: usize = 2;

/// Most players at the table.
pub const MAX_PLAYERS: usize = 4;

/// Something that happened, in the order it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// `player` played `card`, naming `named` as the suit to follow when it was an eight.
    Played {
        /// The seat that played.
        player: usize,
        /// The card played.
        card: Card,
        /// The suit named with an eight.
        named: Option<Suit>,
    },
    /// `player` drew `card` from the stock. Only the drawer may see which card it was.
    Drew {
        /// The seat that drew.
        player: usize,
        /// The card drawn.
        card: Card,
    },
    /// `player` could not play and the stock was empty.
    Passed {
        /// The seat that passed.
        player: usize,
    },
    /// The hand ended: `winner` scored `points` from the cards left in the other hands.
    HandWon {
        /// The seat that won the hand.
        winner: usize,
        /// Points scored.
        points: u32,
        /// Whether nobody could play, so the lowest hand won instead of an empty one.
        blocked: bool,
    },
}

/// What a player does on a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Play the card at `index` in the hand, naming `named` if it is an eight.
    Play {
        /// Position in the hand.
        index: usize,
        /// The suit to follow after an eight.
        named: Option<Suit>,
    },
    /// Draw one card from the stock.
    Draw,
    /// Pass, allowed only when stuck with an empty stock.
    Pass,
}

/// Why a game could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SetupError {
    /// Crazy Eights needs 2 to 4 players.
    #[error("Crazy Eights needs {MIN_PLAYERS} to {MAX_PLAYERS} players, not {0}")]
    PlayerCount(usize),
}

/// Why an action was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// The hand is over; deal the next one.
    #[error("the hand is over")]
    HandOver,
    /// There is no card at that position in the hand.
    #[error("there is no such card in the hand")]
    NoCard,
    /// The card matches neither the suit to follow nor the top card's rank.
    #[error("that card does not match the suit or the rank")]
    NoMatch,
    /// An eight needs a suit for the next player to follow.
    #[error("name a suit for your eight")]
    NeedSuit,
    /// Drawing and passing are only allowed when no card can be played.
    #[error("you have a card you can play")]
    CanPlay,
    /// The stock is empty, so the only choice when stuck is to pass.
    #[error("the stock is empty")]
    StockEmpty,
    /// Passing is only allowed when the stock is empty.
    #[error("draw from the stock instead of passing")]
    StockNotEmpty,
}

/// A game of Crazy Eights: a series of hands with running scores.
#[derive(Debug, Serialize, Deserialize)]
pub struct CrazyEights {
    hands: Vec<Vec<Card>>,
    stock: Vec<Card>,
    /// Played cards, the top card last.
    discard: Vec<Card>,
    /// The suit to follow: the top card's suit, or the suit named with an eight.
    suit: Suit,
    current: usize,
    /// Passes in a row; when everyone has passed, the hand is blocked.
    passes: usize,
    scores: Vec<u32>,
    hand_number: usize,
    hand_over: bool,
    events: Vec<Event>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl CrazyEights {
    /// Start a game and deal the first hand: 7 cards each for two players, 5 for three or four.
    ///
    /// # Arguments
    ///
    /// * `seed` - Selects every shuffle of the game.
    /// * `players` - Seats at the table, 2 to 4; seat 0 is you.
    ///
    /// # Errors
    ///
    /// Returns [`SetupError::PlayerCount`] for fewer than 2 or more than 4 players.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::crazy_eights::CrazyEights;
    ///
    /// let game = CrazyEights::new(1, 2)?;
    /// assert_eq!(game.hand(0).len(), 7);
    /// assert_eq!(game.stock_len(), 52 - 2 * 7 - 1);
    /// # Ok::<(), gameforge_core::crazy_eights::SetupError>(())
    /// ```
    pub fn new(seed: u64, players: usize) -> Result<Self, SetupError> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&players) {
            return Err(SetupError::PlayerCount(players));
        }
        let mut game = Self {
            hands: vec![Vec::new(); players],
            stock: Vec::new(),
            discard: Vec::new(),
            suit: Suit::Clubs,
            current: 0,
            passes: 0,
            scores: vec![0; players],
            hand_number: 0,
            hand_over: false,
            events: Vec::new(),
            rng: StdRng::seed_from_u64(seed),
        };
        game.deal();
        Ok(game)
    }

    /// Deal the next hand, keeping the scores. The first turn moves one seat to the left each
    /// hand.
    pub fn next_hand(&mut self) {
        self.hand_number += 1;
        self.deal();
    }

    fn deal(&mut self) {
        let players = self.players();
        let mut deck = Deck::standard();
        deck.shuffle(&mut self.rng);
        let hand_size = if players == 2 { 7 } else { 5 };
        for hand in &mut self.hands {
            *hand = deck.deal(hand_size);
            sort_hand(hand);
        }
        let mut stock = deck.deal(deck.len());
        // An eight may not start the pile: bury it at the bottom of the stock and turn again.
        while stock.last().is_some_and(|card| card.rank() == Rank::Eight) {
            stock.rotate_right(1);
        }
        let start = stock.pop();
        self.discard = start.into_iter().collect();
        self.suit = start.map_or(Suit::Clubs, Card::suit);
        self.stock = stock;
        self.current = self.hand_number % players;
        self.passes = 0;
        self.hand_over = false;
        self.events.clear();
    }

    /// Number of seats at the table.
    #[must_use]
    pub fn players(&self) -> usize {
        self.hands.len()
    }

    /// The cards in `seat`'s hand, sorted by suit then rank.
    ///
    /// # Panics
    ///
    /// Panics if `seat` is not at the table.
    #[must_use]
    pub fn hand(&self, seat: usize) -> &[Card] {
        &self.hands[seat]
    }

    /// The top card of the discard pile.
    #[must_use]
    pub fn top(&self) -> Option<Card> {
        self.discard.last().copied()
    }

    /// The suit the next card must follow, unless it matches the top card's rank or is an
    /// eight.
    #[must_use]
    pub const fn suit(&self) -> Suit {
        self.suit
    }

    /// Cards left in the stock.
    #[must_use]
    pub fn stock_len(&self) -> usize {
        self.stock.len()
    }

    /// The seat whose turn it is.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// Whether the current hand has ended.
    #[must_use]
    pub const fn is_hand_over(&self) -> bool {
        self.hand_over
    }

    /// Each seat's total score over the hands played so far.
    #[must_use]
    pub fn scores(&self) -> &[u32] {
        &self.scores
    }

    /// Everything that has happened this hand, oldest first.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Whether `card` may be played on the current top card.
    #[must_use]
    pub fn can_play(&self, card: Card) -> bool {
        card.rank() == Rank::Eight
            || card.suit() == self.suit
            || self.top().is_some_and(|top| top.rank() == card.rank())
    }

    /// Whether the current player holds any card that can be played.
    #[must_use]
    pub fn has_play(&self) -> bool {
        self.hands[self.current]
            .iter()
            .any(|&card| self.can_play(card))
    }

    /// Carry out `action` for the current player.
    ///
    /// Playing passes the turn on; drawing keeps it, so a stuck player draws until a card can
    /// be played or the stock runs out, then passes.
    ///
    /// # Errors
    ///
    /// Returns a [`PlayError`] explaining why the action is not allowed right now.
    pub fn act(&mut self, action: Action) -> Result<(), PlayError> {
        if self.hand_over {
            return Err(PlayError::HandOver);
        }
        match action {
            Action::Play { index, named } => self.play(index, named),
            Action::Draw => self.draw(),
            Action::Pass => self.pass(),
        }
    }

    fn play(&mut self, index: usize, named: Option<Suit>) -> Result<(), PlayError> {
        let player = self.current;
        let card = *self.hands[player].get(index).ok_or(PlayError::NoCard)?;
        if !self.can_play(card) {
            return Err(PlayError::NoMatch);
        }
        let named = if card.rank() == Rank::Eight {
            Some(named.ok_or(PlayError::NeedSuit)?)
        } else {
            None
        };
        self.hands[player].remove(index);
        self.discard.push(card);
        self.suit = named.unwrap_or(card.suit());
        self.passes = 0;
        self.events.push(Event::Played {
            player,
            card,
            named,
        });
        if self.hands[player].is_empty() {
            self.end_hand(player, false);
        } else {
            self.current = (player + 1) % self.players();
        }
        Ok(())
    }

    fn draw(&mut self) -> Result<(), PlayError> {
        if self.has_play() {
            return Err(PlayError::CanPlay);
        }
        let card = self.stock.pop().ok_or(PlayError::StockEmpty)?;
        let player = self.current;
        self.hands[player].push(card);
        sort_hand(&mut self.hands[player]);
        self.events.push(Event::Drew { player, card });
        Ok(())
    }

    fn pass(&mut self) -> Result<(), PlayError> {
        if self.has_play() {
            return Err(PlayError::CanPlay);
        }
        if !self.stock.is_empty() {
            return Err(PlayError::StockNotEmpty);
        }
        let player = self.current;
        self.events.push(Event::Passed { player });
        self.passes += 1;
        if self.passes == self.players() {
            // Nobody can play: the hand with the fewest points wins it.
            let winner = (0..self.players())
                .min_by_key(|&seat| hand_points(&self.hands[seat]))
                .unwrap_or(player);
            self.end_hand(winner, true);
        } else {
            self.current = (player + 1) % self.players();
        }
        Ok(())
    }

    fn end_hand(&mut self, winner: usize, blocked: bool) {
        let points = (0..self.players())
            .filter(|&seat| seat != winner)
            .map(|seat| hand_points(&self.hands[seat]))
            .sum();
        self.scores[winner] += points;
        self.hand_over = true;
        self.events.push(Event::HandWon {
            winner,
            points,
            blocked,
        });
    }

    /// The computer's action for the current seat.
    ///
    /// It plays a matching card before an eight, choosing the card whose suit it holds most of
    /// (so it can keep following that suit), and among those the highest-scoring one to shed
    /// points. An eight names the suit it holds most of. With nothing to play it draws, or
    /// passes once the stock is empty.
    #[must_use]
    pub fn computer_action(&self) -> Action {
        let hand = &self.hands[self.current];
        let suit_count = |suit: Suit| {
            hand.iter()
                .filter(|card| card.suit() == suit && card.rank() != Rank::Eight)
                .count()
        };
        let plain = hand
            .iter()
            .enumerate()
            .filter(|&(_, &card)| card.rank() != Rank::Eight && self.can_play(card))
            .max_by_key(|&(_, &card)| (suit_count(card.suit()), card_points(card)));
        if let Some((index, _)) = plain {
            return Action::Play { index, named: None };
        }
        if let Some(index) = hand.iter().position(|card| card.rank() == Rank::Eight) {
            let named = Suit::ALL.into_iter().max_by_key(|&suit| suit_count(suit));
            return Action::Play { index, named };
        }
        if self.stock.is_empty() {
            Action::Pass
        } else {
            Action::Draw
        }
    }
}

/// Points a card counts against a hand left holding it.
#[must_use]
pub const fn card_points(card: Card) -> u32 {
    match card.rank() {
        Rank::Eight => 50,
        Rank::Jack | Rank::Queen | Rank::King => 10,
        rank => rank.value() as u32,
    }
}

/// Points a hand counts against its holder.
fn hand_points(hand: &[Card]) -> u32 {
    hand.iter().map(|&card| card_points(card)).sum()
}

/// Sort a hand by suit, then rank, so playable cards are easy to spot.
fn sort_hand(hand: &mut [Card]) {
    hand.sort_by_key(|card| (card.suit() as u8, card.rank().value()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// A two-player hand with hand-built cards; `top` starts the discard pile.
    fn with_hands(hands: Vec<Vec<Card>>, stock: Vec<Card>, top: Card) -> CrazyEights {
        let mut game = CrazyEights::new(0, hands.len()).expect("valid");
        game.hands = hands;
        game.stock = stock;
        game.discard = vec![top];
        game.suit = top.suit();
        game.current = 0;
        game
    }

    #[test]
    fn deal_sizes_and_player_counts() {
        let two = CrazyEights::new(1, 2).expect("two");
        let four = CrazyEights::new(1, 4).expect("four");

        assert_eq!(two.hand(1).len(), 7);
        assert_eq!(four.hand(3).len(), 5);
        assert_eq!(four.stock_len(), 52 - 20 - 1);
        assert_ne!(two.top().map(Card::rank), Some(Rank::Eight));
        assert_eq!(
            CrazyEights::new(1, 5).map(|_| ()),
            Err(SetupError::PlayerCount(5))
        );
    }

    #[test]
    fn cards_must_match_suit_or_rank() {
        let mut game = with_hands(
            vec![
                vec![
                    card(Rank::Four, Suit::Clubs),
                    card(Rank::Nine, Suit::Spades),
                    card(Rank::Two, Suit::Hearts),
                ],
                vec![card(Rank::Ace, Suit::Hearts)],
            ],
            Vec::new(),
            card(Rank::Nine, Suit::Hearts),
        );

        assert_eq!(
            game.act(Action::Play {
                index: 0,
                named: None
            }),
            Err(PlayError::NoMatch)
        );
        game.act(Action::Play {
            index: 1,
            named: None,
        })
        .expect("same rank");

        assert_eq!(game.suit(), Suit::Spades);
        assert_eq!(game.current(), 1);
    }

    #[test]
    fn an_eight_is_wild_and_names_the_suit() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Eight, Suit::Clubs), card(Rank::Two, Suit::Clubs)],
                vec![card(Rank::Ace, Suit::Hearts)],
            ],
            Vec::new(),
            card(Rank::King, Suit::Hearts),
        );

        assert_eq!(
            game.act(Action::Play {
                index: 1,
                named: None
            }),
            Err(PlayError::NoMatch)
        );
        assert_eq!(
            game.act(Action::Play {
                index: 0,
                named: None
            }),
            Err(PlayError::NeedSuit)
        );
        game.act(Action::Play {
            index: 0,
            named: Some(Suit::Diamonds),
        })
        .expect("eight");

        assert_eq!(game.suit(), Suit::Diamonds);
        assert!(!game.can_play(card(Rank::Ace, Suit::Hearts)));
    }

    #[test]
    fn drawing_is_only_for_stuck_players_and_keeps_the_turn() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Two, Suit::Clubs)],
                vec![card(Rank::Ace, Suit::Hearts)],
            ],
            vec![
                card(Rank::Five, Suit::Hearts),
                card(Rank::Six, Suit::Spades),
            ],
            card(Rank::King, Suit::Hearts),
        );

        game.act(Action::Draw).expect("stuck, so draw");
        // The six of spades does not fit either, so the player keeps drawing.
        game.act(Action::Draw).expect("still stuck");

        assert_eq!(game.current(), 0);
        assert_eq!(
            game.act(Action::Draw),
            Err(PlayError::CanPlay),
            "the five of hearts fits"
        );
    }

    #[test]
    fn passing_needs_an_empty_stock_and_a_full_round_of_passes_blocks_the_hand() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Two, Suit::Clubs)],
                vec![card(Rank::King, Suit::Spades)],
            ],
            vec![card(Rank::Five, Suit::Clubs)],
            card(Rank::Ace, Suit::Hearts),
        );

        assert_eq!(game.act(Action::Pass), Err(PlayError::StockNotEmpty));
        game.stock.clear();
        game.act(Action::Pass).expect("pass");
        game.act(Action::Pass).expect("pass");

        assert!(game.is_hand_over());
        assert_eq!(game.scores(), [10, 0], "the 2 beats the King, scoring 10");
        assert_eq!(game.act(Action::Pass), Err(PlayError::HandOver));
    }

    #[test]
    fn going_out_scores_the_other_hands() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Three, Suit::Hearts)],
                vec![
                    card(Rank::Eight, Suit::Clubs),
                    card(Rank::Queen, Suit::Spades),
                    card(Rank::Ace, Suit::Clubs),
                    card(Rank::Seven, Suit::Clubs),
                ],
            ],
            Vec::new(),
            card(Rank::King, Suit::Hearts),
        );

        game.act(Action::Play {
            index: 0,
            named: None,
        })
        .expect("last card");

        assert!(game.is_hand_over());
        assert_eq!(game.scores(), [50 + 10 + 1 + 7, 0]);
        game.next_hand();
        assert!(!game.is_hand_over());
        assert_eq!(
            game.current(),
            1,
            "the next hand starts one seat to the left"
        );
        assert_eq!(game.scores(), [68, 0]);
    }

    #[test]
    fn the_computer_follows_suit_before_spending_an_eight() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Two, Suit::Clubs)],
                vec![
                    card(Rank::Eight, Suit::Spades),
                    card(Rank::Four, Suit::Hearts),
                    card(Rank::Jack, Suit::Diamonds),
                    card(Rank::Jack, Suit::Clubs),
                    card(Rank::Three, Suit::Clubs),
                ],
            ],
            Vec::new(),
            card(Rank::Jack, Suit::Hearts),
        );
        game.current = 1;
        sort_hand(&mut game.hands[1]);

        let Action::Play { index, named: None } = game.computer_action() else {
            panic!("expected a plain card");
        };

        // The Jack of clubs matches by rank and clubs is the suit it holds most of.
        assert_eq!(game.hand(1)[index], card(Rank::Jack, Suit::Clubs));
    }

    #[test]
    fn the_computer_names_its_longest_suit_with_an_eight() {
        let mut game = with_hands(
            vec![
                vec![card(Rank::Two, Suit::Clubs)],
                vec![
                    card(Rank::Eight, Suit::Spades),
                    card(Rank::Four, Suit::Diamonds),
                    card(Rank::Six, Suit::Diamonds),
                ],
            ],
            Vec::new(),
            card(Rank::King, Suit::Hearts),
        );
        game.current = 1;

        assert_eq!(
            game.computer_action(),
            Action::Play {
                index: 0,
                named: Some(Suit::Diamonds)
            }
        );
    }

    #[test]
    fn computer_games_always_end_their_hands() {
        for seed in 0..100 {
            let players = MIN_PLAYERS + usize::try_from(seed % 3).unwrap_or_default();
            let mut game = CrazyEights::new(seed, players).expect("valid");
            let mut actions = 0;
            while !game.is_hand_over() {
                game.act(game.computer_action())
                    .expect("computer actions are legal");
                actions += 1;
                assert!(actions < 1000, "seed {seed} does not finish");
            }

            assert!(matches!(game.events().last(), Some(Event::HandWon { .. })));
        }
    }
}
