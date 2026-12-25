//! Mancala (the Kalah rules): six pits a side, four seeds a pit, extra turns and captures.
//!
//! The 14 holes form one ring stored in an array: player 0's pits are indices 0 to 5 and
//! its store 6; player 1's pits are 7 to 12 and its store 13. Seeds are sown toward higher
//! indices, wrapping from 13 back to 0, which is counterclockwise on the drawn board.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Pits on each player's side, as the `u8` that pit numbers use.
const PIT_COUNT: u8 = 6;
/// Pits on each player's side.
pub const PITS: usize = PIT_COUNT as usize;
/// Seeds in each pit at the start.
pub const START_SEEDS: u8 = 4;
/// Holes in the ring: both rows of pits and both stores.
const HOLES: usize = 2 * (PITS + 1);

/// Ring index of `player`'s store.
const fn store_index(player: u8) -> usize {
    PITS + player as usize * (PITS + 1)
}

/// Why a sowing was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The pit number is 6 or more.
    #[error("pit {0} does not exist")]
    NoSuchPit(u8),
    /// The pit holds no seeds.
    #[error("pit {0} is empty")]
    EmptyPit(u8),
    /// One side has run out of seeds.
    #[error("the game is over")]
    GameOver,
}

/// What a sowing did, for the board to announce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sowing {
    /// Ring index (0 to 13) where the last seed landed.
    pub last_hole: usize,
    /// Seeds moved to the store by a capture, counting the capturing seed; 0 if none.
    pub captured: u8,
    /// Whether the last seed landed in the sower's store, earning another turn.
    pub extra_turn: bool,
}

/// A Mancala position. Player 0 sits at the bottom and moves first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mancala {
    holes: [u8; HOLES],
    to_move: u8,
}

impl Default for Mancala {
    fn default() -> Self {
        let mut holes = [START_SEEDS; HOLES];
        holes[store_index(0)] = 0;
        holes[store_index(1)] = 0;
        Self { holes, to_move: 0 }
    }
}

impl Mancala {
    /// The starting position.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The player (0 or 1) whose turn it is.
    #[must_use]
    pub const fn to_move(&self) -> u8 {
        self.to_move
    }

    /// Seeds in `player`'s pit number `pit` (0 to 5, counted in sowing order, so pit 5 is
    /// next to the store).
    ///
    /// # Panics
    ///
    /// Panics if `pit` is 6 or more, or `player` is not 0 or 1.
    #[must_use]
    pub fn pit(&self, player: u8, pit: usize) -> u8 {
        assert!(pit < PITS && player < 2, "pit {pit} of player {player}");
        self.holes[usize::from(player) * (PITS + 1) + pit]
    }

    /// Seeds in `player`'s store.
    #[must_use]
    pub fn store(&self, player: u8) -> u8 {
        self.holes[store_index(player)]
    }

    /// `player`'s six pits.
    fn side(&self, player: u8) -> &[u8] {
        let start = usize::from(player) * (PITS + 1);
        &self.holes[start..start + PITS]
    }

    /// Seeds left in `player`'s pits.
    fn side_seeds(&self, player: u8) -> u8 {
        self.side(player).iter().sum()
    }

    /// Whether the game has ended: every seed is in a store.
    #[must_use]
    pub fn is_over(&self) -> bool {
        // A move that empties one side also sweeps the other, so both empty together.
        self.side_seeds(0) == 0 && self.side_seeds(1) == 0
    }

    /// The player with more seeds stored once the game is over; `None` while it goes on or
    /// after a draw.
    #[must_use]
    pub fn winner(&self) -> Option<u8> {
        if !self.is_over() {
            return None;
        }
        match self.store(0).cmp(&self.store(1)) {
            std::cmp::Ordering::Greater => Some(0),
            std::cmp::Ordering::Less => Some(1),
            std::cmp::Ordering::Equal => None,
        }
    }

