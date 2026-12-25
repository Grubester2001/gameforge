//! Anagram: seven scrambled letters hide a word that uses them all, plus many shorter
//! words. Find the seven-letter word to win; every other word adds to the score.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use serde::{Deserialize, Serialize};

use crate::dictionary::{self, Commonness};
pub use crate::word_hunt::{Found, GuessError, MIN_WORD, WordHunt};
use crate::word_hunt::{LetterCounts, fits, letter_counts, normalize};

/// Letters in a puzzle.
pub const LETTERS: usize = 7;

/// Extra points for a word that uses every letter.
const FULL_BONUS: u32 = 5;

/// Shuffles tried before settling: letters such as "eeeeeee" may have no other order.
const SHUFFLE_TRIES: usize = 20;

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
    /// Every common word the letters spell, and what has been found.
    hunt: WordHunt,
    /// For each answer, how many of its letters a hint has shown.
    shown: Vec<u8>,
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
    /// assert!(puzzle.hunt().answers().iter().any(|word| word.len() == 7));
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
            shown: vec![0; answers.len()],
            hunt: WordHunt::new(answers),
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
        self.hunt
            .answers()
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
            return Err(GuessError::Over);
        }
        let word = normalize(word)?;
        let fits_letters =
            letter_counts(word.as_bytes()).is_some_and(|needed| fits(&needed, &self.counts));
        if !fits_letters {
            return Err(GuessError::Unplayable);
        }
        let points = points(word.len());
        self.hunt.claim(word, points)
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
        let answers = self.hunt.answers();
        let index = (0..answers.len()).find(|&index| {
            !self.hunt.is_found(index) && usize::from(self.shown[index]) < answers[index].len()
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

    /// The words to find, what has been found, and the score.
    #[must_use]
    pub const fn hunt(&self) -> &WordHunt {
        &self.hunt
    }

    /// How many leading letters of answer `index` the player may see: all of a found word
    /// or of every word once revealed, else as many as hints have shown.
    #[must_use]
    pub fn visible_letters(&self, index: usize) -> usize {
        if self.hunt.is_found(index) || self.revealed {
            self.hunt.answers()[index].len()
        } else {
            usize::from(self.shown[index])
        }
    }

    /// Whether a word using every letter has been found.
    #[must_use]
    pub fn found_full_word(&self) -> bool {
        self.answers_of_length(LETTERS)
            .any(|(index, _)| self.hunt.is_found(index))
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
                .hunt()
                .answers()
                .is_sorted_by_key(|word| (word.len(), word.clone()))
        );
        for word in ["ant", "pears", "parents", "entraps"] {
            assert!(
                puzzle.hunt().answers().iter().any(|answer| answer == word),
                "{word}"
            );
        }
        assert!(
            !puzzle
                .hunt()
                .answers()
                .iter()
                .any(|answer| answer == "peep")
        );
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
        assert_eq!(puzzle.hunt().score(), 14);
        assert_eq!(puzzle.hunt().found_count(), 3);
    }

    #[test]
    fn bad_guesses_are_refused_with_the_reason() {
        let mut puzzle = puzzle("parents");
        puzzle.guess("ant").expect("a listed word");

        assert_eq!(puzzle.guess("an"), Err(GuessError::TooShort));
        assert_eq!(puzzle.guess("apple"), Err(GuessError::Unplayable));
        assert_eq!(puzzle.guess("ant's"), Err(GuessError::Unplayable));
        assert_eq!(puzzle.guess("rtsp"), Err(GuessError::NotAWord));
        assert_eq!(puzzle.guess("ANT"), Err(GuessError::AlreadyFound));
        assert_eq!(puzzle.hunt().score(), 1);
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
        assert_eq!(puzzle.hunt().bonus(), [rare]);
        assert_eq!(puzzle.hunt().found_count(), 0);
    }

    #[test]
    fn hints_show_letters_of_the_shortest_unfound_word() {
        let mut puzzle = puzzle("parents");
        let first = puzzle.hunt().answers()[0].clone();
        puzzle.guess(&first).expect("an answer");

        let index = puzzle.hint().expect("a hint");
        puzzle.hint();

        assert_eq!(index, 1);
        assert_eq!(puzzle.visible_letters(1), 2);
        assert_eq!(puzzle.visible_letters(2), 0);
        assert_eq!((puzzle.hints(), puzzle.hunt().is_found(1)), (2, false));
    }

    #[test]
    fn revealing_shows_everything_and_ends_guessing() {
        let mut puzzle = puzzle("parents");

        puzzle.reveal();

        assert_eq!(puzzle.visible_letters(5), puzzle.hunt().answers()[5].len());
        assert_eq!(puzzle.guess("ant"), Err(GuessError::Over));
        assert_eq!(puzzle.hint(), None);
    }

    #[test]
    fn every_seed_gives_a_full_puzzle() {
        for seed in 0..20 {
            let puzzle = Anagram::new(seed);
            assert!(
                (15..=60).contains(&puzzle.hunt().answers().len()),
                "seed {seed}"
            );
            assert!(puzzle.answers_of_length(LETTERS).next().is_some());
        }
    }
}
