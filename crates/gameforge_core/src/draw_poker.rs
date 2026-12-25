//! Five-Card Draw rules for 2 to 6 players: antes, a betting round, one draw of up to three
//! cards, a second betting round and a showdown, hand after hand.
//!
//! Seat 0 is the person at the screen; the others are computer players.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::betting::{Action, Event};
use crate::cards::{Card, Deck};
use crate::poker::{EvaluateError, HandCategory, HandValue, Spot, equity, evaluate};
use crate::poker_table::{PlayError, PokerAction, PokerTable};
use crate::table::{HIDDEN, Seated, turned_slice};

/// Fewest seats at the table.
pub const MIN_PLAYERS: usize = 2;

/// Most seats at the table.
pub const MAX_PLAYERS: usize = 6;

/// Chips every seat starts with.
pub const STARTING_STACK: u32 = 1000;

/// Chips every seat puts in before the deal.
pub const ANTE: u32 = 5;

/// The smallest bet and raise.
pub const MIN_BET: u32 = 10;

/// Most cards one seat may swap in the draw.
pub const MAX_DISCARDS: usize = 3;

/// Cards in a hand.
pub const HAND_SIZE: usize = 5;

/// Deals a computer simulates before betting.
const COMPUTER_SAMPLES: u32 = 2000;

/// Where the hand is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Round {
    /// Betting on the cards as dealt.
    FirstBet,
    /// Each seat in turn swaps up to three cards.
    Draw,
    /// Betting after the draw.
    SecondBet,
    /// The pots are paid; the next hand is waiting.
    HandOver,
}

/// The table could not be set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SetupError {
    /// Five-Card Draw here seats 2 to 6.
    #[error("Five-Card Draw needs {MIN_PLAYERS} to {MAX_PLAYERS} players, not {0}")]
    PlayerCount(usize),
}

/// A game of Five-Card Draw.
#[derive(Debug, Serialize, Deserialize)]
pub struct DrawPoker {
    table: PokerTable,
    hands: Vec<[Card; HAND_SIZE]>,
    /// Whether each seat has had its draw this hand.
    drawn: Vec<bool>,
    deck: Deck,
    round: Round,
}

impl DrawPoker {
    /// Seat `players` players with [`STARTING_STACK`] chips each and deal the first hand.
    ///
    /// # Arguments
    ///
    /// * `seed` - Seed for shuffling and the computer players' choices.
    /// * `players` - Seats, you included.
    ///
    /// # Errors
    ///
    /// Returns [`SetupError::PlayerCount`] unless `players` is 2 to 6.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::draw_poker::{ANTE, DrawPoker, Round};
    ///
    /// let game = DrawPoker::new(1, 4)?;
    /// assert_eq!(game.round(), Round::FirstBet);
    /// assert_eq!(game.table().pot(), 4 * ANTE);
    /// # Ok::<(), gameforge_core::draw_poker::SetupError>(())
    /// ```
    pub fn new(seed: u64, players: usize) -> Result<Self, SetupError> {
        if !(MIN_PLAYERS..=MAX_PLAYERS).contains(&players) {
            return Err(SetupError::PlayerCount(players));
        }
        let mut game = Self {
            table: PokerTable::new(players, STARTING_STACK, MIN_BET, seed),
            hands: Vec::with_capacity(players),
            drawn: vec![false; players],
            deck: Deck::standard(),
            round: Round::HandOver,
        };
        game.deal();
        Ok(game)
    }

    /// Take the antes, deal five cards to every seat and start the first betting round.
    fn deal(&mut self) {
        self.deck = self.table.begin_hand();
        // Seats sitting out get cards too, but never show or use them. Six hands of five
        // plus three swaps each use at most 48 cards, so the deck never runs out.
        self.hands.clear();
        for _ in 0..self.table.players() {
            let cards = self.deck.deal(HAND_SIZE);
            self.hands.push(std::array::from_fn(|index| cards[index]));
        }
        let seats: Vec<usize> = self.table.betting().in_hand().collect();
        for seat in seats {
            self.table.betting_mut().force(seat, ANTE, false);
        }
        self.table.log(Event::Antes(ANTE));
        self.round = Round::FirstBet;
        let first = self.table.first_after_button();
        self.table.betting_mut().start_round(first, false);
        self.advance();
    }