    /// Sow the seeds of the mover's pit number `pit` (0 to 5).
    ///
    /// # Returns
    ///
    /// Where the last seed landed, any capture, and whether the mover goes again.
    ///
    /// # Errors
    ///
    /// [`MoveError`] if the game is over, the pit does not exist or it is empty.
    pub fn sow(&mut self, pit: u8) -> Result<Sowing, MoveError> {
        if self.is_over() {
            return Err(MoveError::GameOver);
        }
        if usize::from(pit) >= PITS {
            return Err(MoveError::NoSuchPit(pit));
        }
        let mover = self.to_move;
        let start = usize::from(mover) * (PITS + 1) + usize::from(pit);
        let seeds = std::mem::take(&mut self.holes[start]);
        if seeds == 0 {
            return Err(MoveError::EmptyPit(pit));
        }
        let skipped = store_index(1 - mover);
        // Every whole lap round the 13 holes the mover sows into adds one seed to each.
        let lap = 2 * PIT_COUNT + 1;
        let (laps, remainder) = (seeds / lap, seeds % lap);
        if laps > 0 {
            for (index, hole) in self.holes.iter_mut().enumerate() {
                if index != skipped {
                    *hole += laps;
                }
            }
        }
        // After whole laps the last seed lands back in the emptied pit.
        let mut last_hole = start;
        for _ in 0..remainder {
            last_hole = (last_hole + 1) % HOLES;
            if last_hole == skipped {
                last_hole = (last_hole + 1) % HOLES;
            }
            self.holes[last_hole] += 1;
        }

        let own_store = store_index(mover);
        let own_pits = own_store - PITS..own_store;
        // Pits face each other in pairs whose ring indices add up to 12.
        let opposite = (HOLES - 2).wrapping_sub(last_hole);
        let captured = if own_pits.contains(&last_hole)
            && self.holes[last_hole] == 1
            && self.holes[opposite] > 0
        {
            let taken = 1 + std::mem::take(&mut self.holes[opposite]);
            self.holes[last_hole] = 0;
            self.holes[own_store] += taken;
            taken
        } else {
            0
        };
        let extra_turn = last_hole == own_store;
        if !extra_turn {
            self.to_move = 1 - mover;
        }
        self.finish_if_side_empty();
        Ok(Sowing {
            last_hole,
            captured,
            extra_turn,
        })
    }

    /// When either row of pits is empty, each player stores the seeds left on their side.
    fn finish_if_side_empty(&mut self) {
        if self.side_seeds(0) == 0 || self.side_seeds(1) == 0 {
            for player in 0..2 {
                let start = usize::from(player) * (PITS + 1);
                let left: u8 = self.holes[start..start + PITS]
                    .iter_mut()
                    .map(std::mem::take)
                    .sum();
                self.holes[store_index(player)] += left;
            }
        }
    }
}

impl SearchGame for Mancala {
    type Move = u8;

