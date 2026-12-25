//! Hearts rules for four players: passing, following suit, breaking hearts, the queen of
//! spades, shooting the moon, and a game to 100 points.
//!
//! Seat 0 is the person at the screen; seats 1, 2 and 3 are computer players sitting to the
//! left, across and to the right. Play moves to the left (seat numbers go up).

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank, Suit};
use crate::table::{Seated, hidden, turned, turned_seat};
use crate::tricks::{PLAYERS, sort_by_suits, winner};

/// Cards passed before each hand, except on hold hands.
pub const PASS_SIZE: usize = 3;

/// The game ends after the hand in which someone reaches this score.
pub const GAME_OVER_AT: u32 = 100;

/// Penalty points in one hand: 13 hearts plus 13 for the queen of spades.
const HAND_POINTS: u32 = 26;

const TWO_OF_CLUBS: Card = Card::new(Rank::Two, Suit::Clubs);
const QUEEN_OF_SPADES: Card = Card::new(Rank::Queen, Suit::Spades);

/// Where the cards go before a hand, in a cycle of four.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pass {
    /// To the player on your left (seat + 1).
    Left,
    /// To the player on your right (seat + 3).
    Right,
    /// To the player across (seat + 2).
    Across,
    /// Nobody passes this hand.
    Hold,
}

impl Pass {
    /// The seats a card passed in this direction moves forward by, or `None` on a hold hand.
    #[must_use]
    pub const fn offset(self) -> Option<usize> {
        match self {
            Self::Left => Some(1),
            Self::Across => Some(2),
            Self::Right => Some(3),
            Self::Hold => None,
        }
    }

    /// Display name, such as "left".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Across => "across",
            Self::Hold => "no pass",
        }
    }
}

/// Where the game is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// Waiting for you to choose three cards to pass.
    Passing,
    /// Tricks are being played.
    Playing,
    /// The hand is scored; the next one is waiting.
    HandOver,
    /// Someone reached 100; the lowest score has won.
    GameOver,
}

/// A finished trick, kept so the table can show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trick {
    /// Each card with the seat that played it, in playing order.
    pub cards: [(usize, Card); PLAYERS],
    /// The seat that took the trick.
    pub winner: usize,
    /// Penalty points in the trick.
    pub points: u32,
}

/// Why an action was refused. The game state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// The action does not belong to the current phase.
    #[error("that is not possible right now")]
    WrongPhase,
    /// The card is not in the hand.
    #[error("you do not hold that card")]
    NotHeld,
    /// Pass three different cards.
    #[error("pass three different cards")]
    BadPass,
    /// The card breaks a rule; see [`Hearts::is_legal`].
    #[error("{0}")]
    Illegal(&'static str),
    /// Another player is to play.
    #[error("it is not your turn")]
    NotYourTurn,
}

/// A choice one player makes, sent from their computer to the host's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Pass these three cards.
    Pass([Card; PASS_SIZE]),
    /// Play this card to the trick.
    Play(Card),
}