    /// Move through the hand for as long as nobody is due to bet or draw.
    fn advance(&mut self) {
        loop {
            let in_hand = self.table.betting().in_hand().count();
            match self.round {
                Round::FirstBet | Round::SecondBet if self.table.current().is_some() => return,
                Round::HandOver => return,
                _ if in_hand < 2 => self.finish(),
                Round::FirstBet => {
                    self.round = Round::Draw;
                    self.drawn.fill(false);
                }
                Round::Draw if self.drawer().is_some() => return,
                Round::Draw => {
                    self.round = Round::SecondBet;
                    let first = self.table.first_after_button();
                    self.table.betting_mut().start_round(first, false);
                }
                Round::SecondBet => self.finish(),
            }
        }
    }

    fn finish(&mut self) {
        self.table
            .finish(|seat| evaluate(&self.hands[seat]).expect("a hand holds five cards"));
        self.round = Round::HandOver;
    }

    /// Bet, call, check or fold for the seat due to bet.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::Bet`] when the action breaks a betting rule or nobody is due.
    pub fn act(&mut self, action: Action) -> Result<(), PlayError> {
        self.table.act(action)?;
        self.advance();
        Ok(())
    }

    /// The seat due to draw, starting after the dealer, or `None` outside the draw.
    #[must_use]
    pub fn drawer(&self) -> Option<usize> {
        if self.round != Round::Draw {
            return None;
        }
        let players = self.table.players();
        let first = self.table.first_after_button();
        (0..players)
            .map(|offset| (first + offset) % players)
            .find(|&seat| !self.drawn[seat] && !self.table.betting().has_folded(seat))
    }

    /// Swap the cards at `discards` (positions 0 to 4 in the hand) for the seat due to draw.
    ///
    /// # Arguments
    ///
    /// * `discards` - Up to three different positions; empty stands pat.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] outside the draw and [`PlayError::BadDiscard`] for
    /// more than three, repeated or out-of-range positions.
    pub fn draw(&mut self, discards: &[usize]) -> Result<(), PlayError> {
        let seat = self.drawer().ok_or(PlayError::WrongPhase)?;
        let mut seen = [false; HAND_SIZE];
        for &position in discards {
            if position >= HAND_SIZE || seen[position] {
                return Err(PlayError::BadDiscard);
            }
            seen[position] = true;
        }
        if discards.len() > MAX_DISCARDS {
            return Err(PlayError::BadDiscard);
        }
        // Six hands and three swaps each fit in one deck, so every discard is replaced.
        for (&position, card) in discards.iter().zip(self.deck.deal(discards.len())) {
            self.hands[seat][position] = card;
        }
        self.drawn[seat] = true;
        self.table.log(Event::Drew {
            seat,
            count: discards.len(),
        });
        self.advance();
        Ok(())
    }

    /// The cards the computer due to draw would swap.
    ///
    /// It stands pat on a straight or better, keeps pairs and trips, draws to four-card
    /// flushes and open-ended straights, and otherwise keeps its two highest cards.
    ///
    /// # Returns
    ///
    /// Positions in the hand, or `None` when nobody is due to draw.
    #[must_use]
    pub fn computer_discards(&self) -> Option<Vec<usize>> {
        self.drawer().map(|seat| choose_discards(&self.hands[seat]))
    }

