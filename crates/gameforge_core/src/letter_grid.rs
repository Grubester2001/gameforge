//! Letter Grid: find words by chaining neighboring letter tiles, across, down or
//! diagonally, using each tile at most once per word, before the clock runs out.
//!
//! A `q` tile stands for "Qu", since English words almost never have a Q without a U.

use rand::SeedableRng;
use rand::distr::{Distribution, weighted::WeightedIndex};
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};

use crate::dictionary::{self, Commonness};
pub use crate::word_hunt::{Found, GuessError, MIN_WORD, WordHunt};
use crate::word_hunt::{LetterCounts, fits, letter_counts, normalize};

/// Side lengths the player can pick.
pub const SIZES: [usize; 2] = [4, 5];

/// Length of a round, in seconds.
pub const ROUND_SECONDS: f32 = 180.0;

/// Letters a to z with how often a tile shows each, roughly as common as in English
/// text, with H trimmed and the rarest letters raised a little so they still turn up.
const LETTER_WEIGHTS: [u16; 26] = [
    80, 15, 28, 42, 120, 22, 20, 40, 70, 3, 8, 40, 24, 70, 75, 19, 3, 60, 63, 90, 28, 10, 24, 3,
    20, 3,
];

/// Fewest common words a board must hold, by size, so every round has plenty to find.
const MIN_ANSWERS: [usize; 2] = [45, 90];

/// Boards tried before keeping the richest one found.
const BOARD_TRIES: usize = 40;

/// Share of the listed words' points a player needs to reach the goal, as a divisor.
const GOAL_SHARE: u32 = 5;

/// Least and most points the goal may ask for, so rich boards stay winnable in a round.
const GOAL_RANGE: (u32, u32) = (10, 40);

/// Points for a word of `length` letters: short words score one, long words much more.
#[must_use]
pub const fn points(length: usize) -> u32 {
    match length {
        0..=4 => 1,
        5 => 2,
        6 => 3,
        7 => 5,
        _ => 11,
    }
}

/// A square board of tiles, borrowed for searching.
#[derive(Debug, Clone, Copy)]
struct Board<'a> {
    size: usize,
    tiles: &'a [u8],
}

impl Board<'_> {
    /// The tiles touching `tile`, diagonals included.
    fn neighbors(&self, tile: usize) -> impl Iterator<Item = usize> + use<'_> {
        let (row, column) = (tile / self.size, tile % self.size);
        let size = self.size;
        (row.saturating_sub(1)..=(row + 1).min(size - 1))
            .flat_map(move |r| {
                (column.saturating_sub(1)..=(column + 1).min(size - 1)).map(move |c| r * size + c)
            })
            .filter(move |&other| other != tile)
    }

    /// The letters the board can spell, counting a Qu tile as both Q and U.
    fn letter_counts(&self) -> LetterCounts {
        let mut counts = [0u8; 26];
        for &tile in self.tiles {
            counts[usize::from(tile - b'a')] += 1;
            if tile == b'q' {
                counts[usize::from(b'u' - b'a')] += 1;
            }
        }
        counts
    }

    /// A chain of tiles spelling `word` (lowercase), if there is one.
    fn path(&self, word: &[u8]) -> Option<Vec<usize>> {
        let mut path = Vec::with_capacity(word.len());
        for start in 0..self.tiles.len() {
            if self.extend(start, word, 0, &mut path) {
                return Some(path);
            }
        }
        None
    }

    /// Depth-first search: whether `word` continues from `tile`, with the tiles used so far
    /// in `path` (at most 25 tiles, so a linear `contains` beats a set).
    fn extend(&self, tile: usize, word: &[u8], path_bytes: usize, path: &mut Vec<usize>) -> bool {
        let letter = self.tiles[tile];
        let rest = &word[path_bytes..];
        let used = if letter == b'q' { 2 } else { 1 };
        let matches = match letter {
            b'q' => rest.starts_with(b"qu"),
            _ => rest.first() == Some(&letter),
        };
        if !matches || path.contains(&tile) {
            return false;
        }
        path.push(tile);
        if path_bytes + used == word.len() {
            return true;
        }
        let found = self
            .neighbors(tile)
            .any(|next| self.extend(next, word, path_bytes + used, path));
        if !found {
            path.pop();
        }
        found
    }

    /// Every common word on the board, shortest first, then alphabetical.
    fn answers(&self) -> Vec<String> {
        let available = self.letter_counts();
        let longest = (self.tiles.len() * 2).min(dictionary::MAX_LENGTH);
        dictionary::words(Commonness::Common, MIN_WORD..=longest)
            .filter(|word| {
                letter_counts(word.as_bytes()).is_some_and(|needed| fits(&needed, &available))
                    && self.path(word.as_bytes()).is_some()
            })
            .map(str::to_owned)
            .collect()
    }
}