    /// Search depth and random-move chance for a computer at `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (2, 0.3),
            Difficulty::Medium => (6, 0.05),
            Difficulty::Hard => (16, 0.0),
        }
    }

    /// Moves that end in the mover's store come first (an extra turn is usually best),
    /// then the rest from the store outward; good ordering lets alpha-beta prune more.
    fn legal_moves(&self) -> Vec<u8> {
        if self.is_over() {
            return Vec::new();
        }
        let side = self.side(self.to_move);
        let reaches_store =
            |pit: u8| usize::from(side[usize::from(pit)]) == PITS - usize::from(pit);
        let mut moves = Vec::with_capacity(PITS);
        // `rev()` walks the pits from the store outward.
        moves.extend((0..PIT_COUNT).rev().filter(|&pit| reaches_store(pit)));
        moves.extend(
            (0..PIT_COUNT)
                .rev()
                .filter(|&pit| side[usize::from(pit)] > 0 && !reaches_store(pit)),
        );
        moves
    }

    fn play(&self, pit: u8) -> Self {
        let mut next = *self;
        // The search only plays legal moves.
        let _ = next.sow(pit);
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move
    }

    fn terminal_score(&self) -> Option<i32> {
        let mover = self.to_move;
        self.is_over()
            .then(|| match self.store(mover).cmp(&self.store(1 - mover)) {
                std::cmp::Ordering::Greater => WIN_SCORE,
                std::cmp::Ordering::Less => -WIN_SCORE,
                std::cmp::Ordering::Equal => 0,
            })
    }

    /// Stored seeds are safe, so they count most; seeds still in a player's pits will
    /// probably end up in that player's store and count a little.
    fn evaluate(&self) -> i32 {
        let mover = self.to_move;
        let stores = i32::from(self.store(mover)) - i32::from(self.store(1 - mover));
        let sides = i32::from(self.side_seeds(mover)) - i32::from(self.side_seeds(1 - mover));
        4 * stores + sides
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::ai::best_move;

    fn position(holes: [u8; HOLES], to_move: u8) -> Mancala {
        Mancala { holes, to_move }
    }

    #[test]
    fn starts_with_four_seeds_a_pit() {
        let game = Mancala::new();

        assert!((0..PITS).all(|pit| game.pit(0, pit) == 4 && game.pit(1, pit) == 4));
        assert_eq!((game.store(0), game.store(1)), (0, 0));
        assert_eq!(game.legal_moves(), vec![2, 5, 4, 3, 1, 0]);
    }

    #[test]
    fn ending_in_the_store_earns_another_turn() {
        let mut game = Mancala::new();

        let sowing = game.sow(2).expect("legal");

        assert!(sowing.extra_turn);
        assert_eq!(sowing.last_hole, 6);
        assert_eq!(game.to_move(), 0);
        assert_eq!(game.store(0), 1);
        assert_eq!(game.pit(0, 2), 0);
    }

    #[test]
    fn sowing_skips_the_opponent_store() {
        // Player 0's last pit holds 10 seeds: its store, all six of player 1's pits, then
        // past player 1's store back to its own pits 0 to 2.
        let mut holes = [0u8; HOLES];
        holes[5] = 10;
        holes[2] = 1; // not empty, so the last seed captures nothing
        holes[8] = 1;
        let mut game = position(holes, 0);

        let sowing = game.sow(5).expect("legal");

        assert_eq!(game.store(1), 0, "player 1's store was skipped");
        assert_eq!(game.store(0), 1);
        assert_eq!(sowing.last_hole, 2);
        assert_eq!(game.to_move(), 1);
    }

    #[test]
    fn a_whole_lap_returns_to_the_emptied_pit() {
        let mut holes = [1u8; HOLES];
        holes[6] = 0;
        holes[13] = 0;
        holes[0] = 13;
        let mut game = position(holes, 0);

        let sowing = game.sow(0).expect("legal");

        assert_eq!(sowing.last_hole, 0);
        // The pit was empty before its lap seed, and the opposite pit had 1 + 1 seeds.
        assert_eq!(sowing.captured, 3);
        assert_eq!(game.store(1), 0);
        assert_eq!(game.pit(0, 0), 0);
        assert_eq!(game.pit(1, 5), 0);
    }

    #[test]
    fn landing_in_an_own_empty_pit_captures_the_opposite_pit() {
        let mut holes = [0u8; HOLES];
        holes[0] = 2; // sows into pits 1 and 2; pit 2 is empty
        holes[3] = 1; // keeps player 0's side from running out
        holes[10] = 5; // opposite pit 2 is 12 - 2 = 10
        holes[7] = 1;
        let mut game = position(holes, 0);

        let sowing = game.sow(0).expect("legal");

        assert_eq!(sowing.captured, 6);
        assert_eq!(game.store(0), 6);
        assert_eq!(game.pit(0, 2), 0);
        assert_eq!(game.pit(1, 3), 0);
    }

    #[test]
    fn no_capture_when_the_opposite_pit_is_empty() {
        let mut holes = [0u8; HOLES];
        holes[0] = 2;
        holes[7] = 1;
        let mut game = position(holes, 0);

        let sowing = game.sow(0).expect("legal");

        assert_eq!(sowing.captured, 0);
        assert_eq!(game.pit(0, 2), 1);
    }

    #[test]
    fn an_empty_side_ends_the_game_and_stores_the_rest() {
        let mut holes = [0u8; HOLES];
        holes[5] = 1;
        holes[6] = 20;
        holes[13] = 20;
        holes[7] = 3;
        holes[12] = 4;
        let mut game = position(holes, 0);

        game.sow(5).expect("legal");

        assert!(game.is_over());
        assert_eq!((game.store(0), game.store(1)), (21, 27));
        assert_eq!(game.winner(), Some(1));
        assert_eq!(game.legal_moves(), Vec::<u8>::new());
        assert_eq!(game.sow(0), Err(MoveError::GameOver));
        assert_eq!(game.terminal_score(), Some(-WIN_SCORE));
    }

    #[test]
    fn bad_pits_are_refused() {
        let mut game = Mancala::new();
        game.sow(0).expect("legal");

        assert_eq!(game.sow(6), Err(MoveError::NoSuchPit(6)));
        game.to_move = 0;
        assert_eq!(game.sow(0), Err(MoveError::EmptyPit(0)));
    }

    #[test]
    fn seeds_are_conserved_through_a_whole_game() {
        let mut rng = StdRng::seed_from_u64(3);
        let mut game = Mancala::new();
        while let Some(pit) = best_move(&game, 1, 0.5, &mut rng) {
            game.sow(pit).expect("legal");
            assert_eq!(
                game.holes
                    .iter()
                    .map(|&seeds| u32::from(seeds))
                    .sum::<u32>(),
                48
            );
        }
        assert!(game.is_over());
    }

    #[test]
    fn computer_takes_a_big_capture() {
        let mut holes = [1u8; HOLES];
        holes[6] = 10;
        holes[13] = 10;
        holes[2] = 0;
        holes[1] = 1; // pit 1 sows into the empty pit 2
        holes[10] = 12; // opposite pit 2
        holes[0] = 0;
        holes[5] = 2;
        let game = position(holes, 0);
        let mut rng = StdRng::seed_from_u64(1);

        assert_eq!(best_move(&game, 4, 0.0, &mut rng), Some(1));
    }
}