    /// What the computer due to bet would do, judged only from its own cards.
    ///
    /// # Returns
    ///
    /// `None` when nobody is due to bet.
    pub fn computer_action(&mut self) -> Option<Action> {
        let seat = self.table.current()?;
        let spot = Spot {
            hole: &self.hands[seat],
            board: &[],
            board_size: 0,
            opponents: self
                .table
                .betting()
                .in_hand()
                .filter(|&other| other != seat)
                .count(),
        };
        self.table
            .computer_action(|seed| equity(spot, COMPUTER_SAMPLES, seed).unwrap_or(0.5))
    }

    /// Start the next hand once this one is over.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::HandNotOver`] during a hand and [`PlayError::GameOver`] when the
    /// game has ended.
    pub fn next_hand(&mut self) -> Result<(), PlayError> {
        self.table.ready_for_next_hand()?;
        self.deal();
        Ok(())
    }

    /// Chips, the button, the showdown and the commentary.
    #[must_use]
    pub const fn table(&self) -> &PokerTable {
        &self.table
    }

    /// `seat`'s five cards. Show a computer's cards only when the table has them shown.
    #[must_use]
    pub fn hand(&self, seat: usize) -> &[Card; HAND_SIZE] {
        &self.hands[seat]
    }

    /// The value of `seat`'s hand as it stands.
    ///
    /// # Errors
    ///
    /// Never in practice: a hand always holds five cards.
    pub fn value(&self, seat: usize) -> Result<HandValue, EvaluateError> {
        evaluate(&self.hands[seat])
    }

    /// Where the hand is.
    #[must_use]
    pub const fn round(&self) -> Round {
        self.round
    }
}

impl Seated for DrawPoker {
    type Action = PokerAction;
    type Refusal = PlayError;

    fn view(&self, seat: usize) -> Self {
        let table = self.table.view(seat);
        // A seat's cards show only to its player, or once turned over at the showdown.
        let hands = turned_slice(&self.hands, seat)
            .into_iter()
            .enumerate()
            .map(|(other, hand)| {
                if other == 0 || table.shown(other).is_some() {
                    hand
                } else {
                    [HIDDEN; HAND_SIZE]
                }
            })
            .collect();
        Self {
            table,
            hands,
            drawn: turned_slice(&self.drawn, seat),
            deck: Deck::default(),
            round: self.round,
        }
    }

    fn act(&mut self, seat: usize, action: PokerAction) -> Result<(), PlayError> {
        match action {
            PokerAction::Bet(bet) if self.table.current() == Some(seat) => Self::act(self, bet),
            PokerAction::Draw(discards) if self.drawer() == Some(seat) => self.draw(&discards),
            PokerAction::Bet(_) | PokerAction::Draw(_) => Err(PlayError::NotYourTurn),
        }
    }
}

