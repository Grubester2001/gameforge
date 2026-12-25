//! Word Search puzzles: themed words hidden in a letter grid across, down and diagonally,
//! forward or backward, found by selecting a word from its first letter to its last.

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use crate::hangman::{BuiltInText, CATEGORIES};

/// A grid cell as (row, column).
pub type Cell = (usize, usize);

/// The eight directions a word can run, as (row step, column step).
const DIRECTIONS: [(isize, isize); 8] = [
    (0, 1),
    (0, -1),
    (1, 0),
    (-1, 0),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Random spots tried for each word before giving up on it.
const PLACEMENT_TRIES: usize = 400;

/// Puzzle size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Size {
    /// 10 by 10 with 8 words.
    #[default]
    Small,
    /// 13 by 13 with 12 words.
    Medium,
    /// 16 by 16 with 16 words.
    Large,
}

impl Size {
    /// Every size, smallest first.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// Rows and columns in the square grid.
    #[must_use]
    pub const fn side(self) -> usize {
        match self {
            Self::Small => 10,
            Self::Medium => 13,
            Self::Large => 16,
        }
    }

    /// Words hidden in the grid.
    #[must_use]
    pub const fn words(self) -> usize {
        match self {
            Self::Small => 8,
            Self::Medium => 12,
            Self::Large => 16,
        }
    }

    /// Display name, such as "Small".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }
}

/// A hidden word and where it lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// The word, in capital letters.
    #[serde(deserialize_with = "crate::hangman::saved_word")]
    pub word: BuiltInText,
    /// Its first letter.
    pub start: Cell,
    /// Its last letter.
    pub end: Cell,
}

/// A Word Search puzzle in progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordSearch {
    side: usize,
    /// Letters row by row.
    letters: Vec<u8>,
    #[serde(deserialize_with = "crate::hangman::saved_category_name")]
    theme: BuiltInText,
    words: Vec<Placement>,
    /// Where each word was found, from the player's selection.
    found: Vec<Option<(Cell, Cell)>>,
}

/// The step from `from` to `to` when they lie on one straight line, with the cell count.
#[allow(clippy::cast_possible_wrap)] // grid coordinates are tiny, so `as isize` never wraps
fn line(from: Cell, to: Cell) -> Option<((isize, isize), usize)> {
    let rows = to.0 as isize - from.0 as isize;
    let columns = to.1 as isize - from.1 as isize;
    if rows != 0 && columns != 0 && rows.abs() != columns.abs() {
        return None;
    }
    let length = rows.abs().max(columns.abs());
    Some(((rows.signum(), columns.signum()), length.unsigned_abs() + 1))
}

impl WordSearch {
    /// Generate a puzzle of `size` from a random theme.
    ///
    /// # Arguments
    ///
    /// * `size` - Grid size and word count.
    /// * `seed` - Seed for the theme, the words, their places and the filler letters.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::word_search::{Size, WordSearch};
    ///
    /// let puzzle = WordSearch::new(Size::Small, 3);
    /// assert_eq!(puzzle.side(), 10);
    /// assert_eq!(puzzle.words().len(), 8);
    /// ```
    #[must_use]
    pub fn new(size: Size, seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let edge = size.side();
        loop {
            let theme = &CATEGORIES[rng.random_range(0..CATEGORIES.len())];
            let mut candidates: Vec<&'static str> = theme
                .words
                .iter()
                .copied()
                .filter(|word| !word.contains(' ') && word.len() <= edge)
                .collect();
            candidates.shuffle(&mut rng);
            let mut letters = vec![0_u8; edge * edge];
            let mut words = Vec::with_capacity(size.words());
            for word in candidates {
                if words.len() == size.words() {
                    break;
                }
                if let Some(placement) = place(&mut letters, edge, word, &mut rng) {
                    words.push(placement);
                }
            }
            // A theme with too few words that fit tries again with another.
            if words.len() < size.words() {
                continue;
            }
            for letter in letters.iter_mut().filter(|letter| **letter == 0) {
                *letter = b'A' + rng.random_range(0..26_u8);
            }
            words.sort_unstable_by_key(|placement| placement.word);
            return Self {
                side: edge,
                letters,
                theme: theme.name,
                found: vec![None; words.len()],
                words,
            };
        }
    }

    /// Try to select the line from `from` to `to` (in either order).
    ///
    /// # Returns
    ///
    /// The index of the word found, or `None` when the cells are not in a straight line or
    /// do not spell a word still to be found, forward or backward.
    pub fn select(&mut self, from: Cell, to: Cell) -> Option<usize> {
        let spelled = self.spell(from, to)?;
        let index = (0..self.words.len()).find(|&index| {
            let word = self.words[index].word.as_bytes();
            self.found[index].is_none()
                && word.len() == spelled.len()
                && (word == spelled.as_slice() || word.iter().eq(spelled.iter().rev()))
        })?;
        self.found[index] = Some((from, to));
        Some(index)
    }

    /// The letters from `from` to `to`, or `None` off a straight line or off the grid.
    fn spell(&self, from: Cell, to: Cell) -> Option<Vec<u8>> {
        if from.0.max(from.1).max(to.0).max(to.1) >= self.side {
            return None;
        }
        let (direction, length) = line(from, to)?;
        Some(
            (0..length)
                .map(|step| {
                    // Every cell lies between `from` and `to`, so it is on the grid.
                    let (row, column) = advance(from, direction, step);
                    self.letters[row * self.side + column]
                })
                .collect(),
        )
    }

    /// Rows (and columns) in the grid.
    #[must_use]
    pub const fn side(&self) -> usize {
        self.side
    }

