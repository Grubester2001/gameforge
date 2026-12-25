//! The Draw game of dominoes with a double-six set, you against the computer.
//!
//! Each player draws seven tiles. Players take turns adding a tile to either end of the
//! line, matching the number showing there; a player who cannot match draws from the
//! boneyard until they can, and passes once it is empty. The first to play every tile
//! scores the pips left in the other hand. When neither player can move, the hand is
//! blocked and the lighter hand scores the heavier hand's pips. The game runs to 100.

use std::collections::VecDeque;
use std::fmt;

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Your seat.
pub const YOU: usize = 0;

/// The computer's seat.
pub const COMPUTER: usize = 1;

/// Tiles in each hand at the deal.
pub const HAND: usize = 7;

/// Points that win the game.
pub const GAME_TARGET: u32 = 100;

/// The highest number on a tile.
const HIGHEST: u8 = 6;

/// One domino: two numbers from 0 to 6, kept with the higher first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Tile {
    high: u8,
    low: u8,
}

impl Tile {
    /// The tile showing `a` and `b`, in either order.
    #[must_use]
    pub const fn new(a: u8, b: u8) -> Self {
        if a >= b {
            Self { high: a, low: b }
        } else {
            Self { high: b, low: a }
        }
    }

    /// The higher number.
    #[must_use]
    pub const fn high(self) -> u8 {
        self.high
    }

    /// The lower number.
    #[must_use]
    pub const fn low(self) -> u8 {
        self.low
    }

    /// Both numbers added up.
    #[must_use]
    pub const fn pips(self) -> u32 {
        self.high as u32 + self.low as u32
    }

    /// Whether both halves show the same number.
    #[must_use]
    pub const fn is_double(self) -> bool {
        self.high == self.low
    }

    /// The number on the other half from `number`, if the tile shows `number` at all.
    #[must_use]
    pub const fn other(self, number: u8) -> Option<u8> {
        if self.high == number {
            Some(self.low)
        } else if self.low == number {
            Some(self.high)
        } else {
            None
        }
    }

    /// The 28 tiles of a double-six set.
    #[must_use]
    pub fn set() -> Vec<Self> {
        (0..=HIGHEST)
            .flat_map(|high| (0..=high).map(move |low| Self::new(high, low)))
            .collect()
    }
}

impl fmt::Display for Tile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}-{}", self.high, self.low)
    }
}

/// An end of the line of play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum End {
    /// The start of the line, drawn on the left.
    Left,
    /// The end of the line, drawn on the right.
    Right,
}

/// A tile in the line, turned so its numbers read left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placed {
    /// The tile.
    pub tile: Tile,
    /// The number on its left half.
    pub left: u8,
    /// The number on its right half.
    pub right: u8,
}

/// How a hand ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandResult {
    /// `winner` played their last tile and scored `points`, the other hand's pips.
    Domino {
        /// Who went out.
        winner: usize,
        /// The pips left in the other hand.
        points: u32,
    },
    /// Neither player could move. The lighter hand, if the hands differ, scores the
    /// heavier hand's pips.
    Blocked {
        /// Who held fewer pips; `None` on a tie, which scores nothing.
        winner: Option<usize>,
        /// The pips scored.
        points: u32,
    },
}

/// Something that happened in the current hand, for the commentary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// `player` laid `tile` at `end`.
    Played {
        /// Who played.
        player: usize,
        /// The tile laid.
        tile: Tile,
        /// Where it went.
        end: End,
    },
    /// `player` could not match and drew from the boneyard.
    Drew {
        /// Who drew.
        player: usize,
    },
    /// `player` could not match with the boneyard empty.
    Passed {
        /// Who passed.
        player: usize,
    },
    /// The hand ended.
    HandOver(HandResult),
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The hand is over, or it is the other player's turn.
    #[error("that is not possible now")]
    WrongPhase,
    /// The tile is not in the hand.
    #[error("that tile is not in your hand")]
    NotInHand,
    /// The tile does not match that end.
    #[error("that tile does not match that end of the line")]
    NoMatch,
    /// A tile in the hand matches, so the player must play.
    #[error("you have a tile that matches")]
    CanPlay,
    /// The boneyard still has tiles to draw.
    #[error("draw from the boneyard first")]
    MustDraw,
    /// The boneyard is empty.
    #[error("the boneyard is empty")]
    BoneyardEmpty,
}

