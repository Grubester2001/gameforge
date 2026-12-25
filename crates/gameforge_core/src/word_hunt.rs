//! What the find-the-words games share: the list of words to find, the rarer words found
//! as bonus words, the score, and why a guess was refused.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::dictionary;

/// Shortest word that counts.
pub const MIN_WORD: usize = 3;

/// Why a guess was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GuessError {
    /// The puzzle or round has ended, so no more words count.
    #[error("the game is over")]
    Over,
    /// The word is shorter than three letters.
    #[error("words need at least three letters")]
    TooShort,
    /// The word cannot be made from the letters in play.
    #[error("that word cannot be made from these letters")]
    Unplayable,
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
    /// One of the listed words, scoring `points`.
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
pub(crate) type LetterCounts = [u8; 26];

/// The letter counts of `word`, or `None` if it holds anything but lowercase a to z.
pub(crate) fn letter_counts(word: &[u8]) -> Option<LetterCounts> {
    let mut counts = [0u8; 26];
    for &byte in word {
        let slot = counts.get_mut(usize::from(byte.wrapping_sub(b'a')))?;
        *slot += 1;
    }
    Some(counts)
}

/// Whether a word with `needed` letters can be spelled from `available`.
pub(crate) fn fits(needed: &LetterCounts, available: &LetterCounts) -> bool {
    needed
        .iter()
        .zip(available)
        .all(|(need, have)| need <= have)
}

/// A guess trimmed and lowercased.
///
/// # Errors
///
/// [`GuessError::TooShort`] for fewer than [`MIN_WORD`] letters.
pub(crate) fn normalize(word: &str) -> Result<String, GuessError> {
    let word = word.trim().to_ascii_lowercase();
    if word.len() < MIN_WORD {
        return Err(GuessError::TooShort);
    }
    Ok(word)
}

/// The words to find in one puzzle and what has been found so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordHunt {
    /// The listed words, shortest first, then alphabetical, in lowercase.
    answers: Vec<String>,
    /// For each answer, whether it has been found.
    found: Vec<bool>,
    /// Rarer words found, in the order found.
    bonus: Vec<String>,
    score: u32,
}

impl WordHunt {
    /// A hunt for `answers`, which must be sorted shortest first, then alphabetically.
    pub(crate) fn new(answers: Vec<String>) -> Self {
        debug_assert!(answers.is_sorted_by_key(|word| (word.len(), word.clone())));
        Self {
            found: vec![false; answers.len()],
            answers,
            bonus: Vec::new(),
            score: 0,
        }
    }

    /// Count `word` (lowercase, already known to be playable) as found for `points`.
    ///
    /// # Errors
    ///
    /// [`GuessError::AlreadyFound`] for a repeat, [`GuessError::NotAWord`] for a word that
    /// is neither listed nor in the dictionary.
    pub(crate) fn claim(&mut self, word: String, points: u32) -> Result<Found, GuessError> {
        if let Some(index) = self.index_of(&word) {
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

    /// Where `word` is among the answers.
    pub(crate) fn index_of(&self, word: &str) -> Option<usize> {
        self.answers
            .binary_search_by(|answer| (answer.len(), answer.as_str()).cmp(&(word.len(), word)))
            .ok()
    }

    /// Every listed word, shortest first, then alphabetical, in lowercase.
    #[must_use]
    pub fn answers(&self) -> &[String] {
        &self.answers
    }

    /// Whether answer `index` was found.
    #[must_use]
    pub fn is_found(&self, index: usize) -> bool {
        self.found[index]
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

    /// Whether every answer has been found.
    #[must_use]
    pub fn found_all(&self) -> bool {
        self.found.iter().all(|&found| found)
    }

    /// Points scored for answers and bonus words together.
    #[must_use]
    pub const fn score(&self) -> u32 {
        self.score
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunt() -> WordHunt {
        WordHunt::new(vec!["ant".into(), "tan".into(), "pant".into()])
    }

    #[test]
    fn listed_words_score_once() {
        let mut hunt = hunt();

        assert_eq!(hunt.claim("tan".into(), 1), Ok(Found::Answer { points: 1 }));
        assert_eq!(hunt.claim("tan".into(), 1), Err(GuessError::AlreadyFound));

        assert!(hunt.is_found(1));
        assert_eq!((hunt.found_count(), hunt.score()), (1, 1));
    }

    #[test]
    fn real_unlisted_words_are_bonus_words_and_others_are_refused() {
        let mut hunt = hunt();

        assert_eq!(hunt.claim("nap".into(), 1), Ok(Found::Bonus { points: 1 }));
        assert_eq!(hunt.claim("nap".into(), 1), Err(GuessError::AlreadyFound));
        assert_eq!(hunt.claim("tnp".into(), 1), Err(GuessError::NotAWord));

        assert_eq!(hunt.bonus(), ["nap"]);
        assert!(!hunt.found_all());
    }

    #[test]
    fn letter_counts_reject_other_characters() {
        let counts = letter_counts(b"abba").expect("letters");

        assert_eq!((counts[0], counts[1]), (2, 2));
        assert_eq!(letter_counts(b"it's"), None);
        assert!(fits(&letter_counts(b"ab").expect("letters"), &counts));
        assert!(!fits(&letter_counts(b"aaa").expect("letters"), &counts));
    }

    #[test]
    fn normalize_trims_lowercases_and_rejects_short_words() {
        assert_eq!(normalize("  Ant "), Ok("ant".to_owned()));
        assert_eq!(normalize("an"), Err(GuessError::TooShort));
    }
}
