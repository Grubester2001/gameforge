//! War rules: two players flip cards, the higher rank takes both, and ties start a war.
//!
//! Won cards go to the bottom of the winner's pile in a random order. A fixed order can
//! make some deals repeat forever; shuffling the winnings ends every game.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use thiserror::Error;

use crate::cards::{Card, Deck};

/// Cards each player lays face down in a war, before the deciding face-up card.
pub const WAR_FACE_DOWN: usize = 3;

/// The two players. In Python terms the discriminant doubles as the index into the piles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Player {
    /// The person at the screen.
    You,
    /// The computer.
    Opponent,
}

impl Player {
    /// Both players, in pile order.
    pub const BOTH: [Self; 2] = [Self::You, Self::Opponent];

    const fn index(self) -> usize {
        self as usize
    }
}

/// How a finished game ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// One player holds all the cards.
    Won(Player),
    /// Both players ran out in the same war, which is rare but possible.
    Draw,
}

/// What happened in one round, for the table to show.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Battle {
    /// Each face-up pair in order: `[yours, opponent's]`. More than one pair means a war.
    pub flips: Vec<[Card; 2]>,
    /// For each war, how many cards each player laid face down before the next flip:
    /// `face_down[i]` sits under `flips[i + 1]`.
    pub face_down: Vec<[usize; 2]>,
    /// Who took the cards, or `None` when the game ended in a draw mid-war.
    pub winner: Option<Player>,
}

impl Battle {
    /// Whether the round needed at least one war to settle.
    #[must_use]
    pub fn was_war(&self) -> bool {
        self.flips.len() > 1
    }

    /// Cards turned up or laid down this round.
    #[must_use]
    pub fn pot(&self) -> usize {
        self.flips.len() * 2 + self.face_down.iter().flatten().sum::<usize>()
    }
}

/// Why a round could not be played.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WarError {
    /// The game has already been decided.
    #[error("the game is over")]
    GameOver,
}

/// A game of War between you and the computer.
#[derive(Debug, Serialize, Deserialize)]
pub struct War {
    /// Each player's face-down pile; the front is the top card.
    piles: [VecDeque<Card>; 2],
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
    rounds: u32,
    wars: u32,
    last: Option<Battle>,
}

