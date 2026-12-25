//! The built-in English word lists used by the word games, from SCOWL (see
//! `data/words/README.md` for the source, license and format).
//!
//! Each list is stored as one line per word length with the words run together, so a
//! lookup binary-searches fixed-width slices of the embedded text: no parsing at startup,
//! no allocation and no extra memory beyond the text itself.

use std::sync::LazyLock;

/// Shortest word in the lists.
pub const MIN_LENGTH: usize = 3;

/// Longest word in the lists.
pub const MAX_LENGTH: usize = 10;

/// How well known a word is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Commonness {
    /// An everyday word most players know.
    Common,
    /// A real but rarer word.
    Rare,
}

/// `include_str!` copies the file into the program when it is compiled, like reading it
/// into a constant string.
const COMMON: &str = include_str!("../data/words/common.txt");
const RARE: &str = include_str!("../data/words/extra.txt");
const ANAGRAM_BASES: &str = include_str!("../data/words/anagram_bases.txt");

/// Lines in a packed list: one per word length.
const LENGTHS: usize = MAX_LENGTH - MIN_LENGTH + 1;

/// A packed list cut into its lines, found once on first use (like a module-level cache in
/// Python) so a lookup never rescans the text for line breaks.
fn cut(list: &'static str) -> [&'static str; LENGTHS] {
    let mut lines = list.lines();
    std::array::from_fn(|_| lines.next().unwrap_or_default())
}

static COMMON_LINES: LazyLock<[&str; LENGTHS]> = LazyLock::new(|| cut(COMMON));
static RARE_LINES: LazyLock<[&str; LENGTHS]> = LazyLock::new(|| cut(RARE));

/// The lines of the list for `commonness`.
fn lines(commonness: Commonness) -> &'static [&'static str; LENGTHS] {
    match commonness {
        Commonness::Common => &COMMON_LINES,
        Commonness::Rare => &RARE_LINES,
    }
}

/// The words of one length in a packed list, as one run-together string.
fn words_of_length(commonness: Commonness, length: usize) -> &'static str {
    length
        .checked_sub(MIN_LENGTH)
        .and_then(|index| lines(commonness).get(index))
        .copied()
        .unwrap_or_default()
}

/// The fixed-width words of a packed line, in order.
///
/// `as_bytes` and back is free: the lists hold only ASCII letters, so every `length`-byte
/// slice is valid text.
fn split(line: &'static str, length: usize) -> impl ExactSizeIterator<Item = &'static str> {
    (0..line.len() / length).map(move |index| &line[index * length..(index + 1) * length])
}

/// Whether the list for `commonness` holds `word` (lowercase).
fn holds(commonness: Commonness, word: &str) -> bool {
    let length = word.len();
    let line = words_of_length(commonness, length);
    let (mut low, mut high) = (0, line.len() / length.max(1));
    while low < high {
        let middle = low.midpoint(high);
        match line[middle * length..(middle + 1) * length].cmp(word) {
            std::cmp::Ordering::Less => low = middle + 1,
            std::cmp::Ordering::Greater => high = middle,
            std::cmp::Ordering::Equal => return true,
        }
    }
    false
}

/// Look `word` up in the lists.
///
/// # Arguments
///
/// * `word` - The word in lowercase letters a to z.
///
/// # Returns
///
/// How well known the word is, or `None` when it is not in the lists.
///
/// # Examples
///
/// ```
/// use gameforge_core::dictionary::{Commonness, lookup};
///
/// assert_eq!(lookup("garden"), Some(Commonness::Common));
/// assert_eq!(lookup("zzzz"), None);
/// ```
#[must_use]
pub fn lookup(word: &str) -> Option<Commonness> {
    if holds(Commonness::Common, word) {
        Some(Commonness::Common)
    } else if holds(Commonness::Rare, word) {
        Some(Commonness::Rare)
    } else {
        None
    }
}

/// Every word of `commonness` whose length is in `lengths`, shortest first and
/// alphabetical within a length.
pub fn words(
    commonness: Commonness,
    lengths: std::ops::RangeInclusive<usize>,
) -> impl Iterator<Item = &'static str> {
    lengths.flat_map(move |length| split(words_of_length(commonness, length), length))
}

/// The seven-letter words that make good anagram puzzles: well known, with 15 to 60 common
/// words hidden in their letters.
pub fn anagram_bases() -> impl ExactSizeIterator<Item = &'static str> {
    split(ANAGRAM_BASES.trim_end(), 7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_sorted_lowercase_and_fixed_width() {
        for list in [COMMON, RARE] {
            assert_eq!(list.lines().count(), LENGTHS);
            for (length, line) in (MIN_LENGTH..).zip(cut(list)) {
                assert_eq!(line.len() % length, 0, "line for length {length}");
                assert!(line.bytes().all(|byte| byte.is_ascii_lowercase()));
                let words: Vec<&str> = split(line, length).collect();
                assert!(words.is_sorted_by(|a, b| a < b), "length {length}");
            }
        }
    }

    #[test]
    fn lookup_finds_every_listed_word_and_rejects_others() {
        assert!(words(Commonness::Common, 3..=10).all(|w| lookup(w) == Some(Commonness::Common)));
        assert!(words(Commonness::Rare, 3..=10).all(|w| lookup(w) == Some(Commonness::Rare)));
        for missing in ["", "a", "qx", "xqzv", "aaaaaaaaaaaaaaaa", "Garden"] {
            assert_eq!(lookup(missing), None, "{missing}");
        }
    }

    #[test]
    fn lengths_filter_the_words() {
        let mut words = words(Commonness::Common, 4..=5);

        assert!(words.all(|word| (4..=5).contains(&word.len())));
    }

    #[test]
    fn anagram_bases_are_common_seven_letter_words() {
        let bases: Vec<&str> = anagram_bases().collect();

        assert!(bases.len() > 1000);
        assert!(
            bases
                .iter()
                .all(|base| base.len() == 7 && lookup(base) == Some(Commonness::Common))
        );
    }
}
