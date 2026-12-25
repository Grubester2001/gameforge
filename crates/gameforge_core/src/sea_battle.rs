//! Sea Battle: each side hides a fleet on a 10 x 10 sea and takes turns firing at the
//! other's squares. A ship sinks when every square of it is hit; sinking the whole enemy
//! fleet wins.

use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_big_array::BigArray;
use thiserror::Error;

/// Squares along each side of a sea.
pub const SIZE: usize = 10;

/// Squares in a sea.
pub const SQUARES: usize = SIZE * SIZE;

/// Every ship's name and length.
pub const FLEET: [(&str, usize); 5] = [
    ("Carrier", 5),
    ("Battleship", 4),
    ("Cruiser", 3),
    ("Submarine", 3),
    ("Destroyer", 2),
];

/// You, as a side.
pub const YOU: usize = 0;

/// The computer, as a side.
pub const COMPUTER: usize = 1;

/// What is known about a square of a sea from the shots fired at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shot {
    /// Not fired at yet.
    Open,
    /// Fired at; open water.
    Miss,
    /// Fired at; part of a ship.
    Hit,
}

/// What a shot did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fired {
    /// Open water.
    Miss,
    /// A ship was hit but is still afloat.
    Hit,
    /// The shot sank ship number `0` of [`FLEET`].
    Sunk(usize),
}

/// Why a shot was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum FireError {
    /// The square is not on the board.
    #[error("that square is off the board")]
    OffBoard,
    /// The square was already fired at.
    #[error("that square was already fired at")]
    AlreadyFired,
    /// It is the other side's turn.
    #[error("it is not your turn")]
    NotYourTurn,
    /// A fleet is already sunk.
    #[error("the game is over")]
    GameOver,
}

/// One side's sea: where its ships lie and where it has been fired at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sea {
    /// For each square, the index in [`FLEET`] of the ship on it.
    #[serde(with = "BigArray")]
    ships: [Option<usize>; SQUARES],
    #[serde(with = "BigArray")]
    shots: [Shot; SQUARES],
}

impl Sea {
    /// A sea with the fleet placed at random, ships not overlapping.
    fn random<R: RngExt + ?Sized>(rng: &mut R) -> Self {
        let mut ships = [None; SQUARES];
        for (index, &(_, length)) in FLEET.iter().enumerate() {
            loop {
                let across = rng.random_bool(0.5);
                let (rows, columns) = if across {
                    (SIZE, SIZE - length + 1)
                } else {
                    (SIZE - length + 1, SIZE)
                };
                let start = rng.random_range(0..rows) * SIZE + rng.random_range(0..columns);
                let step = if across { 1 } else { SIZE };
                let squares: Vec<usize> = (0..length).map(|offset| start + offset * step).collect();
                if squares.iter().all(|&square| ships[square].is_none()) {
                    for square in squares {
                        ships[square] = Some(index);
                    }
                    break;
                }
            }
        }
        Self {
            ships,
            shots: [Shot::Open; SQUARES],
        }
    }

    /// The index in [`FLEET`] of the ship on `square`, if any.
    #[must_use]
    pub fn ship(&self, square: usize) -> Option<usize> {
        self.ships.get(square).copied().flatten()
    }

    /// What is known about `square`.
    #[must_use]
    pub fn shot(&self, square: usize) -> Shot {
        self.shots.get(square).copied().unwrap_or(Shot::Open)
    }

    /// Whether ship `ship` has every square hit.
    #[must_use]
    pub fn is_sunk(&self, ship: usize) -> bool {
        (0..SQUARES)
            .filter(|&square| self.ships[square] == Some(ship))
            .all(|square| self.shots[square] == Shot::Hit)
    }

    /// Whether every ship is sunk.
    #[must_use]
    pub fn all_sunk(&self) -> bool {
        (0..FLEET.len()).all(|ship| self.is_sunk(ship))
    }

    fn fire(&mut self, square: usize) -> Result<Fired, FireError> {
        let shot = self.shots.get_mut(square).ok_or(FireError::OffBoard)?;
        if *shot != Shot::Open {
            return Err(FireError::AlreadyFired);
        }
        let Some(ship) = self.ships[square] else {
            *shot = Shot::Miss;
            return Ok(Fired::Miss);
        };
        *shot = Shot::Hit;
        Ok(if self.is_sunk(ship) {
            Fired::Sunk(ship)
        } else {
            Fired::Hit
        })
    }
}

/// The four directions along the board, as (row, column) steps.
const DIRECTIONS: [(isize, isize); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];

