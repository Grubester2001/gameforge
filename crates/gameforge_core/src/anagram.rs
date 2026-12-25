//! Anagram: seven scrambled letters hide a word that uses them all, plus many shorter
//! words. Find the seven-letter word to win; every other word adds to the score.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dictionary::{self, Commonness};

/// Letters in a puzzle.
pub const LETTERS: usize = 7;

/// Shortest word that counts.
pub const MIN_WORD: usize = 3;

/// Extra points for a word that uses every letter.
const FULL_BONUS: u32 = 5;

/// Shuffles tried before settling: letters such as "eeeeeee" may have no other order.
const SHUFFLE_TRIES: usize = 20;

/// Why a guess was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GuessError {
    /// The puzzle was given up, so no more words count.
    #[error("the answers have been shown")]
    Revealed,
    /// The word is shorter than three letters.
    #[error("words need at least three letters")]
    TooShort,
    /// The word needs a letter the puzzle lacks, or more copies of one than it has.
    #[error("that word needs letters you do not have")]
    WrongLetters,
    /// The word is not in the dictionary.
    #[error("not in the word list")]
    NotAWord,
    /// The word was already found.
    #[error("already found")]
    AlreadyFound,
}

/// A word the player found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// One of the puzzle's listed words, scoring `points`.
    Answer {
        /// Points the word scored.
        points: u32,
    },
    /// A rarer real word that is not listed, scoring `points` as a bonus.
    Bonus {
        /// Points the word scored.
        points: u32,
    },
}

/// How many of each letter a to z a word holds.
type LetterCounts = [u8; 26];

/// The letter counts of `word`, or `None` if it holds anything but lowercase a to z.
fn letter_counts(word: &[u8]) -> Option<LetterCounts> {
    let mut counts = [0u8; 26];
    for &byte in word {
        let slot = counts.get_mut(usize::from(byte.wrapping_sub(b'a')))?;
        *slot += 1;
    }
    Some(counts)
}

/// Whether a word with `needed` letters can be spelled from `available`.
fn fits(needed: &LetterCounts, available: &LetterCounts) -> bool {
    needed
        .iter()
        .zip(available)
        .all(|(need, have)| need <= have)
}

/// Points for a found word: one for three letters, one more per extra letter, and a bonus
/// for using all seven.
fn points(length: usize) -> u32 {
    // At most 7 letters, so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation)]
    let base = (length - MIN_WORD + 1) as u32;
    if length == LETTERS {
        base + FULL_BONUS
    } else {
        base
    }
}

/// One anagram puzzle.
#[derive(Debug, Serialize, Deserialize)]
pub struct Anagram {
    /// The letters in the order shown, lowercase.
    letters: [u8; LETTERS],
    /// How many of each letter the tiles hold, which no shuffle changes.
    counts: LetterCounts,
    /// Every common word the letters spell, shortest first, then alphabetical.
    answers: Vec<String>,
    /// For each answer, whether it has been found.
    found: Vec<bool>,
    /// For each answer, how many of its letters a hint has shown.
    shown: Vec<u8>,
    /// Rarer words found, in the order found.
    bonus: Vec<String>,
    score: u32,
    hints: u32,
    revealed: bool,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl Anagram {
    /// A puzzle picked by `seed`, with its letters scrambled.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::anagram::Anagram;
    ///
    /// let puzzle = Anagram::new(1);
    /// assert_eq!(puzzle.letters().len(), 7);
    /// assert!(puzzle.answers().iter().any(|word| word.len() == 7));
    /// ```
    ///
    /// # Panics
    ///
    /// Only if the built-in list of puzzle words were empty, which a test rules out.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let bases: Vec<&str> = dictionary::anagram_bases().collect();
        let base = bases
            .choose(&mut rng)
            .expect("the built-in list of anagram bases is not empty");
        Self::from_base(base, rng)
    }

    /// The puzzle hiding `base`, with letters scrambled by `rng`.
    fn from_base(base: &str, rng: StdRng) -> Self {
        let available = letter_counts(base.as_bytes()).expect("bases hold lowercase letters");
        let answers: Vec<String> = dictionary::words(Commonness::Common, MIN_WORD..=LETTERS)
            .filter(|word| {
                letter_counts(word.as_bytes()).is_some_and(|needed| fits(&needed, &available))
            })
            .map(str::to_owned)
            .collect();
        let mut letters = [0; LETTERS];
        letters.copy_from_slice(base.as_bytes());
        let mut puzzle = Self {
            letters,
            counts: available,
            found: vec![false; answers.len()],
            shown: vec![0; answers.len()],
            answers,
            bonus: Vec::new(),
            score: 0,
            hints: 0,
            revealed: false,
            rng,
        };
        puzzle.shuffle();
        puzzle
    }