/// The positions a sensible player swaps from `hand`.
fn choose_discards(hand: &[Card; HAND_SIZE]) -> Vec<usize> {
    let Ok(value) = evaluate(hand) else {
        return Vec::new();
    };
    let mut rank_counts = [0_u8; 15];
    let mut suit_counts = [0_u8; 4];
    for card in hand {
        rank_counts[usize::from(card.rank().high_value())] += 1;
        suit_counts[card.suit() as usize] += 1;
    }
    let positions = |keep: &dyn Fn(&Card) -> bool| -> Vec<usize> {
        (0..HAND_SIZE)
            .filter(|&index| !keep(&hand[index]))
            .collect()
    };
    match value.category() {
        HandCategory::Straight
        | HandCategory::Flush
        | HandCategory::FullHouse
        | HandCategory::FourOfAKind
        | HandCategory::StraightFlush => Vec::new(),
        // Keep the matched ranks and swap the odd cards.
        HandCategory::OnePair | HandCategory::TwoPair | HandCategory::ThreeOfAKind => {
            positions(&|card| rank_counts[usize::from(card.rank().high_value())] > 1)
        }
        HandCategory::HighCard => {
            if let Some(suit) = suit_counts.iter().position(|&count| count == 4) {
                return positions(&|card| card.suit() as usize == suit);
            }
            // Four ranks in a row with room at both ends (not A-2-3-4 or J-Q-K-A).
            if let Some(low) = (3..=10_u8)
                .find(|&low| (low..low + 4).all(|rank| rank_counts[usize::from(rank)] == 1))
            {
                return positions(&|card| (low..low + 4).contains(&card.rank().high_value()));
            }
            // Keep the two highest cards and swap the three lowest.
            let mut order: Vec<usize> = (0..HAND_SIZE).collect();
            order.sort_unstable_by_key(|&index| hand[index].rank().high_value());
            order.truncate(MAX_DISCARDS);
            order.sort_unstable();
            order
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{Rank, Suit};

    #[test]
    fn a_view_hides_other_hands_and_the_deck_and_turns_the_table() -> Result<(), SetupError> {
        let game = DrawPoker::new(3, 4)?;

        let view = game.view(2);

        assert_eq!(view.hand(0), game.hand(2));
        assert_eq!(view.hand(1), &[HIDDEN; HAND_SIZE]);
        assert_eq!(view.deck, Deck::default());
        assert_eq!(
            view.table().dealer(),
            crate::table::turned_seat(game.table().dealer(), 2, 4)
        );
        assert_eq!(
            view.table().betting().stack(0),
            game.table().betting().stack(2)
        );
        Ok(())
    }

    #[test]
    fn only_the_seat_due_may_bet_or_draw() -> Result<(), SetupError> {
        let mut game = DrawPoker::new(3, 3)?;
        let due = game.table().current().expect("someone bets first");
        let other = (due + 1) % 3;

        assert_eq!(
            Seated::act(&mut game, other, PokerAction::Bet(Action::Fold)),
            Err(PlayError::NotYourTurn)
        );
        assert_eq!(
            Seated::act(&mut game, due, PokerAction::Draw(Vec::new())),
            Err(PlayError::NotYourTurn)
        );
        assert_eq!(
            Seated::act(&mut game, due, PokerAction::Bet(Action::Fold)),
            Ok(())
        );
        Ok(())
    }

    #[test]
    fn shown_hands_appear_in_every_view() -> Result<(), SetupError> {
        let mut game = DrawPoker::new(5, 2)?;
        while game.round() != Round::HandOver {
            if let Some(discards) = game.computer_discards() {
                game.draw(&discards).expect("legal draw");
            } else {
                let options = game.table().options().expect("someone is due");
                let action = if options.to_call == 0 {
                    Action::Check
                } else {
                    Action::Call
                };
                DrawPoker::act(&mut game, action).expect("legal bet");
            }
        }

        let view = game.view(1);

        assert!(view.table().shown(1).is_some());
        assert_eq!(view.hand(1), game.hand(0));
        Ok(())
    }

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// Check when possible, otherwise call.
    fn passive(game: &DrawPoker) -> Action {
        match game.table().options() {
            Some(options) if options.to_call > 0 => Action::Call,
            _ => Action::Check,
        }
    }

    #[test]
    fn seats_must_be_two_to_six() {
        assert_eq!(DrawPoker::new(0, 1).err(), Some(SetupError::PlayerCount(1)));
        assert_eq!(DrawPoker::new(0, 7).err(), Some(SetupError::PlayerCount(7)));
    }

    #[test]
    fn a_hand_runs_bet_draw_bet_showdown() {
        let mut game = DrawPoker::new(3, 3).expect("valid");
        assert_eq!(
            game.table().current(),
            Some(1),
            "the seat after the dealer bets first"
        );

        for _ in 0..3 {
            game.act(passive(&game)).expect("check");
        }
        assert_eq!(game.round(), Round::Draw);
        assert_eq!(game.drawer(), Some(1));
        let before = *game.hand(1);
        game.draw(&[0, 4]).expect("swap two");
        assert_eq!(game.hand(1)[1..4], before[1..4]);
        game.draw(&[]).expect("stand pat");
        game.draw(&[1, 2, 3]).expect("swap three");
        assert_eq!(game.round(), Round::SecondBet);
        for _ in 0..3 {
            game.act(passive(&game)).expect("check");
        }

        assert_eq!(game.round(), Round::HandOver);
        assert!((0..3).all(|seat| game.table().shown(seat).is_some()));
        let total: u32 = (0..3).map(|seat| game.table().betting().stack(seat)).sum();
        assert_eq!(total, 3 * STARTING_STACK);
        assert!(matches!(
            game.table().events()[..4],
            [Event::Antes(ANTE), Event::Acted { .. }, ..]
        ));
    }

    #[test]
    fn bad_draws_are_refused() {
        let mut game = DrawPoker::new(3, 2).expect("valid");
        assert_eq!(game.draw(&[0]), Err(PlayError::WrongPhase));
        game.act(Action::Check).expect("check");
        game.act(Action::Check).expect("check");

        assert_eq!(game.draw(&[0, 1, 2, 3]), Err(PlayError::BadDiscard));
        assert_eq!(game.draw(&[1, 1]), Err(PlayError::BadDiscard));
        assert_eq!(game.draw(&[5]), Err(PlayError::BadDiscard));
        assert_eq!(game.drawer(), Some(1));
    }

    #[test]
    fn folding_out_ends_the_hand_before_the_draw() {
        let mut game = DrawPoker::new(3, 2).expect("valid");

        game.act(Action::RaiseTo(20)).expect("bet");
        game.act(Action::Fold).expect("fold");

        assert_eq!(game.round(), Round::HandOver);
        assert_eq!(game.table().betting().stack(1), STARTING_STACK + ANTE);
        game.next_hand().expect("next hand");
        assert_eq!(game.table().dealer(), 1);
    }

    #[test]
    fn computers_discard_sensibly() {
        use Rank::{Ace, Eight, Five, Jack, King, Nine, Seven, Six, Ten, Three, Two};
        use Suit::{Clubs, Diamonds, Hearts, Spades};
        let pair = [
            card(Nine, Clubs),
            card(Two, Hearts),
            card(Nine, Spades),
            card(King, Diamonds),
            card(Five, Clubs),
        ];
        let flush_draw = [
            card(Two, Hearts),
            card(Nine, Hearts),
            card(King, Clubs),
            card(Five, Hearts),
            card(Jack, Hearts),
        ];
        let straight_draw = [
            card(Six, Clubs),
            card(Seven, Hearts),
            card(King, Spades),
            card(Eight, Diamonds),
            card(Nine, Clubs),
        ];
        let nothing = [
            card(Two, Clubs),
            card(Ace, Hearts),
            card(Seven, Spades),
            card(Ten, Diamonds),
            card(Three, Clubs),
        ];
        let straight = [
            card(Six, Clubs),
            card(Seven, Hearts),
            card(Ten, Spades),
            card(Eight, Diamonds),
            card(Nine, Clubs),
        ];

        assert_eq!(choose_discards(&pair), [1, 3, 4]);
        assert_eq!(choose_discards(&flush_draw), [2]);
        assert_eq!(choose_discards(&straight_draw), [2]);
        assert_eq!(choose_discards(&nothing), [0, 2, 4]);
        assert_eq!(choose_discards(&straight), [] as [usize; 0]);
    }

    #[test]
    fn computers_play_whole_games_without_losing_chips() {
        for seed in 0..4 {
            let mut game = DrawPoker::new(seed, 5).expect("valid");
            for _ in 0..30 {
                while game.round() != Round::HandOver {
                    if let Some(discards) = game.computer_discards() {
                        game.draw(&discards).expect("computers draw legally");
                    } else if let Some(action) = game.computer_action() {
                        game.act(action).expect("computers bet legally");
                    }
                }
                let total: u32 = (0..5).map(|seat| game.table().betting().stack(seat)).sum();
                assert_eq!(total, 5 * STARTING_STACK);
                if game.next_hand().is_err() {
                    break;
                }
            }
        }
    }
}