/// The square one step from `square` in `direction`, if it is on the board.
fn step(square: usize, (rows, columns): (isize, isize)) -> Option<usize> {
    // `checked_add_signed` returns `None` instead of going below zero.
    let row = (square / SIZE).checked_add_signed(rows)?;
    let column = (square % SIZE).checked_add_signed(columns)?;
    (row < SIZE && column < SIZE).then_some(row * SIZE + column)
}

/// The squares beside `square` (up, down, left, right) that are on the board.
fn neighbors(square: usize) -> impl Iterator<Item = usize> {
    DIRECTIONS
        .into_iter()
        .filter_map(move |direction| step(square, direction))
}

/// A game of Sea Battle: you against the computer, you firing first.
#[derive(Debug, Serialize, Deserialize)]
pub struct SeaBattle {
    /// Each side's own sea: yours (fired at by the computer) and the computer's.
    seas: [Sea; 2],
    to_move: usize,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl SeaBattle {
    /// A game with both fleets placed by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let seas = [Sea::random(&mut rng), Sea::random(&mut rng)];
        Self {
            seas,
            to_move: YOU,
            rng,
        }
    }

    /// Side `side`'s own sea, with its ships and the shots fired at it.
    #[must_use]
    pub fn sea(&self, side: usize) -> &Sea {
        &self.seas[side % 2]
    }

    /// The side to fire next.
    #[must_use]
    pub const fn to_move(&self) -> usize {
        self.to_move
    }

    /// The side whose fleet is still afloat once the other's is sunk.
    #[must_use]
    pub fn winner(&self) -> Option<usize> {
        if self.seas[COMPUTER].all_sunk() {
            Some(YOU)
        } else if self.seas[YOU].all_sunk() {
            Some(COMPUTER)
        } else {
            None
        }
    }

    /// Fire at `square` (row * 10 + column) of the computer's sea.
    ///
    /// # Errors
    ///
    /// [`FireError::GameOver`], [`FireError::NotYourTurn`], [`FireError::OffBoard`] or
    /// [`FireError::AlreadyFired`]; a refused shot does not use the turn.
    pub fn fire(&mut self, square: usize) -> Result<Fired, FireError> {
        self.fire_as(YOU, square)
    }

    /// The computer fires its next shot at your sea, returning the square and the result.
    ///
    /// # Errors
    ///
    /// [`FireError::GameOver`] or [`FireError::NotYourTurn`] when it is not the computer's
    /// turn to fire.
    pub fn computer_fire(&mut self) -> Result<(usize, Fired), FireError> {
        let square = self
            .targets(YOU)
            .choose(&mut self.rng)
            .copied()
            .unwrap_or(0);
        self.fire_as(COMPUTER, square).map(|fired| (square, fired))
    }

    /// A good square for you to fire at next, chosen as the computer chooses (see
    /// [`Self::targets`]) from what you can see of the enemy sea, preferring squares near
    /// the middle, where more ships fit.
    ///
    /// # Returns
    ///
    /// `None` when it is not your turn or the game is over.
    #[must_use]
    pub fn hint(&self) -> Option<usize> {
        if self.winner().is_some() || self.to_move != YOU {
            return None;
        }
        let from_middle = |square: usize| {
            let off = |line: usize| (2 * line).abs_diff(SIZE - 1);
            off(square / SIZE).pow(2) + off(square % SIZE).pow(2)
        };
        self.targets(COMPUTER)
            .into_iter()
            .min_by_key(|&square| from_middle(square))
    }

    fn fire_as(&mut self, side: usize, square: usize) -> Result<Fired, FireError> {
        if self.winner().is_some() {
            return Err(FireError::GameOver);
        }
        if self.to_move != side {
            return Err(FireError::NotYourTurn);
        }
        let fired = self.seas[1 - side].fire(square)?;
        self.to_move = 1 - side;
        Ok(fired)
    }