/// A game of Hearts: hands are played until someone reaches 100 points.
#[derive(Debug, Serialize, Deserialize)]
pub struct Hearts {
    hands: [Vec<Card>; PLAYERS],
    /// The cards each seat has chosen to pass this hand, until all four have chosen.
    #[serde(default)]
    passes: [Option<[Card; PASS_SIZE]>; PLAYERS],
    /// Cards in the trick so far, with the seats that played them.
    trick: Vec<(usize, Card)>,
    current: usize,
    /// Whether a heart has been played this hand.
    broken: bool,
    tricks_played: usize,
    /// Penalty points taken this hand.
    hand_points: [u32; PLAYERS],
    scores: [u32; PLAYERS],
    hand_number: usize,
    phase: Phase,
    last_trick: Option<Trick>,
    /// Every card played this hand, for the computer's reasoning.
    played: Vec<Card>,
    /// Whether the last hand was a moon, and by whom.
    moon: Option<usize>,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Hearts {
    /// Start a game and deal the first hand.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::hearts::{Hearts, Pass, Phase};
    ///
    /// let game = Hearts::new(1);
    /// assert_eq!(game.hand(0).len(), 13);
    /// assert_eq!(game.pass_direction(), Pass::Left);
    /// assert_eq!(game.phase(), Phase::Passing);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            hands: Default::default(),
            passes: [None; PLAYERS],
            trick: Vec::with_capacity(PLAYERS),
            current: 0,
            broken: false,
            tricks_played: 0,
            hand_points: [0; PLAYERS],
            scores: [0; PLAYERS],
            hand_number: 0,
            phase: Phase::Passing,
            last_trick: None,
            played: Vec::with_capacity(Deck::STANDARD_SIZE),
            moon: None,
            rng: StdRng::seed_from_u64(seed),
        };
        game.deal();
        game
    }

    fn deal(&mut self) {
        let mut deck = Deck::standard();
        deck.shuffle(&mut self.rng);
        for hand in &mut self.hands {
            *hand = deck.deal(Deck::STANDARD_SIZE / PLAYERS);
            sort_hand(hand);
        }
        self.passes = [None; PLAYERS];
        self.trick.clear();
        self.broken = false;
        self.tricks_played = 0;
        self.hand_points = [0; PLAYERS];
        self.last_trick = None;
        self.played.clear();
        if self.pass_direction() == Pass::Hold {
            self.start_play();
        } else {
            self.phase = Phase::Passing;
        }
    }

    fn start_play(&mut self) {
        self.phase = Phase::Playing;
        self.current = self
            .hands
            .iter()
            .position(|hand| hand.contains(&TWO_OF_CLUBS))
            .unwrap_or(0);
    }

    /// Deal the next hand after one is scored.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] unless the last hand is over and the game is not.
    pub fn next_hand(&mut self) -> Result<(), PlayError> {
        if self.phase != Phase::HandOver {
            return Err(PlayError::WrongPhase);
        }
        self.hand_number += 1;
        self.moon = None;
        self.deal();
        Ok(())
    }

    /// The cards in `seat`'s hand, sorted by suit then rank.
    ///
    /// # Panics
    ///
    /// Panics if `seat` is 4 or more.
    #[must_use]
    pub fn hand(&self, seat: usize) -> &[Card] {
        &self.hands[seat]
    }

    /// The cards played to the current trick, with their seats.
    #[must_use]
    pub fn trick(&self) -> &[(usize, Card)] {
        &self.trick
    }

    /// The most recently completed trick this hand.
    #[must_use]
    pub const fn last_trick(&self) -> Option<&Trick> {
        self.last_trick.as_ref()
    }

    /// The seat whose turn it is.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// Where the game is.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// Where cards are passed this hand.
    #[must_use]
    pub const fn pass_direction(&self) -> Pass {
        match self.hand_number % 4 {
            0 => Pass::Left,
            1 => Pass::Right,
            2 => Pass::Across,
            _ => Pass::Hold,
        }
    }

    /// Penalty points each seat has taken this hand.
    #[must_use]
    pub const fn hand_points(&self) -> &[u32; PLAYERS] {
        &self.hand_points
    }

    /// Each seat's total score.
    #[must_use]
    pub const fn scores(&self) -> &[u32; PLAYERS] {
        &self.scores
    }

    /// The seat that shot the moon in the hand just scored, if any.
    #[must_use]
    pub const fn moon(&self) -> Option<usize> {
        self.moon
    }

    /// Whether a heart has been played this hand.
    #[must_use]
    pub const fn hearts_broken(&self) -> bool {
        self.broken
    }

    /// The seats with the lowest score; more than one means a shared win.
    #[must_use]
    pub fn leaders(&self) -> Vec<usize> {
        let best = self.scores.iter().min().copied().unwrap_or_default();
        (0..PLAYERS)
            .filter(|&seat| self.scores[seat] == best)
            .collect()
    }

    /// Pass three of your cards and let the computers pass theirs, then start the hand.
    ///
    /// # Errors
    ///
    /// As [`Self::pass_from`] for seat 0.
    pub fn pass(&mut self, cards: [Card; PASS_SIZE]) -> Result<(), PlayError> {
        self.pass_from(0, cards)?;
        for seat in 1..PLAYERS {
            if let Some(pass) = self.suggested_pass(seat) {
                self.pass_from(seat, pass)?;
            }
        }
        Ok(())
    }

    /// Choose the three cards `seat` passes. Once all four seats have chosen, the cards
    /// change hands and play starts.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::WrongPhase`] outside the passing phase or once `seat` has
    /// passed, [`PlayError::BadPass`] if the cards repeat, or [`PlayError::NotHeld`] if the
    /// seat does not hold one of them.
    pub fn pass_from(&mut self, seat: usize, cards: [Card; PASS_SIZE]) -> Result<(), PlayError> {
        let Some(offset) = self.pass_direction().offset() else {
            return Err(PlayError::WrongPhase);
        };
        if self.phase != Phase::Passing || self.has_passed(seat) {
            return Err(PlayError::WrongPhase);
        }
        if cards[0] == cards[1] || cards[0] == cards[2] || cards[1] == cards[2] {
            return Err(PlayError::BadPass);
        }
        if !cards.iter().all(|card| self.hands[seat].contains(card)) {
            return Err(PlayError::NotHeld);
        }
        self.passes[seat] = Some(cards);
        // `<[_; N]>::try_from` keeps the four passes only if none is missing.
        let Ok(passes) = <[[Card; PASS_SIZE]; PLAYERS]>::try_from(
            self.passes
                .iter()
                .map_while(|pass| *pass)
                .collect::<Vec<_>>(),
        ) else {
            return Ok(());
        };
        for (seat, pass) in passes.iter().enumerate() {
            self.hands[seat].retain(|card| !pass.contains(card));
        }
        for (seat, pass) in passes.into_iter().enumerate() {
            let receiver = (seat + offset) % PLAYERS;
            self.hands[receiver].extend(pass);
        }
        for hand in &mut self.hands {
            sort_hand(hand);
        }
        self.passes = [None; PLAYERS];
        self.start_play();
        Ok(())
    }

    /// Whether `seat` has chosen its cards to pass this hand.
    #[must_use]
    pub const fn has_passed(&self, seat: usize) -> bool {
        self.passes[seat].is_some()
    }

    /// The three cards the computer would pass from `seat`'s hand.
    ///
    /// # Returns
    ///
    /// `None` outside the passing phase or once the seat has passed.
    #[must_use]
    pub fn suggested_pass(&self, seat: usize) -> Option<[Card; PASS_SIZE]> {
        (self.phase == Phase::Passing && !self.has_passed(seat))
            .then(|| computer_pass(&self.hands[seat]))
    }

    /// Whether the current player may play `card` now, and if not, why.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::Illegal`] with the rule broken: the 2 of clubs must open, suit
    /// must be followed, no points on the first trick, and hearts may not be led until broken.
    pub fn check(&self, card: Card) -> Result<(), PlayError> {
        if self.phase != Phase::Playing {
            return Err(PlayError::WrongPhase);
        }
        let hand = &self.hands[self.current];
        if !hand.contains(&card) {
            return Err(PlayError::NotHeld);
        }
        let first_trick = self.tricks_played == 0;
        let Some(&(_, led)) = self.trick.first() else {
            if first_trick && card != TWO_OF_CLUBS {
                return Err(PlayError::Illegal("the 2 of clubs leads the first trick"));
            }
            let only_hearts = hand.iter().all(|held| held.suit() == Suit::Hearts);
            if card.suit() == Suit::Hearts && !self.broken && !only_hearts {
                return Err(PlayError::Illegal(
                    "hearts cannot be led until one is played",
                ));
            }
            return Ok(());
        };
        let can_follow = hand.iter().any(|held| held.suit() == led.suit());
        if card.suit() != led.suit() && can_follow {
            return Err(PlayError::Illegal("you must follow the suit that was led"));
        }
        let only_points = hand.iter().all(|&held| points(held) > 0);
        if first_trick && points(card) > 0 && !can_follow && !only_points {
            return Err(PlayError::Illegal(
                "no hearts or queen of spades on the first trick",
            ));
        }
        Ok(())
    }

    /// Whether the current player may play `card` now.
    #[must_use]
    pub fn is_legal(&self, card: Card) -> bool {
        self.check(card).is_ok()
    }

    /// Play `card` for the current seat. The fourth card completes the trick, and the last
    /// trick scores the hand.
    ///
    /// # Errors
    ///
    /// Returns the reason from [`Self::check`] when the card may not be played.
    pub fn play(&mut self, card: Card) -> Result<(), PlayError> {
        self.check(card)?;
        let seat = self.current;
        self.hands[seat].retain(|&held| held != card);
        self.trick.push((seat, card));
        self.played.push(card);
        if card.suit() == Suit::Hearts {
            self.broken = true;
        }
        if self.trick.len() < PLAYERS {
            self.current = (seat + 1) % PLAYERS;
            return Ok(());
        }
        self.finish_trick();
        Ok(())
    }

    /// Play `card` for `seat`, which must be the seat to play.
    ///
    /// # Errors
    ///
    /// Returns [`PlayError::NotYourTurn`] for any other seat, or the reason from
    /// [`Self::check`].
    pub fn play_for(&mut self, seat: usize, card: Card) -> Result<(), PlayError> {
        if self.phase == Phase::Playing && self.current != seat {
            return Err(PlayError::NotYourTurn);
        }
        self.play(card)
    }

    fn finish_trick(&mut self) {
        let led = self.trick[0].1.suit();
        let winner = winner(&self.trick, |card| {
            if card.suit() == led {
                card.rank().high_value()
            } else {
                0
            }
        });
        let points: u32 = self.trick.iter().map(|&(_, card)| points(card)).sum();
        self.hand_points[winner] += points;
        let mut cards = [self.trick[0]; PLAYERS];
        cards.copy_from_slice(&self.trick);
        self.last_trick = Some(Trick {
            cards,
            winner,
            points,
        });
        self.trick.clear();
        self.tricks_played += 1;
        self.current = winner;
        if self.hands.iter().all(Vec::is_empty) {
            self.score_hand();
        }
    }

    fn score_hand(&mut self) {
        self.moon = self
            .hand_points
            .iter()
            .position(|&taken| taken == HAND_POINTS);
        for seat in 0..PLAYERS {
            self.scores[seat] += match self.moon {
                Some(shooter) if shooter == seat => 0,
                Some(_) => HAND_POINTS,
                None => self.hand_points[seat],
            };
        }
        self.phase = if self.scores.iter().any(|&score| score >= GAME_OVER_AT) {
            Phase::GameOver
        } else {
            Phase::HandOver
        };
    }

    /// The card the computer plays for the current seat.
    ///
    /// When following suit it plays the highest card that still loses the trick, and when it
    /// must win it wins high (keeping the queen of spades back when it can). When void it
    /// discards the queen of spades, then high hearts, then its highest card. When leading it
    /// plays its lowest card, avoiding high spades while the queen is still out.
    ///
    /// # Returns
    ///
    /// `None` outside the playing phase.
    #[must_use]
    pub fn computer_card(&self) -> Option<Card> {
        if self.phase != Phase::Playing {
            return None;
        }
        let legal: Vec<Card> = self.hands[self.current]
            .iter()
            .copied()
            .filter(|&card| self.is_legal(card))
            .collect();
        let rank = |card: &Card| card.rank().high_value();
        let Some(&(_, led)) = self.trick.first() else {
            let queen_out = !self.played.contains(&QUEEN_OF_SPADES);
            let risky = |card: &Card| {
                queen_out && card.suit() == Suit::Spades && rank(card) >= Rank::Queen.high_value()
            };
            return legal
                .iter()
                .filter(|card| !risky(card))
                .min_by_key(|card| rank(card))
                .or_else(|| legal.iter().min_by_key(|card| rank(card)))
                .copied();
        };
        if led.suit() == legal.first()?.suit() && legal.iter().all(|card| card.suit() == led.suit())
        {
            let winning = self
                .trick
                .iter()
                .filter(|(_, card)| card.suit() == led.suit())
                .map(|(_, card)| rank(card))
                .max()
                .unwrap_or_default();
            let ducks = legal
                .iter()
                .filter(|card| rank(card) < winning)
                .max_by_key(|card| rank(card));
            let safe_win = legal
                .iter()
                .filter(|&&card| card != QUEEN_OF_SPADES)
                .max_by_key(|card| rank(card));
            return ducks.or(safe_win).or_else(|| legal.first()).copied();
        }
        // Void in the led suit: shed the most dangerous card allowed.
        legal
            .iter()
            .max_by_key(|&&card| {
                let danger = match card {
                    QUEEN_OF_SPADES => 3,
                    _ if card.suit() == Suit::Hearts => 2,
                    _ if card.suit() == Suit::Spades && rank(&card) > Rank::Queen.high_value() => 1,
                    _ => 0,
                };
                (danger, rank(&card))
            })
            .copied()
    }
}