    /// Mix the letters into a new order that does not spell a full answer.
    pub fn shuffle(&mut self) {
        let before = self.letters;
        for _ in 0..SHUFFLE_TRIES {
            self.letters.shuffle(&mut self.rng);
            let spells_answer = self
                .answers_of_length(LETTERS)
                .any(|(_, word)| word.as_bytes() == self.letters);
            if !spells_answer && self.letters != before {
                break;
            }
        }
    }

    /// The answers of `length` letters, with their indices.
    fn answers_of_length(&self, length: usize) -> impl Iterator<Item = (usize, &str)> {
        self.answers
            .iter()
            .enumerate()
            .filter(move |(_, word)| word.len() == length)
            .map(|(index, word)| (index, word.as_str()))
    }

    /// Try `word` (any letter case) as a find.
    ///
    /// # Errors
    ///
    /// A [`GuessError`] saying why the word does not count.
    pub fn guess(&mut self, word: &str) -> Result<Found, GuessError> {
        if self.revealed {
            return Err(GuessError::Revealed);
        }
        let word = word.trim().to_ascii_lowercase();
        if word.len() < MIN_WORD {
            return Err(GuessError::TooShort);
        }
        let fits_letters =
            letter_counts(word.as_bytes()).is_some_and(|needed| fits(&needed, &self.counts));
        if !fits_letters {
            return Err(GuessError::WrongLetters);
        }
        let points = points(word.len());
        if let Ok(index) = self.search(&word) {
            if self.found[index] {
                return Err(GuessError::AlreadyFound);
            }
            self.found[index] = true;
            self.score += points;
            return Ok(Found::Answer { points });
        }
        if self.bonus.contains(&word) {
            return Err(GuessError::AlreadyFound);
        }
        if dictionary::lookup(&word).is_none() {
            return Err(GuessError::NotAWord);
        }
        self.bonus.push(word);
        self.score += points;
        Ok(Found::Bonus { points })
    }

    /// Where `word` is among the answers, which are sorted by length, then alphabetically.
    fn search(&self, word: &str) -> Result<usize, usize> {
        self.answers
            .binary_search_by(|answer| (answer.len(), answer.as_str()).cmp(&(word.len(), word)))
    }

    /// Show one more letter of the shortest answer not yet found or fully shown. A hint
    /// that shows a whole word does not count it as found.
    ///
    /// # Returns
    ///
    /// The index of the answer that got a letter, or `None` when there is nothing left.
    pub fn hint(&mut self) -> Option<usize> {
        if self.revealed {
            return None;
        }
        let index = (0..self.answers.len()).find(|&index| {
            !self.found[index] && usize::from(self.shown[index]) < self.answers[index].len()
        })?;
        self.shown[index] += 1;
        self.hints += 1;
        Some(index)
    }

    /// Give up and show every answer.
    pub fn reveal(&mut self) {
        self.revealed = true;
    }

    /// The letters in the order shown, uppercase.
    #[must_use]
    pub fn letters(&self) -> [char; LETTERS] {
        self.letters
            .map(|letter| char::from(letter.to_ascii_uppercase()))
    }

    /// Every listed answer, shortest first, then alphabetical, in lowercase.
    #[must_use]
    pub fn answers(&self) -> &[String] {
        &self.answers
    }

    /// Whether answer `index` was found.
    #[must_use]
    pub fn is_found(&self, index: usize) -> bool {
        self.found[index]
    }

    /// How many leading letters of answer `index` the player may see: all of a found word
    /// or of every word once revealed, else as many as hints have shown.
    #[must_use]
    pub fn visible_letters(&self, index: usize) -> usize {
        if self.found[index] || self.revealed {
            self.answers[index].len()
        } else {
            usize::from(self.shown[index])
        }
    }

    /// Rarer words found, in the order found.
    #[must_use]
    pub fn bonus(&self) -> &[String] {
        &self.bonus
    }

    /// Answers found so far.
    #[must_use]
    pub fn found_count(&self) -> usize {
        self.found.iter().filter(|&&found| found).count()
    }

    /// Whether a word using every letter has been found.
    #[must_use]
    pub fn found_full_word(&self) -> bool {
        self.answers_of_length(LETTERS)
            .any(|(index, _)| self.found[index])
    }

    /// Whether every answer has been found.
    #[must_use]
    pub fn found_all(&self) -> bool {
        self.found.iter().all(|&found| found)
    }

    /// Points scored.
    #[must_use]
    pub const fn score(&self) -> u32 {
        self.score
    }

