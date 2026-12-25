//! A backtracking solver for grids of digits 1 to 9 split into overlapping groups, where
//! every group holds different digits that add up to its sum. Killer Sudoku (rows,
//! columns, boxes and cages) and Kakuro (runs) are both such grids.

use rand::Rng;
use rand::seq::{IndexedRandom, SliceRandom};

/// Bits 1 to 9 set: every digit possible.
const ALL_DIGITS: u16 = 0b11_1111_1110;

/// Squares whose digits must all differ and, when `sum` is set, add up to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    /// The squares, by index.
    pub squares: Vec<usize>,
    /// What the digits add up to; `None` when only their difference matters.
    pub sum: Option<u32>,
}

/// The smallest and largest sums of `count` different digits chosen from `free` (one bit
/// per digit).
pub(crate) fn sum_range(free: u16, count: u32) -> (u32, u32) {
    let digits = (1..=9u32).filter(|&digit| free & (1 << digit) != 0);
    // `take` stops after `count`; the digits come out smallest first.
    let low = digits.clone().take(count as usize).sum();
    let high = digits.rev().take(count as usize).sum();
    (low, high)
}

/// Search state: each group's digits so far, their sum and its empty squares.
struct Solver<'a> {
    groups: &'a [Group],
    /// The groups each square belongs to; empty for squares outside every group.
    groups_of: Vec<Vec<usize>>,
    values: Vec<u8>,
    digits: Vec<u16>,
    sums: Vec<u32>,
    empty: Vec<u32>,
    budget: u32,
}

impl<'a> Solver<'a> {
    fn new(squares: usize, groups: &'a [Group], givens: &[u8], budget: u32) -> Self {
        let mut groups_of = vec![Vec::new(); squares];
        for (index, group) in groups.iter().enumerate() {
            for &square in &group.squares {
                groups_of[square].push(index);
            }
        }
        let mut solver = Self {
            groups,
            groups_of,
            values: vec![0; squares],
            digits: vec![0; groups.len()],
            sums: vec![0; groups.len()],
            empty: groups
                .iter()
                .map(|group| u32::try_from(group.squares.len()).unwrap_or(u32::MAX))
                .collect(),
            budget,
        };
        for (index, &digit) in givens.iter().enumerate().filter(|&(_, &digit)| digit != 0) {
            solver.place(index, digit);
        }
        solver
    }

    /// Of the digits in `free`, those that leave `group` able to reach its sum.
    fn reach_sum(&self, group: usize, free: u16) -> u16 {
        let Some(target) = self.groups[group].sum else {
            return free;
        };
        let (used, empty) = (self.digits[group], self.empty[group]);
        let left = target.saturating_sub(self.sums[group]);
        (1..=9u8)
            .filter(|&digit| free & (1 << digit) != 0 && u32::from(digit) <= left)
            .filter(|&digit| {
                // The group's other empty squares must be able to make up the rest.
                let rest = left - u32::from(digit);
                let (low, high) = sum_range(ALL_DIGITS & !(used | 1 << digit), empty - 1);
                (low..=high).contains(&rest)
            })
            .fold(0, |mask, digit| mask | 1 << digit)
    }

    /// Digits square `index` may take now (bit `d` for digit `d`).
    fn candidates(&self, index: usize) -> u16 {
        let groups = &self.groups_of[index];
        let used = groups
            .iter()
            .fold(0, |used, &group| used | self.digits[group]);
        groups.iter().fold(ALL_DIGITS & !used, |free, &group| {
            self.reach_sum(group, free)
        })
    }

    fn place(&mut self, index: usize, digit: u8) {
        self.values[index] = digit;
        for &group in &self.groups_of[index] {
            self.digits[group] |= 1 << digit;
            self.sums[group] += u32::from(digit);
            self.empty[group] -= 1;
        }
    }

    fn remove(&mut self, index: usize, digit: u8) {
        self.values[index] = 0;
        for &group in &self.groups_of[index] {
            self.digits[group] &= !(1u16 << digit);
            self.sums[group] -= u32::from(digit);
            self.empty[group] += 1;
        }
    }

    /// The empty square (in some group) with the fewest candidates; `None` when full.
    fn most_constrained(&self) -> Option<(usize, u16)> {
        let mut best: Option<(usize, u16)> = None;
        let open = (0..self.values.len())
            .filter(|&index| self.values[index] == 0 && !self.groups_of[index].is_empty());
        for index in open {
            let candidates = self.candidates(index);
            if best.is_none_or(|(_, fewest)| candidates.count_ones() < fewest.count_ones()) {
                best = Some((index, candidates));
                if candidates.count_ones() <= 1 {
                    break;
                }
            }
        }
        best
    }

    /// Collect solutions into `found` until it holds `limit` or the budget runs out.
    fn search(&mut self, limit: usize, found: &mut Vec<Vec<u8>>) {
        if self.budget == 0 {
            return;
        }
        self.budget -= 1;
        let Some((index, candidates)) = self.most_constrained() else {
            found.push(self.values.clone());
            return;
        };
        for digit in (1..=9u8).filter(|&digit| candidates & (1 << digit) != 0) {
            self.place(index, digit);
            self.search(limit, found);
            self.remove(index, digit);
            if found.len() >= limit || self.budget == 0 {
                return;
            }
        }
    }