/// A game of dominoes between you (player 0) and the computer (player 1).
#[derive(Debug, Serialize, Deserialize)]
pub struct Dominoes {
    hands: [Vec<Tile>; 2],
    boneyard: Vec<Tile>,
    line: VecDeque<Placed>,
    current: usize,
    /// Who played first this hand; the lead alternates.
    leader: usize,
    /// Passes in a row; two block the hand.
    passes: u8,
    scores: [u32; 2],
    result: Option<HandResult>,
    events: Vec<Event>,
    /// For each player, one bit per number they were seen unable to match, since.
    lacking: [u8; 2],
    /// Not saved: a resumed game shuffles later hands from fresh random numbers.
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Dominoes {
    /// Start a game whose shuffles come from `seed`. You lead the first hand.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::dominoes::{COMPUTER, Dominoes, HAND, YOU};
    ///
    /// let game = Dominoes::new(1);
    /// assert_eq!(game.hand(YOU).len(), HAND);
    /// assert_eq!(game.hand(COMPUTER).len(), HAND);
    /// assert_eq!(game.boneyard(), 28 - 2 * HAND);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            hands: [Vec::new(), Vec::new()],
            boneyard: Vec::new(),
            line: VecDeque::new(),
            current: YOU,
            leader: YOU,
            passes: 0,
            scores: [0; 2],
            result: None,
            events: Vec::new(),
            lacking: [0; 2],
            rng: StdRng::seed_from_u64(seed),
        };
        game.deal();
        game
    }

    fn deal(&mut self) {
        let mut tiles = Tile::set();
        tiles.shuffle(&mut self.rng);
        // `split_off` keeps the first part and returns the rest.
        self.boneyard = tiles.split_off(2 * HAND);
        let second = tiles.split_off(HAND);
        self.hands = [tiles, second];
        for hand in &mut self.hands {
            hand.sort_unstable();
        }
        self.line.clear();
        self.current = self.leader;
        self.passes = 0;
        self.result = None;
        self.events.clear();
        self.lacking = [0; 2];
    }

    /// Deal the next hand, led by the player who did not lead this one.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::WrongPhase`] while the hand is still being played or once the
    /// game is won.
    pub fn next_hand(&mut self) -> Result<(), MoveError> {
        if self.result.is_none() || self.winner().is_some() {
            return Err(MoveError::WrongPhase);
        }
        self.leader = 1 - self.leader;
        self.deal();
        Ok(())
    }

    /// `player`'s tiles, in order.
    #[must_use]
    pub fn hand(&self, player: usize) -> &[Tile] {
        &self.hands[player]
    }

    /// Tiles left in the boneyard.
    #[must_use]
    pub fn boneyard(&self) -> usize {
        self.boneyard.len()
    }

    /// The line of play, left to right.
    #[must_use]
    pub const fn line(&self) -> &VecDeque<Placed> {
        &self.line
    }

    /// The numbers showing at the left and right ends; `None` before the first tile.
    #[must_use]
    pub fn ends(&self) -> Option<(u8, u8)> {
        Some((self.line.front()?.left, self.line.back()?.right))
    }

    /// The player to act.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// Both players' points.
    #[must_use]
    pub const fn scores(&self) -> [u32; 2] {
        self.scores
    }

    /// How the hand ended, once it has.
    #[must_use]
    pub const fn result(&self) -> Option<HandResult> {
        self.result
    }

    /// This hand's events, oldest first.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The player who reached [`GAME_TARGET`].
    #[must_use]
    pub fn winner(&self) -> Option<usize> {
        (0..2).find(|&player| self.scores[player] >= GAME_TARGET)
    }

    /// The pips in `player`'s hand.
    #[must_use]
    pub fn pips(&self, player: usize) -> u32 {
        self.hands[player].iter().map(|tile| tile.pips()).sum()
    }

    /// The ends `tile` may go on. The first tile may go anywhere, shown as
    /// [`End::Left`]; when both ends show the same number, only [`End::Left`] is listed.
    #[must_use]
    pub fn fits(&self, tile: Tile) -> Vec<End> {
        let Some((left, right)) = self.ends() else {
            return vec![End::Left];
        };
        let mut ends = Vec::with_capacity(2);
        if tile.other(left).is_some() {
            ends.push(End::Left);
        }
        if tile.other(right).is_some() && (left != right || ends.is_empty()) {
            ends.push(End::Right);
        }
        ends
    }

    /// Whether `player` holds a tile that matches.
    #[must_use]
    pub fn can_play(&self, player: usize) -> bool {
        self.hands[player]
            .iter()
            .any(|&tile| !self.fits(tile).is_empty())
    }

    /// Check that the hand is on and it is `player`'s turn.
    fn check_turn(&self, player: usize) -> Result<(), MoveError> {
        if self.result.is_some() || self.current != player {
            return Err(MoveError::WrongPhase);
        }
        Ok(())
    }

    /// Lay `tile` from the current player's hand at `end`.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::WrongPhase`] once the hand is over, [`MoveError::NotInHand`]
    /// for a tile the player lacks, and [`MoveError::NoMatch`] when it does not match.
    pub fn play(&mut self, tile: Tile, end: End) -> Result<(), MoveError> {
        let player = self.current;
        self.check_turn(player)?;
        let index = self.hands[player]
            .iter()
            .position(|&held| held == tile)
            .ok_or(MoveError::NotInHand)?;
        let placed = match (self.ends(), end) {
            (None, _) => Placed {
                tile,
                left: tile.high,
                right: tile.low,
            },
            (Some((left, _)), End::Left) => Placed {
                tile,
                left: tile.other(left).ok_or(MoveError::NoMatch)?,
                right: left,
            },
            (Some((_, right)), End::Right) => Placed {
                tile,
                left: right,
                right: tile.other(right).ok_or(MoveError::NoMatch)?,
            },
        };
        match end {
            End::Left => self.line.push_front(placed),
            End::Right => self.line.push_back(placed),
        }
        self.hands[player].remove(index);
        // Holding this tile shows the player has its numbers after all.
        self.lacking[player] &= !(1 << tile.high | 1 << tile.low);
        self.passes = 0;
        self.events.push(Event::Played { player, tile, end });
        if self.hands[player].is_empty() {
            let points = self.pips(1 - player);
            self.finish(HandResult::Domino {
                winner: player,
                points,
            });
        } else {
            self.current = 1 - player;
        }
        Ok(())
    }

    /// Note that the current player could not match either end.
    fn note_stuck(&mut self) {
        if let Some((left, right)) = self.ends() {
            self.lacking[self.current] |= 1 << left | 1 << right;
        }
    }

    /// The current player, unable to match, draws a tile from the boneyard.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::WrongPhase`] once the hand is over, [`MoveError::CanPlay`]
    /// when a tile matches, and [`MoveError::BoneyardEmpty`] when there is none to draw.
    pub fn draw(&mut self) -> Result<Tile, MoveError> {
        let player = self.current;
        self.check_turn(player)?;
        if self.can_play(player) {
            return Err(MoveError::CanPlay);
        }
        let tile = self.boneyard.pop().ok_or(MoveError::BoneyardEmpty)?;
        self.note_stuck();
        let hand = &mut self.hands[player];
        // Keep the hand sorted: insert where the tile belongs.
        let at = hand.partition_point(|&held| held < tile);
        hand.insert(at, tile);
        self.events.push(Event::Drew { player });
        Ok(tile)
    }

    /// The current player, unable to match with the boneyard empty, passes. Two passes in
    /// a row block the hand.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::WrongPhase`] once the hand is over, [`MoveError::CanPlay`]
    /// when a tile matches, and [`MoveError::MustDraw`] while the boneyard has tiles.
    pub fn pass(&mut self) -> Result<(), MoveError> {
        let player = self.current;
        self.check_turn(player)?;
        if self.can_play(player) {
            return Err(MoveError::CanPlay);
        }
        if !self.boneyard.is_empty() {
            return Err(MoveError::MustDraw);
        }
        self.note_stuck();
        self.passes += 1;
        self.events.push(Event::Passed { player });
        if self.passes >= 2 {
            let pips = [self.pips(YOU), self.pips(COMPUTER)];
            let winner = match pips[YOU].cmp(&pips[COMPUTER]) {
                std::cmp::Ordering::Less => Some(YOU),
                std::cmp::Ordering::Greater => Some(COMPUTER),
                std::cmp::Ordering::Equal => None,
            };
            let points = winner.map_or(0, |winner| pips[1 - winner]);
            self.finish(HandResult::Blocked { winner, points });
        } else {
            self.current = 1 - player;
        }
        Ok(())
    }

    fn finish(&mut self, result: HandResult) {
        match result {
            HandResult::Domino { winner, points }
            | HandResult::Blocked {
                winner: Some(winner),
                points,
            } => self.scores[winner] += points,
            HandResult::Blocked { winner: None, .. } => {}
        }
        self.result = Some(result);
        self.events.push(Event::HandOver(result));
    }

    /// The play the computer would make for `player`: shed heavy tiles and doubles,
    /// keep numbers it can follow with, and leave ends the opponent was seen to lack.
    fn choose(&self, player: usize) -> Option<(Tile, End)> {
        let hand = &self.hands[player];
        let opponent_lacks = self.lacking[1 - player];
        let worth = |tile: Tile, end: End| -> u32 {
            let (left, right) = match (self.ends(), end) {
                (None, _) => (tile.high, tile.low),
                (Some((left, right)), End::Left) => (tile.other(left).unwrap_or(left), right),
                (Some((left, right)), End::Right) => (left, tile.other(right).unwrap_or(right)),
            };
            let follow_ups = hand
                .iter()
                .filter(|&&held| held != tile && (held.other(left).or(held.other(right))).is_some())
                .count();
            let blocking = [left, right]
                .iter()
                .filter(|&&number| opponent_lacks & (1 << number) != 0)
                .count();
            // At most 7 tiles in hand and two ends, so these fit in a u32.
            let (follow_ups, blocking) = (
                u32::try_from(follow_ups).unwrap_or(0),
                u32::try_from(blocking).unwrap_or(0),
            );
            tile.pips() * 2 + u32::from(tile.is_double()) * 6 + follow_ups * 3 + blocking * 8
        };
        hand.iter()
            .flat_map(|&tile| self.fits(tile).into_iter().map(move |end| (tile, end)))
            .max_by_key(|&(tile, end)| worth(tile, end))
    }

    /// What the computer would play in your place on your turn, for the Hint.
    #[must_use]
    pub fn suggested_play(&self) -> Option<(Tile, End)> {
        if self.result.is_some() || self.current != YOU {
            return None;
        }
        self.choose(YOU)
    }

    /// The computer takes one action on its turn: play, draw or pass.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError::WrongPhase`] when it is not the computer's turn.
    pub fn computer_turn(&mut self) -> Result<(), MoveError> {
        self.check_turn(COMPUTER)?;
        match self.choose(COMPUTER) {
            Some((tile, end)) => self.play(tile, end),
            None if self.boneyard.is_empty() => self.pass(),
            None => self.draw().map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game with chosen hands and boneyard, you to play.
    fn arranged(you: &[Tile], computer: &[Tile], boneyard: &[Tile]) -> Dominoes {
        let mut game = Dominoes::new(0);
        game.hands = [you.to_vec(), computer.to_vec()];
        game.boneyard = boneyard.to_vec();
        game
    }

    #[test]
    fn a_set_has_28_different_tiles_with_168_pips() {
        let set = Tile::set();
        let mut unique = set.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 28);
        assert_eq!(set.iter().map(|tile| tile.pips()).sum::<u32>(), 168);
        assert_eq!(Tile::new(2, 5), Tile::new(5, 2));
        assert_eq!(Tile::new(5, 2).to_string(), "5-2");
    }

    #[test]
    fn tiles_turn_to_match_each_end() {
        let mut game = arranged(
            &[Tile::new(6, 4), Tile::new(4, 1), Tile::new(0, 0)],
            &[Tile::new(6, 3), Tile::new(2, 2)],
            &[],
        );

        game.play(Tile::new(6, 4), End::Left)
            .expect("first tile goes anywhere");
        game.play(Tile::new(6, 3), End::Left)
            .expect("6 matches the left end");
        assert_eq!(
            game.play(Tile::new(0, 0), End::Right),
            Err(MoveError::NoMatch)
        );
        game.play(Tile::new(4, 1), End::Right)
            .expect("4 matches the right end");

        let shown: Vec<(u8, u8)> = game.line().iter().map(|p| (p.left, p.right)).collect();
        assert_eq!(shown, [(3, 6), (6, 4), (4, 1)]);
        assert_eq!(game.ends(), Some((3, 1)));
        assert_eq!(game.current(), COMPUTER);
    }

    #[test]
    fn a_stuck_player_draws_and_passes_only_when_the_boneyard_is_empty() {
        let mut game = arranged(
            &[Tile::new(6, 6), Tile::new(1, 0)],
            &[Tile::new(5, 5), Tile::new(4, 3)],
            &[Tile::new(2, 1)],
        );
        game.play(Tile::new(6, 6), End::Left).expect("lead");

        assert_eq!(game.pass(), Err(MoveError::MustDraw));
        assert_eq!(game.draw(), Ok(Tile::new(2, 1)));
        assert_eq!(game.draw(), Err(MoveError::BoneyardEmpty));
        game.pass().expect("nothing matches and nothing to draw");
        assert_eq!(game.lacking[COMPUTER], 1 << 6);

        // You pass too: the hand is blocked, and your lighter hand scores the computer's.
        game.pass().expect("you cannot match either");
        assert_eq!(
            game.result(),
            Some(HandResult::Blocked {
                winner: Some(YOU),
                points: 20
            })
        );
    }

    #[test]
    fn going_out_scores_the_other_hand() {
        let mut game = arranged(&[Tile::new(3, 2)], &[Tile::new(6, 5), Tile::new(1, 0)], &[]);

        game.play(Tile::new(3, 2), End::Left).expect("last tile");

        assert_eq!(
            game.result(),
            Some(HandResult::Domino {
                winner: YOU,
                points: 12
            })
        );
        assert_eq!(game.scores(), [12, 0]);
        game.next_hand().expect("the game goes on");
        assert_eq!(game.current(), COMPUTER, "the lead alternates");
        assert_eq!(game.hand(YOU).len(), HAND);
    }

    #[test]
    fn the_computer_sheds_heavy_tiles_and_blocks_numbers_you_lack() {
        let mut game = arranged(&[], &[Tile::new(6, 6), Tile::new(1, 0)], &[]);
        game.current = COMPUTER;
        assert_eq!(game.choose(COMPUTER), Some((Tile::new(6, 6), End::Left)));

        // With 3 showing at both ends, you were seen to lack 5: leaving a 5 beats a 6.
        game.line.push_back(Placed {
            tile: Tile::new(3, 3),
            left: 3,
            right: 3,
        });
        game.hands[COMPUTER] = vec![Tile::new(6, 3), Tile::new(5, 3)];
        game.lacking[YOU] = 1 << 5;
        assert_eq!(game.choose(COMPUTER), Some((Tile::new(5, 3), End::Left)));
    }

    #[test]
    fn computer_turns_finish_every_game() {
        for seed in 0..20 {
            let mut game = Dominoes::new(seed);
            let mut actions = 0;
            while game.winner().is_none() {
                if game.result().is_some() {
                    game.next_hand().expect("the game goes on");
                }
                // Play both seats with the computer's choices.
                let player = game.current();
                match game.choose(player) {
                    Some((tile, end)) => game.play(tile, end),
                    None if game.boneyard() == 0 => game.pass(),
                    None => game.draw().map(|_| ()),
                }
                .expect("a legal action");
                actions += 1;
                assert!(actions < 10_000, "seed {seed} never ends");
            }
        }
    }
}