    /// The best squares to fire at in side `side`'s sea, judged only from the shots so far
    /// and the ships sunk.
    ///
    /// They finish off ships already hit: along the line of two or more hits when there is
    /// one, else beside a single hit. Otherwise they hunt on a checkerboard pattern, which
    /// every ship (at least two squares long) must cross.
    fn targets(&self, side: usize) -> Vec<usize> {
        let sea = &self.seas[side];
        let open = |square: usize| sea.shot(square) == Shot::Open;
        // Hits on ships still afloat.
        let wounded: Vec<usize> = (0..SQUARES)
            .filter(|&square| {
                sea.shot(square) == Shot::Hit
                    && sea.ship(square).is_some_and(|ship| !sea.is_sunk(ship))
            })
            .collect();
        // Squares extending a line of two or more hits: one step past a hit, away from
        // the hit behind it.
        let in_line: Vec<usize> = wounded
            .iter()
            .flat_map(|&square| {
                let wounded = &wounded;
                DIRECTIONS.into_iter().filter_map(move |(rows, columns)| {
                    let behind = step(square, (-rows, -columns))?;
                    wounded.contains(&behind).then_some(())?;
                    step(square, (rows, columns))
                })
            })
            .filter(|&square| open(square))
            .collect();
        let beside: Vec<usize> = wounded
            .iter()
            .flat_map(|&square| neighbors(square))
            .filter(|&square| open(square))
            .collect();
        let hunt: Vec<usize> = (0..SQUARES)
            .filter(|&square| open(square) && (square / SIZE + square % SIZE).is_multiple_of(2))
            .collect();
        let anywhere: Vec<usize> = (0..SQUARES).filter(|&square| open(square)).collect();
        [in_line, beside, hunt, anywhere]
            .into_iter()
            .find(|choices| !choices.is_empty())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleets_are_placed_whole_without_overlapping() {
        for seed in 0..50 {
            let game = SeaBattle::new(seed);
            for side in [YOU, COMPUTER] {
                let sea = game.sea(side);
                for (ship, &(_, length)) in FLEET.iter().enumerate() {
                    let squares: Vec<usize> = (0..SQUARES)
                        .filter(|&square| sea.ship(square) == Some(ship))
                        .collect();
                    assert_eq!(squares.len(), length);
                    // In one row or one column, with no gaps.
                    let step = squares[1] - squares[0];
                    assert!(step == 1 || step == SIZE);
                    assert!(squares.windows(2).all(|pair| pair[1] - pair[0] == step));
                    if step == 1 {
                        assert_eq!(squares[0] / SIZE, squares[length - 1] / SIZE);
                    }
                }
            }
        }
    }

    #[test]
    fn turns_alternate_and_repeated_or_off_board_shots_are_refused() {
        let mut game = SeaBattle::new(3);

        assert_eq!(game.fire(SQUARES), Err(FireError::OffBoard));
        game.fire(0).expect("first shot");
        assert_eq!(game.fire(1), Err(FireError::NotYourTurn));
        game.computer_fire().expect("reply");
        assert_eq!(game.fire(0), Err(FireError::AlreadyFired));
        assert_eq!(game.computer_fire(), Err(FireError::NotYourTurn));
    }

    #[test]
    fn hitting_every_square_of_a_ship_sinks_it_and_the_last_ship_wins() {
        let mut game = SeaBattle::new(8);
        let targets: Vec<usize> = (0..SQUARES)
            .filter(|&square| game.sea(COMPUTER).ship(square).is_some())
            .collect();
        let mut sunk = Vec::new();

        for &square in &targets {
            if let Fired::Sunk(ship) = game.fire(square).expect("legal shot") {
                sunk.push(ship);
            }
            if game.winner().is_none() {
                game.computer_fire().expect("reply");
            }
        }

        sunk.sort_unstable();
        assert_eq!(sunk, [0, 1, 2, 3, 4]);
        assert_eq!(game.winner(), Some(YOU));
        assert_eq!(game.fire(99), Err(FireError::GameOver));
    }

    #[test]
    fn the_computer_follows_up_hits_and_sinks_a_fleet_in_well_under_a_hundred_shots() {
        let mut total = 0;
        for seed in 0..20 {
            let mut game = SeaBattle::new(seed);
            let mut shots = 0;
            while !game.sea(YOU).all_sunk() {
                // Let the computer fire every turn.
                game.to_move = COMPUTER;
                let (_, fired) = game.computer_fire().expect("its shot");
                shots += 1;
                if fired == Fired::Hit {
                    let sea = game.sea(YOU);
                    assert!(game.targets(YOU).into_iter().all(|next| {
                        neighbors(next).any(|square| sea.shot(square) == Shot::Hit)
                    }));
                }
            }
            total += shots;
        }

        // Random guessing averages about 96 shots; hunting and following up does far
        // better.
        let average = total / 20;
        assert!(average < 70, "averaged {average} shots");
    }

    #[test]
    fn following_hints_sinks_the_enemy_fleet_without_repeating_a_shot() {
        let mut game = SeaBattle::new(11);
        let mut shots = 0;

        while let Some(square) = game.hint() {
            game.fire(square)
                .expect("a hint is an open square on your turn");
            shots += 1;
            game.to_move = YOU;
        }

        assert!(game.sea(COMPUTER).all_sunk());
        assert!(shots < 80, "took {shots} shots");
    }
}
