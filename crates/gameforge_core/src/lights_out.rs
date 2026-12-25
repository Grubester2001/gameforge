//! Lights Out: a 5x5 grid where pressing a light toggles it and its four neighbors.
//!
//! The whole board fits in one `u32` bit mask (bit `y * 5 + x` is the light at column `x`,
//! row `y`), so a press is a single XOR.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};

/// Lights per side.
pub const SIZE: usize = 5;

/// Bit mask with every light on.
const ALL_ON: u32 = (1 << (SIZE * SIZE)) - 1;

/// A game of Lights Out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightsOut {
    lights: u32,
    presses: u32,
    history: Vec<u32>,
}

impl LightsOut {
    /// Generate a puzzle by pressing random lights on a dark board, which guarantees that
    /// it can be solved. The result always has at least one light on.
    ///
    /// # Arguments
    ///
    /// * `seed` - Selects the puzzle.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        loop {
            // Each light is pressed with probability one half.
            let chosen: u32 = rand::RngExt::random::<u32>(&mut rng) & ALL_ON;
            let lights = (0..SIZE * SIZE)
                .filter(|&bit| chosen & (1 << bit) != 0)
                .fold(0, |lights, bit| lights ^ press_mask(bit % SIZE, bit / SIZE));
            if lights != 0 {
                return Self::from_lights(lights);
            }
        }
    }

    /// A board with exactly the lights in `lights` switched on (bit `y * 5 + x`).
    #[must_use]
    pub const fn from_lights(lights: u32) -> Self {
        Self {
            lights: lights & ALL_ON,
            presses: 0,
            history: Vec::new(),
        }
    }

    /// Whether the light at column `x`, row `y` is on.
    #[must_use]
    pub const fn is_on(&self, x: usize, y: usize) -> bool {
        x < SIZE && y < SIZE && self.lights & (1 << (y * SIZE + x)) != 0
    }

    /// Press the light at column `x`, row `y`. Ignored off the board or once solved.
    pub fn press(&mut self, x: usize, y: usize) {
        if x >= SIZE || y >= SIZE || self.is_solved() {
            return;
        }
        self.history.push(self.lights);
        self.lights ^= press_mask(x, y);
        self.presses += 1;
    }

    /// Take back the last press.
    ///
    /// # Returns
    ///
    /// `false` if there was nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.history.pop() else {
            return false;
        };
        self.lights = previous;
        self.presses -= 1;
        true
    }

    /// Whether a press can be undone.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Presses made so far.
    #[must_use]
    pub const fn presses(&self) -> u32 {
        self.presses
    }

    /// A light to press next on the shortest way to switch every light off, as `(x, y)`,
    /// or `None` once solved (or, for a board that cannot be solved, never).
    #[must_use]
    pub fn hint(&self) -> Option<(usize, usize)> {
        let presses = fewest_presses(self.lights)?;
        // `trailing_zeros` is the index of the lowest set bit: the first press.
        let bit = usize::try_from(presses.trailing_zeros()).ok()?;
        (bit < SIZE * SIZE).then_some((bit % SIZE, bit / SIZE))
    }

    /// Whether every light is off.
    #[must_use]
    pub const fn is_solved(&self) -> bool {
        self.lights == 0
    }
}

/// The presses (bit `y * 5 + x`) that switch off every light in `lights`, as few as
/// possible, or `None` if no presses can.
///
/// Light chasing: once the top row's presses are chosen, each light left on in a row can
/// only be switched off by pressing the light below it, so every later press is forced.
/// Trying all 32 top rows and keeping the shortest success finds the best solution.
fn fewest_presses(lights: u32) -> Option<u32> {
    (0..1_u32 << SIZE)
        .filter_map(|top_row| {
            let mut board = lights;
            let mut presses = 0_u32;
            for x in (0..SIZE).filter(|&x| top_row & (1 << x) != 0) {
                board ^= press_mask(x, 0);
                presses |= 1 << x;
            }
            for y in 1..SIZE {
                // Pressing below a light changes no other light of its row.
                let above = board >> ((y - 1) * SIZE);
                for x in (0..SIZE).filter(|&x| above & (1 << x) != 0) {
                    board ^= press_mask(x, y);
                    presses |= 1 << (y * SIZE + x);
                }
            }
            (board == 0).then_some(presses)
        })
        .min_by_key(|presses| presses.count_ones())
}

