//! Tower of Hanoi: move a stack of disks from the left peg to the right peg.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of pegs.
pub const PEGS: usize = 3;

/// Why a move was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// Pegs are numbered 0 to 2.
    #[error("there is no such peg")]
    NoSuchPeg,
    /// The source peg holds no disk.
    #[error("that peg is empty")]
    EmptyPeg,
    /// A disk may only go on an empty peg or a larger disk.
    #[error("a disk cannot go on a smaller disk")]
    LargerOnSmaller,
}

/// A Tower of Hanoi puzzle. Disks are numbered by size, 1 being the smallest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hanoi {
    pegs: [Vec<u8>; PEGS],
    disks: u8,
    history: Vec<(usize, usize)>,
}

impl Hanoi {
    /// Fewest disks offered.
    pub const MIN_DISKS: u8 = 3;
    /// Most disks offered.
    pub const MAX_DISKS: u8 = 8;

    /// All `disks` on the left peg, largest at the bottom.
    ///
    /// # Arguments
    ///
    /// * `disks` - Number of disks, clamped to 3 to 8.
    #[must_use]
    pub fn new(disks: u8) -> Self {
        let disks = disks.clamp(Self::MIN_DISKS, Self::MAX_DISKS);
        Self {
            pegs: [(1..=disks).rev().collect(), Vec::new(), Vec::new()],
            disks,
            history: Vec::new(),
        }
    }

    /// Disks on each peg, bottom first.
    #[must_use]
    pub const fn pegs(&self) -> &[Vec<u8>; PEGS] {
        &self.pegs
    }

    /// Number of disks.
    #[must_use]
    pub const fn disks(&self) -> u8 {
        self.disks
    }

    /// Moves made so far.
    #[must_use]
    pub fn moves(&self) -> usize {
        self.history.len()
    }

    /// The fewest moves that solve the puzzle: 2^disks - 1.
    #[must_use]
    pub const fn minimum_moves(&self) -> u32 {
        (1 << self.disks) - 1
    }

    /// Whether every disk is on the right peg.
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.pegs[PEGS - 1].len() == usize::from(self.disks)
    }

    /// Whether the top disk of `from` may move to `to`.
    #[must_use]
    pub fn can_move(&self, from: usize, to: usize) -> bool {
        self.check(from, to).is_ok()
    }

    /// Move the top disk of peg `from` onto peg `to`.
    ///
    /// # Errors
    ///
    /// Returns [`MoveError`] if a peg does not exist, `from` is empty, or the disk would
    /// land on a smaller one.
    pub fn move_disk(&mut self, from: usize, to: usize) -> Result<(), MoveError> {
        let disk = self.check(from, to)?;
        self.pegs[from].pop();
        self.pegs[to].push(disk);
        self.history.push((from, to));
        Ok(())
    }

    /// Take back the last move.
    ///
    /// # Returns
    ///
    /// `false` if there was nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some((from, to)) = self.history.pop() else {
            return false;
        };
        if let Some(disk) = self.pegs[to].pop() {
            self.pegs[from].push(disk);
        }
        true
    }

    /// Whether a move can be undone.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// The first move of the shortest way to finish from here, as `(from, to)` pegs, or
    /// `None` once solved.
    ///
    /// Works from the largest disk down, tracking the peg each disk must reach: a disk
    /// already there passes the same goal to the next smaller one; a disk elsewhere has to
    /// move there, so every smaller disk must first gather on the third peg. The smallest
    /// disk that has to move is free to do so now, and that is the move.
    #[must_use]
    pub fn next_move(&self) -> Option<(usize, usize)> {
        let mut peg_of = [0; Self::MAX_DISKS as usize + 1];
        for (peg, stack) in self.pegs.iter().enumerate() {
            for &disk in stack {
                peg_of[usize::from(disk)] = peg;
            }
        }
        let mut goal = PEGS - 1;
        let mut next = None;
        for disk in (1..=usize::from(self.disks)).rev() {
            let peg = peg_of[disk];
            if peg != goal {
                next = Some((peg, goal));
                // Pegs are 0, 1 and 2, so the third one is what the other two leave.
                goal = PEGS - peg - goal;
            }
        }
        next
    }

    /// The disk that would move, if the move is legal.
    fn check(&self, from: usize, to: usize) -> Result<u8, MoveError> {
        if from >= PEGS || to >= PEGS {
            return Err(MoveError::NoSuchPeg);
        }
        let disk = *self.pegs[from].last().ok_or(MoveError::EmptyPeg)?;
        match self.pegs[to].last() {
            Some(&top) if top < disk => Err(MoveError::LargerOnSmaller),
            _ => Ok(disk),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn following_next_move_solves_in_the_fewest_moves() {
        let mut hanoi = Hanoi::new(6);

        while let Some((from, to)) = hanoi.next_move() {
            hanoi.move_disk(from, to).expect("the hint is legal");
        }

        assert!(hanoi.is_solved());
        assert_eq!(hanoi.moves(), 63);
    }

    #[test]
    fn next_move_recovers_from_a_detour() {
        let mut hanoi = Hanoi::new(3);
        // A wasted move: the smallest disk to the right, then back to the middle.
        hanoi.move_disk(0, 2).expect("legal");
        hanoi.move_disk(2, 1).expect("legal");

        while let Some((from, to)) = hanoi.next_move() {
            hanoi.move_disk(from, to).expect("the hint is legal");
        }

        assert!(hanoi.is_solved());
        assert_eq!(hanoi.moves(), 2 + 7);
    }

    /// The classic recursive solution.
    fn solve(game: &mut Hanoi, disks: u8, from: usize, to: usize, spare: usize) {
        if disks == 0 {
            return;
        }
        solve(game, disks - 1, from, spare, to);
        game.move_disk(from, to)
            .expect("recursive solution is legal");
        solve(game, disks - 1, spare, to, from);
    }

    #[test]
    fn starts_stacked_on_the_left_and_clamps_disk_count() {
        let game = Hanoi::new(4);

        assert_eq!(game.pegs()[0], [4, 3, 2, 1]);
        assert_eq!(game.minimum_moves(), 15);
        assert_eq!(Hanoi::new(20).disks(), Hanoi::MAX_DISKS);
    }

    #[test]
    fn larger_disks_cannot_sit_on_smaller_ones() {
        let mut game = Hanoi::new(3);
        game.move_disk(0, 2).expect("smallest to the right");

        assert_eq!(game.move_disk(0, 2), Err(MoveError::LargerOnSmaller));
        assert_eq!(game.move_disk(1, 0), Err(MoveError::EmptyPeg));
        assert_eq!(game.move_disk(0, 3), Err(MoveError::NoSuchPeg));
    }

    #[test]
    fn recursive_solution_solves_in_the_minimum_and_undo_reverses() {
        for disks in Hanoi::MIN_DISKS..=Hanoi::MAX_DISKS {
            let mut game = Hanoi::new(disks);

            solve(&mut game, disks, 0, 2, 1);

            assert!(game.is_solved());
            assert_eq!(
                game.moves(),
                usize::try_from(game.minimum_moves()).expect("small")
            );
            assert!(game.undo());
            assert!(!game.is_solved());
        }
    }
}