    /// The letter at `cell`.
    #[must_use]
    pub fn letter(&self, (row, column): Cell) -> char {
        char::from(self.letters[row * self.side + column])
    }

    /// The theme all the words share, such as "Animals".
    #[must_use]
    pub const fn theme(&self) -> &'static str {
        self.theme
    }

    /// The hidden words in alphabetical order. Show only the words; the places are answers.
    #[must_use]
    pub fn words(&self) -> &[Placement] {
        &self.words
    }

    /// Where word `index` was found, or `None` if it has not been.
    #[must_use]
    pub fn found(&self, index: usize) -> Option<(Cell, Cell)> {
        self.found[index]
    }

    /// Words found so far.
    #[must_use]
    pub fn found_count(&self) -> usize {
        self.found.iter().flatten().count()
    }

    /// The first letter of a word still to find, or `None` once every word is found.
    #[must_use]
    pub fn hint(&self) -> Option<Cell> {
        self.words
            .iter()
            .zip(&self.found)
            .find(|(_, found)| found.is_none())
            .map(|(placement, _)| placement.start)
    }

    /// Whether every word has been found.
    #[must_use]
    pub fn is_solved(&self) -> bool {
        self.found.iter().all(Option::is_some)
    }

    /// Whether `from` and `to` lie on one of the eight lines a word can follow.
    #[must_use]
    pub fn is_line(from: Cell, to: Cell) -> bool {
        line(from, to).is_some()
    }
}

/// The cell `steps` steps from `cell` in `direction`.
#[allow(clippy::cast_possible_wrap)] // a word is at most 16 letters
const fn advance((row, column): Cell, direction: (isize, isize), steps: usize) -> Cell {
    let steps = steps as isize;
    (
        row.wrapping_add_signed(direction.0 * steps),
        column.wrapping_add_signed(direction.1 * steps),
    )
}

/// Write `word` somewhere it fits (crossing only matching letters) and return its place.
fn place(
    letters: &mut [u8],
    side: usize,
    word: &'static str,
    rng: &mut StdRng,
) -> Option<Placement> {
    let bytes = word.as_bytes();
    let reach = bytes.len() - 1;
    for _ in 0..PLACEMENT_TRIES {
        let direction = DIRECTIONS[rng.random_range(0..DIRECTIONS.len())];
        // Starts that keep the whole word on the grid in this direction.
        let range = |step: isize| match step {
            1 => 0..side - reach,
            -1 => reach..side,
            _ => 0..side,
        };
        let start = (
            rng.random_range(range(direction.0)),
            rng.random_range(range(direction.1)),
        );
        let cells: Vec<usize> = (0..bytes.len())
            .map(|step| {
                let (row, column) = advance(start, direction, step);
                row * side + column
            })
            .collect();
        let fits = cells
            .iter()
            .zip(bytes)
            .all(|(&cell, &letter)| letters[cell] == 0 || letters[cell] == letter);
        if fits {
            for (&cell, &letter) in cells.iter().zip(bytes) {
                letters[cell] = letter;
            }
            let end = cells[reach];
            return Some(Placement {
                word,
                start,
                end: (end / side, end % side),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_points_at_a_word_still_to_find() {
        let mut puzzle = WordSearch::new(Size::Small, 4);
        let first = puzzle.words()[0];

        assert_eq!(puzzle.hint(), Some(first.start));
        assert_eq!(puzzle.select(first.start, first.end), Some(0));
        assert_eq!(puzzle.hint(), Some(puzzle.words()[1].start));
    }

    #[test]
    fn every_size_hides_every_word_where_it_says() {
        for size in Size::ALL {
            for seed in 0..20 {
                let mut puzzle = WordSearch::new(size, seed);

                assert_eq!(puzzle.words().len(), size.words());
                assert!(puzzle.letters.iter().all(u8::is_ascii_uppercase));
                for placement in puzzle.words().to_vec() {
                    let spelled = puzzle.spell(placement.start, placement.end);
                    assert_eq!(spelled.as_deref(), Some(placement.word.as_bytes()));
                    assert!(puzzle.select(placement.start, placement.end).is_some());
                }
                assert!(puzzle.is_solved());
            }
        }
    }

    #[test]
    fn words_can_be_selected_backward_but_only_once() {
        let mut puzzle = WordSearch::new(Size::Medium, 5);
        let first = puzzle.words()[0];

        assert_eq!(puzzle.select(first.end, first.start), Some(0));
        assert_eq!(puzzle.found(0), Some((first.end, first.start)));
        assert_eq!(puzzle.select(first.start, first.end), None);
        assert_eq!(puzzle.found_count(), 1);
    }

    #[test]
    fn crooked_or_wrong_selections_find_nothing() {
        let mut puzzle = WordSearch::new(Size::Small, 9);

        assert_eq!(puzzle.select((0, 0), (1, 3)), None);
        assert_eq!(puzzle.select((0, 0), (0, 40)), None);
        assert!(!WordSearch::is_line((0, 0), (2, 1)));
        assert!(WordSearch::is_line((4, 4), (1, 7)));
        assert_eq!(puzzle.found_count(), 0);
    }

    #[test]
    fn all_eight_directions_appear() {
        let mut seen = [false; 8];
        for seed in 0..40 {
            for placement in WordSearch::new(Size::Large, seed).words() {
                let (step, _) = line(placement.start, placement.end).expect("straight");
                if let Some(index) = DIRECTIONS.iter().position(|&known| known == step) {
                    seen[index] = true;
                }
            }
        }
        assert_eq!(seen, [true; 8]);
    }
}
