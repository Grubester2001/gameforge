//! Tile Pairs: a tile-matching solitaire. Tiles are stacked in layers; remove matching
//! pairs of free tiles until the table is clear.
//!
//! Every deal is solvable: it is built by repeatedly taking two random free tiles from the
//! full layout and giving them the same face, so the order they were taken in is a
//! solution. Shuffling the tiles that are left works the same way.

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;
use thiserror::Error;

/// Tiles in the layout.
pub const TILES: usize = 84;

/// Faces of each suit, numbered 1 to 7 by their pips.
pub const VALUES: u8 = 7;

/// Suits of faces.
pub const SUITS: u8 = 3;

/// Different faces: each appears on four tiles.
const FACES: usize = (SUITS * VALUES) as usize;

/// How many times a shuffle tries for an arrangement with a solution before it settles for
/// any arrangement.
const SHUFFLE_ATTEMPTS: u32 = 500;

/// Where a tile sits. `x` and `y` count half tile widths and heights from the top left, so
/// a tile covers `x..x + 2` and `y..y + 2`; `layer` 0 is the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    /// Height in the stack, from 0 on the table.
    pub layer: u8,
    /// Left edge, in half tile widths.
    pub x: u8,
    /// Top edge, in half tile heights.
    pub y: u8,
}

/// Each layer as (layer, columns, rows, left, top), the last two in half tiles. Each layer
/// is a centered rectangle one tile smaller all round than the one below.
const LAYERS: [(u8, u8, u8, u8, u8); 4] = [
    (0, 8, 6, 0, 0),
    (1, 6, 4, 2, 2),
    (2, 4, 2, 4, 4),
    (3, 2, 2, 6, 4),
];

/// Every slot, layer by layer, each layer in reading order. Painting in this order draws
/// tiles above after the tiles they rest on.
pub const SLOTS: [Slot; TILES] = layout();

/// The tiles that block each slot: any tile resting on it, and its neighbours on the left
/// and right in the same layer.
const BLOCKERS: [Blockers; TILES] = blockers();

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Blockers {
    above: u128,
    left: u128,
    right: u128,
}

// `const fn`s run at compile time when used for a `const`, so the tables above cost
// nothing at run time. Only simple loops are allowed in them, not iterators.
const fn layout() -> [Slot; TILES] {
    let mut slots = [Slot {
        layer: 0,
        x: 0,
        y: 0,
    }; TILES];
    let mut index = 0;
    let mut layer = 0;
    while layer < LAYERS.len() {
        let (height, columns, rows, left, top) = LAYERS[layer];
        let mut row = 0;
        while row < rows {
            let mut column = 0;
            while column < columns {
                slots[index] = Slot {
                    layer: height,
                    x: left + column * 2,
                    y: top + row * 2,
                };
                index += 1;
                column += 1;
            }
            row += 1;
        }
        layer += 1;
    }
    assert!(index == TILES, "the layers hold exactly TILES tiles");
    slots
}

const fn blockers() -> [Blockers; TILES] {
    let mut table = [Blockers {
        above: 0,
        left: 0,
        right: 0,
    }; TILES];
    let mut index = 0;
    while index < TILES {
        let slot = SLOTS[index];
        let mut other = 0;
        while other < TILES {
            let near = SLOTS[other];
            let rows_overlap = near.y.abs_diff(slot.y) < 2;
            if near.layer > slot.layer && near.x.abs_diff(slot.x) < 2 && rows_overlap {
                table[index].above |= 1 << other;
            } else if near.layer == slot.layer && rows_overlap {
                if near.x + 2 == slot.x {
                    table[index].left |= 1 << other;
                } else if slot.x + 2 == near.x {
                    table[index].right |= 1 << other;
                }
            }
            other += 1;
        }
        index += 1;
    }
    table
}

/// The bit of slot `index`.
const fn bit(index: usize) -> u128 {
    1 << index
}

/// Whether slot `index` is free among the tiles in `present`: nothing rests on it and at
/// least one of its sides is open.
const fn free_in(present: u128, index: usize) -> bool {
    let blockers = BLOCKERS[index];
    present & bit(index) != 0
        && present & blockers.above == 0
        && (present & blockers.left == 0 || present & blockers.right == 0)
}

/// The free slots among `present`.
fn free_slots(present: u128) -> impl Iterator<Item = usize> {
    (0..TILES).filter(move |&index| free_in(present, index))
}

/// A tile face: one of [`SUITS`] suits with 1 to [`VALUES`] pips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Face(u8);

impl Face {
    /// The suit, from 0 to `SUITS - 1`.
    #[must_use]
    pub const fn suit(self) -> u8 {
        self.0 / VALUES
    }

    /// The number of pips, from 1 to [`VALUES`].
    #[must_use]
    pub const fn pips(self) -> u8 {
        self.0 % VALUES + 1
    }
}