impl Seated for Hearts {
    type Action = Action;
    type Refusal = PlayError;

    fn view(&self, seat: usize) -> Self {
        let turn = |other: usize| turned_seat(other, seat, PLAYERS);
        let turn_play = |&(other, card): &(usize, Card)| (turn(other), card);
        let hands = turned(&self.hands, seat);
        let passes = turned(&self.passes, seat);
        Self {
            hands: std::array::from_fn(|other| {
                if other == 0 {
                    hands[0].clone()
                } else {
                    hidden(&hands[other])
                }
            }),
            // Others' passes stay secret; only whether they have chosen shows.
            passes: std::array::from_fn(|other| {
                passes[other].map(|pass| {
                    if other == 0 {
                        pass
                    } else {
                        [crate::table::HIDDEN; PASS_SIZE]
                    }
                })
            }),
            trick: self.trick.iter().map(turn_play).collect(),
            current: turn(self.current),
            broken: self.broken,
            tricks_played: self.tricks_played,
            hand_points: turned(&self.hand_points, seat),
            scores: turned(&self.scores, seat),
            hand_number: self.hand_number,
            phase: self.phase,
            last_trick: self.last_trick.map(|trick| Trick {
                cards: trick.cards.map(|play| turn_play(&play)),
                winner: turn(trick.winner),
                points: trick.points,
            }),
            played: self.played.clone(),
            moon: self.moon.map(turn),
            rng: crate::fresh_rng(),
        }
    }