/// One round of Letter Grid.
#[derive(Debug, Serialize, Deserialize)]
pub struct LetterGrid {
    size: usize,
    /// The tiles row by row, lowercase; `q` shows as "Qu".
    tiles: Vec<u8>,
    hunt: WordHunt,
    /// Points that reach the goal.
    goal: u32,
    /// Seconds played.
    elapsed: f32,
    over: bool,
    hints: u32,
}

impl LetterGrid {
    /// A board of `size` x `size` tiles picked by `seed`, holding plenty of words.
    ///
    /// # Arguments
    ///
    /// * `size` - Side length, clamped to [`SIZES`].
    /// * `seed` - Selects the letters.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::letter_grid::LetterGrid;
    ///
    /// let round = LetterGrid::new(4, 1);
    /// assert_eq!(round.tiles().len(), 16);
    /// assert!(round.hunt().answers().len() >= 45);
    /// ```
    ///
    /// # Panics
    ///
    /// Never: the built-in letter weights are all positive.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        let size = size.clamp(SIZES[0], SIZES[SIZES.len() - 1]);
        let wanted = MIN_ANSWERS[size - SIZES[0]];
        let mut rng = StdRng::seed_from_u64(seed);
        let letters = WeightedIndex::new(LETTER_WEIGHTS).expect("the letter weights are positive");
        let mut best: Option<(Vec<u8>, Vec<String>)> = None;
        for _ in 0..BOARD_TRIES {
            let tiles: Vec<u8> = (0..size * size)
                .map(|_| {
                    // At most 25, so the index fits in a byte.
                    #[allow(clippy::cast_possible_truncation)]
                    let letter = letters.sample(&mut rng) as u8;
                    b'a' + letter
                })
                .collect();
            let answers = Board {
                size,
                tiles: &tiles,
            }
            .answers();
            let enough = answers.len() >= wanted;
            if best
                .as_ref()
                .is_none_or(|(_, kept)| answers.len() > kept.len())
            {
                best = Some((tiles, answers));
            }
            if enough {
                break;
            }
        }
        let (tiles, answers) = best.expect("at least one board is tried");
        let total: u32 = answers.iter().map(|word| points(word.len())).sum();
        Self {
            size,
            tiles,
            hunt: WordHunt::new(answers),
            goal: (total / GOAL_SHARE).clamp(GOAL_RANGE.0, GOAL_RANGE.1),
            elapsed: 0.0,
            over: false,
            hints: 0,
        }
    }

    fn board(&self) -> Board<'_> {
        Board {
            size: self.size,
            tiles: &self.tiles,
        }
    }

    /// The tiles spelling `word` (any case), in order, if the board holds it.
    #[must_use]
    pub fn path(&self, word: &str) -> Option<Vec<usize>> {
        self.board()
            .path(word.trim().to_ascii_lowercase().as_bytes())
    }

    /// Whether tiles `a` and `b` touch, diagonals included.
    #[must_use]
    pub fn are_neighbors(&self, a: usize, b: usize) -> bool {
        self.board().neighbors(a).any(|tile| tile == b)
    }

    /// The word a chain of tiles spells, in lowercase.
    #[must_use]
    pub fn spell(&self, path: &[usize]) -> String {
        path.iter()
            .map(|&tile| match self.tiles[tile] {
                b'q' => "qu",
                letter => {
                    // Index into a static alphabet so each letter is a `&'static str`.
                    const ALPHABET: &str = "abcdefghijklmnopqrstuvwxyz";
                    let index = usize::from(letter - b'a');
                    &ALPHABET[index..=index]
                }
            })
            .collect()
    }

    /// Try `word` (any letter case) as a find.
    ///
    /// # Errors
    ///
    /// A [`GuessError`] saying why the word does not count: [`GuessError::Unplayable`]
    /// when no chain of tiles spells it.
    pub fn guess(&mut self, word: &str) -> Result<Found, GuessError> {
        if self.over {
            return Err(GuessError::Over);
        }
        let word = normalize(word)?;
        if self.board().path(word.as_bytes()).is_none() {
            return Err(GuessError::Unplayable);
        }
        let points = points(word.len());
        self.hunt.claim(word, points)
    }

    /// The first two tiles of the shortest listed word not yet found.
    pub fn hint(&mut self) -> Option<[usize; 2]> {
        if self.over {
            return None;
        }
        let answers = self.hunt.answers();
        let index = (0..answers.len()).find(|&index| !self.hunt.is_found(index))?;
        let path = self.board().path(answers[index].as_bytes())?;
        self.hints += 1;
        Some([path[0], path[1]])
    }

    /// Let `seconds` of play pass, ending the round when the clock runs out.
    pub fn tick(&mut self, seconds: f32) {
        if !self.over {
            self.elapsed += seconds;
            self.over = self.elapsed >= ROUND_SECONDS || self.hunt.found_all();
        }
    }

    /// End the round now, showing every word.
    pub fn end(&mut self) {
        self.over = true;
    }

    /// Seconds left on the clock.
    #[must_use]
    pub fn remaining(&self) -> f32 {
        (ROUND_SECONDS - self.elapsed).max(0.0)
    }

    /// The tiles row by row, lowercase; `q` stands for "Qu".
    #[must_use]
    pub fn tiles(&self) -> &[u8] {
        &self.tiles
    }

    /// The board's side length.
    #[must_use]
    pub const fn size(&self) -> usize {
        self.size
    }

    /// The words to find, what has been found, and the score.
    #[must_use]
    pub const fn hunt(&self) -> &WordHunt {
        &self.hunt
    }

    /// Points that reach the goal: a fifth of what the listed words are worth, kept
    /// between 10 and 40.
    #[must_use]
    pub const fn goal(&self) -> u32 {
        self.goal
    }

    /// Whether the score has reached the goal.
    #[must_use]
    pub const fn reached_goal(&self) -> bool {
        self.hunt.score() >= self.goal
    }

    /// Whether the round has ended.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        self.over
    }

    /// Hints taken.
    #[must_use]
    pub const fn hints(&self) -> u32 {
        self.hints
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 4x4 round with these rows and its words listed.
    fn round(rows: [&str; 4]) -> LetterGrid {
        let tiles: Vec<u8> = rows.concat().into_bytes();
        let answers = Board {
            size: 4,
            tiles: &tiles,
        }
        .answers();
        LetterGrid {
            size: 4,
            tiles,
            hunt: WordHunt::new(answers),
            goal: 10,
            elapsed: 0.0,
            over: false,
            hints: 0,
        }
    }

    fn sample() -> LetterGrid {
        // c a t s
        // o r e d
        // q n i p
        // x l m b
        round(["cats", "ored", "qnip", "xlmb"])
    }

    #[test]
    fn neighbors_include_diagonals_and_stop_at_edges() {
        let grid = sample();
        let board = grid.board();

        let mut corner: Vec<usize> = board.neighbors(0).collect();
        let mut middle: Vec<usize> = board.neighbors(5).collect();
        corner.sort_unstable();
        middle.sort_unstable();

        assert_eq!(corner, [1, 4, 5]);
        assert_eq!(middle, [0, 1, 2, 4, 6, 8, 9, 10]);
    }

    #[test]
    fn paths_follow_neighbors_and_use_each_tile_once() {
        let grid = sample();

        assert_eq!(grid.path("cat"), Some(vec![0, 1, 2]));
        assert_eq!(grid.path("CORE"), Some(vec![0, 4, 5, 6]));
        assert_eq!(grid.path("cats"), Some(vec![0, 1, 2, 3]));
        // C and S do not touch.
        assert_eq!(grid.path("sac"), None);
        // Only one A on the board.
        assert_eq!(grid.path("tata"), None);
    }

    #[test]
    fn a_qu_tile_spells_two_letters() {
        // q i t x
        // e a x x
        let grid = round(["qitx", "eaxx", "xxxx", "xxxx"]);

        assert_eq!(grid.path("quit"), Some(vec![0, 1, 2]));
        assert_eq!(grid.path("qit"), None, "the tile is Qu, not Q");
        assert_eq!(grid.path("quiet"), None, "E does not touch T");
        assert_eq!(grid.spell(&[0, 1, 2]), "quit");
    }

    #[test]
    fn listed_words_are_all_on_the_board() {
        let grid = sample();

        assert!(grid.hunt().answers().iter().any(|word| word == "core"));
        assert!(
            grid.hunt()
                .answers()
                .iter()
                .all(|word| grid.path(word).is_some())
        );
    }

    #[test]
    fn guesses_score_by_length_and_refuse_off_board_words() {
        let mut grid = sample();

        assert_eq!(grid.guess("cat"), Ok(Found::Answer { points: 1 }));
        assert_eq!(grid.guess("Cored"), Ok(Found::Answer { points: 2 }));
        assert_eq!(grid.guess("sac"), Err(GuessError::Unplayable));
        assert_eq!(grid.guess("ca"), Err(GuessError::TooShort));
        assert_eq!(grid.guess("cat"), Err(GuessError::AlreadyFound));

        assert_eq!(grid.hunt().score(), 3);
    }

    #[test]
    fn the_clock_ends_the_round() {
        let mut grid = sample();

        grid.tick(ROUND_SECONDS - 1.0);
        assert!(!grid.is_over());
        assert!((grid.remaining() - 1.0).abs() < 1e-3);
        grid.tick(2.0);

        assert!(grid.is_over());
        assert_eq!(grid.remaining(), 0.0);
        assert_eq!(grid.guess("cat"), Err(GuessError::Over));
        assert_eq!(grid.hint(), None);
    }

    #[test]
    fn hints_point_at_the_start_of_an_unfound_word() {
        let mut grid = sample();
        let first = grid.hunt().answers()[0].clone();
        let path = grid.path(&first).expect("on the board");

        assert_eq!(grid.hint(), Some([path[0], path[1]]));
        assert_eq!(grid.hints(), 1);
    }

    #[test]
    fn spelling_a_chain_gives_its_word() {
        let grid = sample();

        assert_eq!(grid.spell(&[0, 4, 5, 6]), "core");
        assert!(grid.are_neighbors(0, 5));
        assert!(!grid.are_neighbors(0, 2));
    }

    #[test]
    fn new_boards_hold_enough_words_with_a_reachable_goal() {
        for size in SIZES {
            for seed in 0..4 {
                let grid = LetterGrid::new(size, seed);
                assert_eq!(grid.tiles().len(), size * size);
                assert!(grid.hunt().answers().len() >= MIN_ANSWERS[size - SIZES[0]] / 2);
                assert!((GOAL_RANGE.0..=GOAL_RANGE.1).contains(&grid.goal()));
            }
        }
    }
}