/// Why two tiles cannot be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PairError {
    /// A slot is empty or off the layout.
    #[error("there is no tile there")]
    NoTile,
    /// Both picks are the same tile.
    #[error("pick two different tiles")]
    SameTile,
    /// A tile is covered, or hemmed in on both sides.
    #[error("that tile is not free")]
    NotFree,
    /// The faces differ.
    #[error("those tiles do not match")]
    Mismatch,
}

/// A game of Tile Pairs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TilePairs {
    #[serde(with = "BigArray")]
    faces: [Face; TILES],
    /// Bit `slot` is set while its tile is on the table.
    present: u128,
    /// Removed pairs, latest last, for undo.
    removed: Vec<(usize, usize)>,
    shuffles: u32,
    /// Drives the deal and every shuffle, so a seed always replays the same game.
    seed: u64,
}

impl TilePairs {
    /// Deal the layout chosen by `seed`. Every deal can be cleared.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let all = bit(TILES) - 1;
        // Each face appears four times: two pairs.
        let pairs: Vec<Face> = (0..SUITS * VALUES)
            .flat_map(|face| [Face(face); 2])
            .collect();
        let mut rng = StdRng::seed_from_u64(seed);
        let mut faces = [Face::default(); TILES];
        // A deal only fails when the last tiles end up stacked; a few retries settle it.
        while !assign_solvable(all, &pairs, &mut faces, &mut rng) {}
        Self {
            faces,
            present: all,
            removed: Vec::new(),
            shuffles: 0,
            seed,
        }
    }

    /// The face of the tile in `slot`, while it is on the table.
    #[must_use]
    pub fn face(&self, slot: usize) -> Option<Face> {
        (slot < TILES && self.present & bit(slot) != 0).then(|| self.faces[slot])
    }

    /// Whether the tile in `slot` is on the table and free to be removed.
    #[must_use]
    pub const fn is_free(&self, slot: usize) -> bool {
        slot < TILES && free_in(self.present, slot)
    }

    /// Remove the tiles in slots `first` and `second`.
    ///
    /// # Errors
    ///
    /// [`PairError::NoTile`], [`PairError::SameTile`], [`PairError::NotFree`] or
    /// [`PairError::Mismatch`]; a refused pair changes nothing.
    pub fn remove(&mut self, first: usize, second: usize) -> Result<(), PairError> {
        let (Some(first_face), Some(second_face)) = (self.face(first), self.face(second)) else {
            return Err(PairError::NoTile);
        };
        if first == second {
            return Err(PairError::SameTile);
        }
        if !self.is_free(first) || !self.is_free(second) {
            return Err(PairError::NotFree);
        }
        if first_face != second_face {
            return Err(PairError::Mismatch);
        }
        self.present &= !(bit(first) | bit(second));
        self.removed.push((first, second));
        Ok(())
    }

    /// Two free tiles that match, if there are any.
    #[must_use]
    pub fn hint(&self) -> Option<(usize, usize)> {
        let mut first_free = [None; FACES];
        // `replace` stores this slot and hands back the earlier free slot of the same face.
        free_slots(self.present).find_map(|slot| {
            first_free[usize::from(self.faces[slot].0)]
                .replace(slot)
                .map(|earlier| (earlier, slot))
        })
    }

    /// Rearrange the faces of the tiles still on the table so that they can be cleared,
    /// when the tiles left allow it. Undo does not take a shuffle back.
    pub fn shuffle(&mut self) {
        self.shuffles += 1;
        let mut rng = StdRng::seed_from_u64(self.seed ^ u64::from(self.shuffles));
        let mut remaining: Vec<Face> = (0..TILES)
            .filter(|&slot| self.present & bit(slot) != 0)
            .map(|slot| self.faces[slot])
            .collect();
        // Faces were dealt and removed in pairs, so sorting lines up each pair.
        remaining.sort_unstable_by_key(|face| face.0);
        let pairs: Vec<Face> = remaining.iter().step_by(2).copied().collect();
        for _ in 0..SHUFFLE_ATTEMPTS {
            if assign_solvable(self.present, &pairs, &mut self.faces, &mut rng) {
                return;
            }
        }
        // The tiles left cannot all be cleared in any arrangement (for instance, two
        // stacked tiles): any arrangement will do.
        remaining.shuffle(&mut rng);
        let slots = (0..TILES).filter(|&slot| self.present & bit(slot) != 0);
        for (slot, face) in slots.zip(remaining) {
            self.faces[slot] = face;
        }
    }

    /// Put the last removed pair back.
    pub fn undo(&mut self) {
        if let Some((first, second)) = self.removed.pop() {
            self.present |= bit(first) | bit(second);
        }
    }

    /// Whether there is a removed pair to put back.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.removed.is_empty()
    }

    /// Tiles still on the table.
    #[must_use]
    pub const fn tiles_left(&self) -> u32 {
        self.present.count_ones()
    }

    /// Whether every tile has been removed.
    #[must_use]
    pub const fn is_won(&self) -> bool {
        self.present == 0
    }

    /// Whether no free pair matches while tiles remain: time to shuffle.
    #[must_use]
    pub fn is_stuck(&self) -> bool {
        !self.is_won() && self.hint().is_none()
    }

    /// How many times the tiles have been shuffled.
    #[must_use]
    pub const fn shuffles(&self) -> u32 {
        self.shuffles
    }
}