    fn act(&mut self, seat: usize, action: Action) -> Result<(), PlayError> {
        match action {
            Action::Pass(cards) => self.pass_from(seat, cards),
            Action::Play(card) => self.play_for(seat, card),
        }
    }
}

/// Penalty points of a card: 1 per heart, 13 for the queen of spades.
#[must_use]
pub fn points(card: Card) -> u32 {
    match card {
        QUEEN_OF_SPADES => 13,
        _ if card.suit() == Suit::Hearts => 1,
        _ => 0,
    }
}

/// The three cards a computer passes: the queen and high spades first, then high hearts,
/// then the highest cards of its shortest suits.
fn computer_pass(hand: &[Card]) -> [Card; PASS_SIZE] {
    let suit_length = |suit: Suit| hand.iter().filter(|card| card.suit() == suit).count();
    let mut ranked: Vec<(u32, Card)> = hand
        .iter()
        .map(|&card| {
            let rank = u32::from(card.rank().high_value());
            let danger = match card {
                QUEEN_OF_SPADES => 200,
                _ if card.suit() == Suit::Spades && rank > 12 => 150,
                _ if card.suit() == Suit::Hearts => 50 + rank * 4,
                _ => {
                    // Short suits are worth emptying, so a void can shed points later.
                    let short =
                        13u32.saturating_sub(u32::try_from(suit_length(card.suit())).unwrap_or(13));
                    rank * 3 + short
                }
            };
            (danger, card)
        })
        .collect();
    ranked.sort_by_key(|&(danger, _)| std::cmp::Reverse(danger));
    std::array::from_fn(|index| ranked[index].1)
}