    /// Fill every open square, trying digits in random order. Returns whether it worked.
    fn fill_random<R: Rng + ?Sized>(&mut self, rng: &mut R) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        let Some((index, candidates)) = self.most_constrained() else {
            return true;
        };
        let mut digits: Vec<u8> = (1..=9u8)
            .filter(|&digit| candidates & (1 << digit) != 0)
            .collect();
        digits.shuffle(rng);
        for digit in digits {
            self.place(index, digit);
            if self.fill_random(rng) {
                return true;
            }
            self.remove(index, digit);
        }
        false
    }
}

/// Up to `limit` solutions, or `None` if `budget` search nodes ran out before the count
/// settled. Squares outside every group stay 0.
///
/// # Arguments
///
/// * `squares` - How many squares the grid has.
/// * `groups` - The groups; a square may be in several.
/// * `givens` - A digit for each square, 0 where it is open.
/// * `limit` - Stop after this many solutions (2 is enough to test uniqueness).
/// * `budget` - Search nodes to visit at most.
pub(crate) fn solutions(
    squares: usize,
    groups: &[Group],
    givens: &[u8],
    limit: usize,
    budget: u32,
) -> Option<Vec<Vec<u8>>> {
    let mut found = Vec::with_capacity(limit);
    let mut solver = Solver::new(squares, groups, givens, budget);
    solver.search(limit, &mut found);
    (found.len() >= limit || solver.budget > 0).then_some(found)
}

/// A random filling of every square in some group, ignoring sums, or `None` if `budget`
/// search nodes were not enough.
pub(crate) fn random_fill<R: Rng + ?Sized>(
    squares: usize,
    groups: &[Group],
    budget: u32,
    rng: &mut R,
) -> Option<Vec<u8>> {
    let unsummed: Vec<Group> = groups
        .iter()
        .map(|group| Group {
            squares: group.squares.clone(),
            sum: None,
        })
        .collect();
    let mut solver = Solver::new(squares, &unsummed, &[], budget);
    solver.fill_random(rng).then_some(solver.values)
}

/// The givens that leave `solution` the only answer: while two solutions remain, give away
/// a square where they differ (each given rules one out, so this ends); when a count
/// runs out of `budget`, give away a random open square instead.
pub(crate) fn settle<R: Rng + ?Sized>(
    groups: &[Group],
    solution: &[u8],
    budget: u32,
    rng: &mut R,
) -> Vec<u8> {
    let squares = solution.len();
    let mut givens = vec![0; squares];
    loop {
        let square = match solutions(squares, groups, &givens, 2, budget).as_deref() {
            Some([first, second]) => (0..squares)
                .find(|&index| first[index] != second[index])
                .expect("two different solutions differ somewhere"),
            Some(_) => return givens,
            None => {
                let open: Vec<usize> = (0..squares)
                    .filter(|&index| givens[index] == 0 && solution[index] != 0)
                    .collect();
                *open
                    .choose(rng)
                    .expect("an unsettled puzzle has open squares")
            }
        };
        givens[square] = solution[square];
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn sum_ranges_use_the_smallest_and_largest_free_digits() {
        assert_eq!(sum_range(ALL_DIGITS, 2), (3, 17));
        assert_eq!(sum_range(ALL_DIGITS & !(1 << 1), 1), (2, 9));
        assert_eq!(sum_range(ALL_DIGITS, 0), (0, 0));
    }

    #[test]
    fn two_crossing_groups_with_sums_have_one_solution() {
        // Squares 0 and 1 add to 3 (1 and 2); squares 1 and 2 add to 10, so square 1 is 1
        // or 2 and square 2 is 9 or 8. Square 2 alone summing to 8 settles it.
        let groups = [
            Group {
                squares: vec![0, 1],
                sum: Some(3),
            },
            Group {
                squares: vec![1, 2],
                sum: Some(10),
            },
            Group {
                squares: vec![2],
                sum: Some(8),
            },
        ];

        let found = solutions(4, &groups, &[0; 4], 2, 1_000).expect("settled");

        assert_eq!(found, [vec![1, 2, 8, 0]], "square 3 is in no group");
    }

    #[test]
    fn random_fills_keep_every_group_distinct() {
        let rows: Vec<Group> = (0..3)
            .map(|row| Group {
                squares: (row * 3..row * 3 + 3).collect(),
                sum: None,
            })
            .chain((0..3).map(|column| Group {
                squares: vec![column, column + 3, column + 6],
                sum: None,
            }))
            .collect();

        let fill = random_fill(9, &rows, 1_000, &mut StdRng::seed_from_u64(2)).expect("fills");

        for group in &rows {
            let mut digits: Vec<u8> = group.squares.iter().map(|&s| fill[s]).collect();
            digits.sort_unstable();
            digits.dedup();
            assert_eq!(digits.len(), 3);
        }
    }
}