/// Give the slots in `present` the faces in `pairs` (two tiles each), in an arrangement
/// that can be cleared: take two random free tiles at a time and give them the next face.
/// Returns `false`, leaving `faces` partly changed, if the free tiles run out first.
fn assign_solvable<R: Rng + ?Sized>(
    present: u128,
    pairs: &[Face],
    faces: &mut [Face; TILES],
    rng: &mut R,
) -> bool {
    let mut order = pairs.to_vec();
    order.shuffle(rng);
    let mut left = present;
    let mut free = Vec::with_capacity(TILES);
    for face in order {
        free.clear();
        free.extend(free_slots(left));
        if free.len() < 2 {
            return false;
        }
        let first = free.swap_remove(rng.random_range(0..free.len()));
        let second = free[rng.random_range(0..free.len())];
        faces[first] = face;
        faces[second] = face;
        left &= !(bit(first) | bit(second));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clear the table by always removing the hinted pair, shuffling when stuck.
    fn clear(game: &mut TilePairs) {
        while !game.is_won() {
            match game.hint() {
                Some((first, second)) => game.remove(first, second).expect("hinted pair"),
                None => game.shuffle(),
            }
        }
    }

    #[test]
    fn the_layout_has_four_of_each_face() {
        let game = TilePairs::new(1);
        let mut counts = [0; FACES];
        for slot in 0..TILES {
            counts[usize::from(game.face(slot).expect("full table").0)] += 1;
        }
        assert_eq!(counts, [4; FACES]);
    }

    #[test]
    fn covered_and_hemmed_in_tiles_are_not_free() {
        let game = TilePairs::new(1);
        // Top-left corner of the table: open on its left, nothing above.
        assert!(game.is_free(0));
        // Second tile on the table's top row: hemmed in on both sides.
        assert!(!game.is_free(1));
        // A table tile under layer 1 (row 1, column 1).
        assert!(!game.is_free(9));
        // Layer 3's tiles sit on top and two of them are on each row's edge.
        assert!((80..84).all(|slot| game.is_free(slot)));
    }

    #[test]
    fn refused_pairs_change_nothing() {
        let mut game = TilePairs::new(3);
        let before = game.clone();
        let (first, second) = game.hint().expect("a fresh deal has a pair");
        let other = (0..TILES)
            .find(|&slot| game.is_free(slot) && game.face(slot) != game.face(first))
            .expect("free tiles with another face");

        assert_eq!(game.remove(first, first), Err(PairError::SameTile));
        assert_eq!(game.remove(first, other), Err(PairError::Mismatch));
        assert_eq!(game.remove(first, 9), Err(PairError::NotFree));
        assert_eq!(game.remove(first, TILES), Err(PairError::NoTile));
        assert_eq!(game, before);

        game.remove(first, second).expect("matching free pair");
        assert_eq!(game.remove(first, second), Err(PairError::NoTile));
    }

    #[test]
    fn deals_replay_from_their_seed_and_differ_between_seeds() {
        // The same seed rebuilds the same faces through the solvable construction.
        for seed in 0..200 {
            let game = TilePairs::new(seed);
            let mut rng = StdRng::seed_from_u64(seed);
            let pairs: Vec<Face> = (0..SUITS * VALUES)
                .flat_map(|face| [Face(face); 2])
                .collect();
            let mut faces = [Face::default(); TILES];
            while !assign_solvable(bit(TILES) - 1, &pairs, &mut faces, &mut rng) {}
            assert_eq!(faces, game.faces, "seed {seed} replays");
        }
        assert_ne!(TilePairs::new(0).faces, TilePairs::new(1).faces);
    }

    #[test]
    fn shuffles_and_undo_still_let_the_table_be_cleared() {
        let mut game = TilePairs::new(5);
        let (first, second) = game.hint().expect("pair");
        game.remove(first, second).expect("remove");
        game.undo();
        assert_eq!(game.tiles_left(), 84);
        assert!(!game.can_undo());

        game.shuffle();
        assert_eq!(game.shuffles(), 1);
        clear(&mut game);

        assert!(game.is_won());
        assert!(!game.is_stuck());
    }

    #[test]
    fn a_shuffle_keeps_the_faces_left() {
        let mut game = TilePairs::new(8);
        let sorted = |game: &TilePairs| {
            let mut faces: Vec<u8> = (0..TILES)
                .filter_map(|s| game.face(s))
                .map(|f| f.0)
                .collect();
            faces.sort_unstable();
            faces
        };
        let before = sorted(&game);

        game.shuffle();

        assert_eq!(sorted(&game), before);
    }

    #[test]
    fn faces_have_a_suit_and_pips() {
        assert_eq!((Face(0).suit(), Face(0).pips()), (0, 1));
        assert_eq!((Face(20).suit(), Face(20).pips()), (2, 7));
    }
}