    /// Hints taken.
    #[must_use]
    pub const fn hints(&self) -> u32 {
        self.hints
    }

    /// Whether the player gave up and the answers are shown.
    #[must_use]
    pub const fn is_revealed(&self) -> bool {
        self.revealed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn puzzle(base: &str) -> Anagram {
        Anagram::from_base(base, StdRng::seed_from_u64(0))
    }

    #[test]
    fn answers_are_sorted_common_words_from_the_letters() {
        let puzzle = puzzle("parents");

        assert!(
            puzzle
                .answers()
                .is_sorted_by_key(|word| (word.len(), word.clone()))
        );
        for word in ["ant", "pears", "parents", "entraps"] {
            assert!(
                puzzle.answers().iter().any(|answer| answer == word),
                "{word}"
            );
        }
        assert!(!puzzle.answers().iter().any(|answer| answer == "peep"));
    }

    #[test]
    fn shuffling_never_shows_a_full_answer() {
        let mut puzzle = puzzle("parents");

        for _ in 0..50 {
            puzzle.shuffle();
            let shown: String = puzzle.letters().iter().collect::<String>().to_lowercase();
            assert!(
                !puzzle
                    .answers_of_length(LETTERS)
                    .any(|(_, word)| word == shown)
            );
        }
    }

    #[test]
    fn guesses_score_by_length_with_a_bonus_for_all_seven() {
        let mut puzzle = puzzle("parents");

        assert_eq!(puzzle.guess("ant"), Ok(Found::Answer { points: 1 }));
        assert_eq!(puzzle.guess(" Pears "), Ok(Found::Answer { points: 3 }));
        assert!(!puzzle.found_full_word());
        assert_eq!(puzzle.guess("PARENTS"), Ok(Found::Answer { points: 10 }));

        assert!(puzzle.found_full_word());
        assert_eq!(puzzle.score(), 14);
        assert_eq!(puzzle.found_count(), 3);
    }

    #[test]
    fn bad_guesses_are_refused_with_the_reason() {
        let mut puzzle = puzzle("parents");
        puzzle.guess("ant").expect("a listed word");

        assert_eq!(puzzle.guess("an"), Err(GuessError::TooShort));
        assert_eq!(puzzle.guess("apple"), Err(GuessError::WrongLetters));
        assert_eq!(puzzle.guess("ant's"), Err(GuessError::WrongLetters));
        assert_eq!(puzzle.guess("rtsp"), Err(GuessError::NotAWord));
        assert_eq!(puzzle.guess("ANT"), Err(GuessError::AlreadyFound));
        assert_eq!(puzzle.score(), 1);
    }

    #[test]
    fn rarer_real_words_count_as_bonus_words_once() {
        let mut puzzle = puzzle("parents");
        let rare = dictionary::words(Commonness::Rare, MIN_WORD..=LETTERS)
            .find(|word| {
                letter_counts(word.as_bytes())
                    .zip(letter_counts(b"parents"))
                    .is_some_and(|(needed, available)| fits(&needed, &available))
            })
            .expect("some rarer word fits");

        assert!(matches!(puzzle.guess(rare), Ok(Found::Bonus { .. })));
        assert_eq!(puzzle.guess(rare), Err(GuessError::AlreadyFound));
        assert_eq!(puzzle.bonus(), [rare]);
        assert_eq!(puzzle.found_count(), 0);
    }

    #[test]
    fn hints_show_letters_of_the_shortest_unfound_word() {
        let mut puzzle = puzzle("parents");
        let first = puzzle.answers()[0].clone();
        puzzle.guess(&first).expect("an answer");

        let index = puzzle.hint().expect("a hint");
        puzzle.hint();

        assert_eq!(index, 1);
        assert_eq!(puzzle.visible_letters(1), 2);
        assert_eq!(puzzle.visible_letters(2), 0);
        assert_eq!((puzzle.hints(), puzzle.is_found(1)), (2, false));
    }

    #[test]
    fn revealing_shows_everything_and_ends_guessing() {
        let mut puzzle = puzzle("parents");

        puzzle.reveal();

        assert_eq!(puzzle.visible_letters(5), puzzle.answers()[5].len());
        assert_eq!(puzzle.guess("ant"), Err(GuessError::Revealed));
        assert_eq!(puzzle.hint(), None);
    }

    #[test]
    fn every_seed_gives_a_full_puzzle() {
        for seed in 0..20 {
            let puzzle = Anagram::new(seed);
            assert!((15..=60).contains(&puzzle.answers().len()), "seed {seed}");
            assert!(puzzle.answers_of_length(LETTERS).next().is_some());
        }
    }
}