impl War {
    /// Shuffle and split a deck between the two players.
    ///
    /// # Arguments
    ///
    /// * `seed` - Selects the shuffle; the same seed plays out the same game.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::war::{Player, War};
    ///
    /// let mut game = War::new(1);
    /// assert_eq!(game.cards_held(Player::You), 26);
    /// game.play_round().expect("the game has just started");
    /// assert_eq!(game.rounds(), 1);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let mut deck = Deck::standard();
        deck.shuffle(&mut rng);
        let cards = deck.cards();
        let half = cards.len() / 2;
        Self {
            piles: [
                cards[..half].iter().copied().collect(),
                cards[half..].iter().copied().collect(),
            ],
            rng,
            rounds: 0,
            wars: 0,
            last: None,
        }
    }

    /// How many cards `player` holds.
    #[must_use]
    pub fn cards_held(&self, player: Player) -> usize {
        self.piles[player.index()].len()
    }

    /// Rounds played so far.
    #[must_use]
    pub const fn rounds(&self) -> u32 {
        self.rounds
    }

    /// Wars fought so far; a double war counts twice.
    #[must_use]
    pub const fn wars(&self) -> u32 {
        self.wars
    }

    /// The most recent round, if any.
    #[must_use]
    pub const fn last_battle(&self) -> Option<&Battle> {
        self.last.as_ref()
    }

    /// The result once one player holds every card, or after a drawn war.
    #[must_use]
    pub fn outcome(&self) -> Option<Outcome> {
        match self.piles.each_ref().map(VecDeque::is_empty) {
            [false, false] => None,
            [true, false] => Some(Outcome::Won(Player::Opponent)),
            [false, true] => Some(Outcome::Won(Player::You)),
            [true, true] => Some(Outcome::Draw),
        }
    }

    /// Flip the top cards and settle the round, fighting wars until a face-up pair differs.
    ///
    /// A player short of cards during a war lays down as many as they can, keeping the last
    /// one to turn face up; a player with no card left to turn up loses the round and the
    /// game.
    ///
    /// # Returns
    ///
    /// What happened, for the table to show.
    ///
    /// # Errors
    ///
    /// Returns [`WarError::GameOver`] once the game is decided.
    pub fn play_round(&mut self) -> Result<&Battle, WarError> {
        if self.outcome().is_some() {
            return Err(WarError::GameOver);
        }
        let mut battle = Battle::default();
        let mut pot: Vec<Card> = Vec::with_capacity(Deck::STANDARD_SIZE);
        battle.winner = loop {
            let [yours, theirs] = &mut self.piles;
            let (Some(&your_card), Some(&their_card)) = (yours.front(), theirs.front()) else {
                // Someone has no card to turn up; whoever still has cards takes the pot.
                let winner = match (yours.is_empty(), theirs.is_empty()) {
                    (true, true) => None,
                    (true, false) => Some(Player::Opponent),
                    (false, _) => Some(Player::You),
                };
                pot.extend(yours.drain(..).chain(theirs.drain(..)));
                break winner;
            };
            yours.pop_front();
            theirs.pop_front();
            pot.extend([your_card, their_card]);
            battle.flips.push([your_card, their_card]);
            match your_card
                .rank()
                .high_value()
                .cmp(&their_card.rank().high_value())
            {
                std::cmp::Ordering::Greater => break Some(Player::You),
                std::cmp::Ordering::Less => break Some(Player::Opponent),
                std::cmp::Ordering::Equal => {
                    self.wars += 1;
                    let laid = [yours, theirs].map(|pile| {
                        // Keep one card back to turn face up, when there is one.
                        let count = WAR_FACE_DOWN.min(pile.len().saturating_sub(1));
                        pot.extend(pile.drain(..count));
                        count
                    });
                    battle.face_down.push(laid);
                }
            }
        };
        // After a draw the cards leave play and both piles stay empty.
        if let Some(winner) = battle.winner {
            pot.shuffle(&mut self.rng);
            self.piles[winner.index()].extend(pot);
        }
        self.rounds += 1;
        Ok(self.last.insert(battle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cards::{Rank, Suit};

    fn card(rank: Rank) -> Card {
        Card::new(rank, Suit::Clubs)
    }

    /// A game with hand-built piles, top card first.
    fn with_piles(yours: &[Rank], theirs: &[Rank]) -> War {
        let mut game = War::new(0);
        game.piles = [
            yours.iter().map(|&rank| card(rank)).collect(),
            theirs.iter().map(|&rank| card(rank)).collect(),
        ];
        game
    }

    #[test]
    fn deal_splits_the_deck_evenly() {
        let game = War::new(5);

        assert_eq!(game.cards_held(Player::You), 26);
        assert_eq!(game.cards_held(Player::Opponent), 26);
        assert_eq!(game.outcome(), None);
    }

    #[test]
    fn higher_card_takes_both_with_aces_high() {
        let mut game = with_piles(&[Rank::Ace, Rank::Two], &[Rank::King, Rank::Three]);

        let battle = game.play_round().expect("round").clone();

        assert_eq!(battle.winner, Some(Player::You));
        assert!(!battle.was_war());
        assert_eq!(battle.pot(), 2);
        assert_eq!(game.cards_held(Player::You), 3);
        assert_eq!(game.cards_held(Player::Opponent), 1);
    }

    #[test]
    fn a_tie_starts_a_war_with_three_cards_down() {
        let mut game = with_piles(
            &[
                Rank::Nine,
                Rank::Two,
                Rank::Two,
                Rank::Two,
                Rank::Four,
                Rank::Six,
            ],
            &[
                Rank::Nine,
                Rank::Ace,
                Rank::Ace,
                Rank::Ace,
                Rank::Jack,
                Rank::Six,
            ],
        );

        let battle = game.play_round().expect("round").clone();

        assert!(battle.was_war());
        assert_eq!(battle.face_down, [[3, 3]]);
        assert_eq!(battle.winner, Some(Player::Opponent));
        assert_eq!(battle.pot(), 10);
        assert_eq!(game.cards_held(Player::Opponent), 11);
        assert_eq!(game.wars(), 1);
    }

    #[test]
    fn a_short_pile_keeps_its_last_card_to_turn_up() {
        let mut game = with_piles(
            &[Rank::Five, Rank::Two, Rank::King],
            &[
                Rank::Five,
                Rank::Three,
                Rank::Three,
                Rank::Three,
                Rank::Queen,
            ],
        );

        let battle = game.play_round().expect("round").clone();

        assert_eq!(battle.face_down, [[1, 3]]);
        assert_eq!(battle.flips[1], [card(Rank::King), card(Rank::Queen)]);
        assert_eq!(game.outcome(), Some(Outcome::Won(Player::You)));
        assert_eq!(game.play_round().map(|_| ()), Err(WarError::GameOver));
    }

    #[test]
    fn running_out_during_a_war_loses() {
        let mut game = with_piles(&[Rank::Seven], &[Rank::Seven, Rank::Two]);

        let battle = game.play_round().expect("round").clone();

        assert_eq!(battle.winner, Some(Player::Opponent));
        assert_eq!(game.outcome(), Some(Outcome::Won(Player::Opponent)));
        assert_eq!(game.cards_held(Player::Opponent), 3);
    }

    #[test]
    fn both_running_out_together_is_a_draw() {
        let mut game = with_piles(&[Rank::Seven], &[Rank::Seven]);

        let battle = game.play_round().expect("round").clone();

        assert_eq!(battle.winner, None);
        assert_eq!(game.outcome(), Some(Outcome::Draw));
    }

    #[test]
    fn every_game_ends_and_keeps_all_52_cards_until_then() {
        for seed in 0..200 {
            let mut game = War::new(seed);
            while game.outcome().is_none() {
                game.play_round().expect("round");
                let held = game.cards_held(Player::You) + game.cards_held(Player::Opponent);
                assert!(held == 52 || game.outcome() == Some(Outcome::Draw));
                assert!(game.rounds() < 100_000, "seed {seed} does not end");
            }
        }
    }
}