/// Sort a hand by suit (clubs, diamonds, spades, hearts), then rank with Aces high.
fn sort_hand(hand: &mut [Card]) {
    sort_by_suits(
        hand,
        [Suit::Clubs, Suit::Diamonds, Suit::Spades, Suit::Hearts],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// A game mid-hand with hand-built hands, seat `current` to play.
    fn with_hands(hands: [Vec<Card>; PLAYERS], current: usize) -> Hearts {
        let mut game = Hearts::new(0);
        game.hands = hands;
        game.phase = Phase::Playing;
        game.current = current;
        game.tricks_played = 1;
        game
    }

    #[test]
    fn passes_wait_for_every_seat_then_change_hands() -> Result<(), PlayError> {
        let mut game = Hearts::new(4);
        let given = game.suggested_pass(2).expect("passing");

        game.pass_from(2, given)?;
        assert!(game.has_passed(2));
        assert_eq!(game.pass_from(2, given), Err(PlayError::WrongPhase));
        for seat in [0, 1, 3] {
            assert_eq!(game.phase(), Phase::Passing);
            let pass = game.suggested_pass(seat).expect("passing");
            game.pass_from(seat, pass)?;
        }

        assert_eq!(game.phase(), Phase::Playing);
        // The first hand passes left: seat 2's cards go to seat 3.
        assert!(given.iter().all(|card| game.hand(3).contains(card)));
        assert!(given.iter().all(|card| !game.hand(2).contains(card)));
        Ok(())
    }

    #[test]
    fn only_the_seat_to_play_may_play() {
        let hands = [
            vec![card(Rank::Two, Suit::Clubs)],
            vec![card(Rank::Three, Suit::Clubs)],
            vec![card(Rank::Four, Suit::Clubs)],
            vec![card(Rank::Five, Suit::Clubs)],
        ];
        let mut game = with_hands(hands, 1);

        assert_eq!(
            game.act(2, Action::Play(card(Rank::Four, Suit::Clubs))),
            Err(PlayError::NotYourTurn)
        );
        assert_eq!(
            game.act(1, Action::Play(card(Rank::Three, Suit::Clubs))),
            Ok(())
        );
        assert_eq!(game.current(), 2);
    }

    #[test]
    fn a_view_hides_the_other_hands_and_turns_the_table() -> Result<(), PlayError> {
        let mut game = Hearts::new(9);
        let own = game.hand(2).to_vec();
        let pass = game.suggested_pass(1).expect("passing");
        game.pass_from(1, pass)?;

        let view = game.view(2);

        assert_eq!(view.hand(0), own);
        for seat in 1..PLAYERS {
            assert_eq!(
                view.hand(seat),
                hidden(game.hand(turned_seat(seat, 0, PLAYERS)))
            );
        }
        // Seat 1 sits to seat 2's right, which is seat 3 in seat 2's view.
        assert!(view.has_passed(3));
        assert_eq!(view.passes[3], Some([crate::table::HIDDEN; PASS_SIZE]));
        assert!(!view.has_passed(0));
        Ok(())
    }

    #[test]
    fn a_view_turns_the_trick_and_the_turn() {
        let hands = [
            vec![card(Rank::Two, Suit::Clubs)],
            vec![card(Rank::Three, Suit::Clubs)],
            vec![card(Rank::Four, Suit::Clubs)],
            vec![card(Rank::Five, Suit::Clubs)],
        ];
        let mut game = with_hands(hands, 3);
        game.play(card(Rank::Five, Suit::Clubs)).expect("legal");

        let view = game.view(3);

        assert_eq!(view.trick(), [(0, card(Rank::Five, Suit::Clubs))]);
        assert_eq!(view.current(), 1);
        assert_eq!(view.hand(0), Vec::<Card>::new());
    }

    #[test]
    fn passing_cycles_left_right_across_hold() {
        let mut game = Hearts::new(2);
        let mut directions = Vec::new();
        for _ in 0..5 {
            directions.push(game.pass_direction());
            game.phase = Phase::HandOver;
            game.next_hand().expect("next hand");
        }

        assert_eq!(
            directions,
            [
                Pass::Left,
                Pass::Right,
                Pass::Across,
                Pass::Hold,
                Pass::Left
            ]
        );
    }

    #[test]
    fn passing_moves_three_cards_and_the_two_of_clubs_leads() {
        let mut game = Hearts::new(3);
        let given = [game.hand(0)[0], game.hand(0)[1], game.hand(0)[2]];

        game.pass(given).expect("pass");

        assert!(given.iter().all(|card| game.hand(1).contains(card)));
        assert!(given.iter().all(|card| !game.hand(0).contains(card)));
        assert!((0..PLAYERS).all(|seat| game.hand(seat).len() == 13));
        assert_eq!(game.phase(), Phase::Playing);
        assert!(game.hand(game.current()).contains(&TWO_OF_CLUBS));
        assert_eq!(
            game.pass([given[0], given[0], given[1]]),
            Err(PlayError::WrongPhase)
        );
    }

    #[test]
    fn bad_passes_are_refused() {
        let mut game = Hearts::new(4);
        let held = game.hand(0)[0];
        let other = game.hand(1)[0];

        assert_eq!(
            game.pass([held, held, game.hand(0)[1]]),
            Err(PlayError::BadPass)
        );
        assert_eq!(
            game.pass([held, other, game.hand(0)[1]]),
            Err(PlayError::NotHeld)
        );
    }

    #[test]
    fn the_first_trick_opens_with_the_two_of_clubs_and_takes_no_points() {
        let mut game = with_hands(
            [
                vec![TWO_OF_CLUBS, card(Rank::Five, Suit::Diamonds)],
                vec![
                    card(Rank::Ace, Suit::Hearts),
                    card(Rank::Three, Suit::Diamonds),
                ],
                vec![card(Rank::King, Suit::Clubs)],
                vec![card(Rank::Four, Suit::Clubs)],
            ],
            0,
        );
        game.tricks_played = 0;

        assert!(!game.is_legal(card(Rank::Five, Suit::Diamonds)));
        game.play(TWO_OF_CLUBS).expect("open");
        assert!(matches!(
            game.check(card(Rank::Ace, Suit::Hearts)),
            Err(PlayError::Illegal(_))
        ));
        assert!(game.is_legal(card(Rank::Three, Suit::Diamonds)));
    }

    #[test]
    fn suit_must_be_followed_and_the_highest_of_it_wins() {
        let mut game = with_hands(
            [
                vec![card(Rank::Five, Suit::Clubs)],
                vec![card(Rank::King, Suit::Clubs), card(Rank::Two, Suit::Hearts)],
                vec![card(Rank::Ace, Suit::Diamonds)],
                vec![card(Rank::Nine, Suit::Hearts)],
            ],
            0,
        );

        game.play(card(Rank::Five, Suit::Clubs)).expect("lead");
        assert!(
            !game.is_legal(card(Rank::Two, Suit::Hearts)),
            "seat 1 holds a club"
        );
        game.play(card(Rank::King, Suit::Clubs)).expect("follow");
        game.play(card(Rank::Ace, Suit::Diamonds)).expect("void");
        game.play(card(Rank::Nine, Suit::Hearts))
            .expect("void, hearts");

        let trick = game.last_trick().expect("trick done");
        assert_eq!(trick.winner, 1, "the off-suit Ace does not win");
        assert_eq!(trick.points, 1);
        assert_eq!(game.current(), 1);
        assert!(game.hearts_broken());
    }

    #[test]
    fn hearts_cannot_be_led_until_broken() {
        let game = with_hands(
            [
                vec![
                    card(Rank::Two, Suit::Hearts),
                    card(Rank::Three, Suit::Clubs),
                ],
                vec![],
                vec![],
                vec![],
            ],
            0,
        );
        let only_hearts = with_hands(
            [vec![card(Rank::Two, Suit::Hearts)], vec![], vec![], vec![]],
            0,
        );

        assert!(!game.is_legal(card(Rank::Two, Suit::Hearts)));
        assert!(only_hearts.is_legal(card(Rank::Two, Suit::Hearts)));
    }

    #[test]
    fn hands_score_and_shooting_the_moon_flips_the_points() {
        let mut game = Hearts::new(5);
        game.hand_points = [3, 10, 13, 0];
        game.score_hand();
        assert_eq!(game.scores(), &[3, 10, 13, 0]);
        assert_eq!(game.moon(), None);

        game.hand_points = [0, 0, 26, 0];
        game.score_hand();
        assert_eq!(game.scores(), &[29, 36, 13, 26]);
        assert_eq!(game.moon(), Some(2));
    }

    #[test]
    fn the_game_ends_at_one_hundred() {
        let mut game = Hearts::new(6);
        game.scores = [90, 20, 30, 40];
        game.hand_points = [12, 1, 0, 13];

        game.score_hand();

        assert_eq!(game.phase(), Phase::GameOver);
        assert_eq!(game.leaders(), [1]);
        assert_eq!(game.next_hand(), Err(PlayError::WrongPhase));
    }

    #[test]
    fn computers_pass_the_queen_and_high_spades() {
        let hand = vec![
            QUEEN_OF_SPADES,
            card(Rank::Ace, Suit::Spades),
            card(Rank::Two, Suit::Spades),
            card(Rank::Four, Suit::Clubs),
            card(Rank::King, Suit::Hearts),
            card(Rank::Three, Suit::Diamonds),
        ];

        let passed = computer_pass(&hand);

        assert_eq!(passed[0], QUEEN_OF_SPADES);
        assert!(passed.contains(&card(Rank::Ace, Suit::Spades)));
        assert!(passed.contains(&card(Rank::King, Suit::Hearts)));
    }

    #[test]
    fn suggested_pass_is_a_legal_pass_only_while_passing() {
        let mut game = Hearts::new(5);

        let pass = game.suggested_pass(0).expect("the first hand passes left");
        game.pass(pass)
            .expect("the suggestion is three cards you hold");

        assert_eq!(game.suggested_pass(0), None);
    }

    #[test]
    fn computers_duck_under_the_winning_card_and_dump_the_queen_when_void() {
        let mut game = with_hands(
            [
                vec![card(Rank::Ten, Suit::Diamonds)],
                vec![
                    card(Rank::Nine, Suit::Diamonds),
                    card(Rank::Jack, Suit::Diamonds),
                    card(Rank::Two, Suit::Diamonds),
                ],
                vec![QUEEN_OF_SPADES, card(Rank::Ace, Suit::Clubs)],
                vec![],
            ],
            0,
        );
        game.play(card(Rank::Ten, Suit::Diamonds)).expect("lead");

        assert_eq!(game.computer_card(), Some(card(Rank::Nine, Suit::Diamonds)));
        game.play(card(Rank::Nine, Suit::Diamonds)).expect("duck");
        assert_eq!(game.computer_card(), Some(QUEEN_OF_SPADES));
    }

    #[test]
    fn computer_games_run_to_one_hundred() {
        for seed in 0..20 {
            let mut game = Hearts::new(seed);
            let mut hands = 0;
            while game.phase() != Phase::GameOver {
                if game.phase() == Phase::Passing {
                    let pass = computer_pass(game.hand(0));
                    game.pass(pass).expect("pass");
                }
                while game.phase() == Phase::Playing {
                    let card = game.computer_card().expect("a legal card");
                    game.play(card).expect("computer plays are legal");
                }
                let total: u32 = game.scores().iter().sum();
                assert!(total > 0);
                if game.phase() == Phase::HandOver {
                    game.next_hand().expect("next hand");
                }
                hands += 1;
                assert!(hands < 60, "seed {seed} does not finish");
            }
        }
    }
}