/// The lights toggled by pressing column `x`, row `y`: itself and its orthogonal neighbors.
const fn press_mask(x: usize, y: usize) -> u32 {
    let mut mask = 1 << (y * SIZE + x);
    if x > 0 {
        mask |= 1 << (y * SIZE + x - 1);
    }
    if x + 1 < SIZE {
        mask |= 1 << (y * SIZE + x + 1);
    }
    if y > 0 {
        mask |= 1 << ((y - 1) * SIZE + x);
    }
    if y + 1 < SIZE {
        mask |= 1 << ((y + 1) * SIZE + x);
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressing_toggles_the_cross_and_corners_touch_three() {
        let mut game = LightsOut::from_lights(1);

        game.press(0, 0);

        assert!(!game.is_on(0, 0));
        assert!(game.is_on(1, 0) && game.is_on(0, 1));
        assert_eq!(game.lights.count_ones(), 2);
        assert_eq!(press_mask(2, 2).count_ones(), 5);
    }

    #[test]
    fn pressing_twice_cancels_and_undo_restores() {
        let mut game = LightsOut::new(4);
        let start = game.lights;

        game.press(1, 3);
        game.press(1, 3);
        assert_eq!(game.lights, start);
        assert!(game.undo());

        assert_eq!(game.lights, start ^ press_mask(1, 3));
        assert_eq!(game.presses(), 1);
    }

    /// Parse five rows of '0'/'1' into a bit mask.
    fn mask(rows: [&str; SIZE]) -> u32 {
        rows.iter().enumerate().fold(0, |mask, (y, row)| {
            row.bytes()
                .enumerate()
                .filter(|&(_, byte)| byte == b'1')
                .fold(mask, |mask, (x, _)| mask | (1 << (y * SIZE + x)))
        })
    }

    /// The two press patterns that change nothing on a 5x5 board. A board is solvable
    /// exactly when it shares an even number of lights with each of them.
    fn quiet_patterns() -> [u32; 2] {
        [
            mask(["01110", "10101", "11011", "10101", "01110"]),
            mask(["10101", "10101", "00000", "10101", "10101"]),
        ]
    }

    #[test]
    fn quiet_patterns_really_change_nothing() {
        for pattern in quiet_patterns() {
            let toggled = (0..SIZE * SIZE)
                .filter(|&bit| pattern & (1 << bit) != 0)
                .fold(0, |lights, bit| lights ^ press_mask(bit % SIZE, bit / SIZE));

            assert_eq!(toggled, 0);
        }
    }

    #[test]
    fn generated_puzzles_are_lit_and_solvable() {
        for seed in 0..200 {
            let game = LightsOut::new(seed);

            assert!(!game.is_solved(), "seed {seed}");
            for pattern in quiet_patterns() {
                assert_eq!((game.lights & pattern).count_ones() % 2, 0, "seed {seed}");
            }
        }
    }

    #[test]
    fn following_hints_solves_every_generated_puzzle() {
        for seed in 0..50 {
            let mut game = LightsOut::new(seed);

            while let Some((x, y)) = game.hint() {
                game.press(x, y);
                assert!(game.presses() <= 15, "seed {seed}: the hints wander");
            }

            assert!(game.is_solved(), "seed {seed}");
        }
    }

    #[test]
    fn hint_presses_the_single_needed_light() {
        let game = LightsOut::from_lights(press_mask(3, 1));

        assert_eq!(game.hint(), Some((3, 1)));
    }

    #[test]
    fn solved_board_ignores_presses() {
        let mut game = LightsOut::from_lights(press_mask(2, 2));
        game.press(2, 2);
        assert!(game.is_solved());

        game.press(0, 0);

        assert!(game.is_solved());
        assert_eq!(game.presses(), 1);
    }
}
