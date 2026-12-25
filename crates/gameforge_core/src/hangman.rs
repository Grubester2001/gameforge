//! Hangman rules: a hidden word from a built-in category (or typed in by a second player),
//! guessed one letter at a time, with six misses allowed.

use std::cmp::Reverse;

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Wrong guesses that complete the drawing and lose the game.
pub const MAX_MISSES: u8 = 6;

/// Fewest letters in a word a player types in.
pub const MIN_LETTERS: usize = 3;

/// Most characters (letters and spaces) in a word a player types in.
pub const MAX_LENGTH: usize = 24;

/// A themed list of words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    /// Display name, shown as the hint.
    pub name: &'static str,
    /// Words in capital letters; a few hold a space between two words.
    pub words: &'static [&'static str],
}

/// Built-in text, such as a word or category name from [`CATEGORIES`].
///
/// The alias is spelled without `&` on purpose: serde's derive treats a field written as
/// `&str` as borrowed from the saved data, which a `'static` reference can never be. The
/// fields using it read their text back with `saved_word` or `saved_category_name`.
pub type BuiltInText = &'static str;

/// Find `text`, read back from a saved game, among the built-in `&'static str`s in `pool`.
///
/// Saved games write names and words as text; the games hold them as references into the
/// built-in lists, so reading one back means finding the same text in its list again.
fn find_static<E: serde::de::Error>(
    text: &str,
    mut pool: impl Iterator<Item = &'static str>,
) -> Result<&'static str, E> {
    pool.find(|known| *known == text)
        .ok_or_else(|| E::custom(format!("{text:?} is not in the built-in word lists")))
}

/// Read back a built-in category word from a saved game, for `#[serde(deserialize_with)]`.
///
/// # Errors
///
/// Fails when the saved text is no built-in word.
pub(crate) fn saved_word<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<&'static str, D::Error> {
    let text = String::deserialize(deserializer)?;
    find_static(
        &text,
        CATEGORIES
            .iter()
            .flat_map(|category| category.words.iter().copied()),
    )
}

/// Read back a built-in category name from a saved game, for `#[serde(deserialize_with)]`.
///
/// # Errors
///
/// Fails when the saved text is no built-in category name.
pub(crate) fn saved_category_name<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<&'static str, D::Error> {
    let text = String::deserialize(deserializer)?;
    find_static(&text, CATEGORIES.iter().map(|category| category.name))
}

/// [`saved_category_name`] for a name that may be absent.
fn saved_optional_category<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<&'static str>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|text| find_static(&text, CATEGORIES.iter().map(|category| category.name)))
        .transpose()
}

/// The built-in word lists.
pub const CATEGORIES: [Category; 8] = [
    Category {
        name: "Animals",
        words: &[
            "ALLIGATOR",
            "ARMADILLO",
            "BUFFALO",
            "CHEETAH",
            "CHIMPANZEE",
            "CROCODILE",
            "DOLPHIN",
            "ELEPHANT",
            "FLAMINGO",
            "GIRAFFE",
            "HEDGEHOG",
            "HIPPOPOTAMUS",
            "JAGUAR",
            "KANGAROO",
            "LEOPARD",
            "MONGOOSE",
            "OCTOPUS",
            "PANTHER",
            "PENGUIN",
            "PORCUPINE",
            "RACCOON",
            "RHINOCEROS",
            "SQUIRREL",
            "TORTOISE",
            "WALRUS",
            "ZEBRA",
        ],
    },
    Category {
        name: "Countries",
        words: &[
            "ARGENTINA",
            "AUSTRALIA",
            "BRAZIL",
            "CANADA",
            "DENMARK",
            "EGYPT",
            "FINLAND",
            "GERMANY",
            "GREECE",
            "ICELAND",
            "INDONESIA",
            "IRELAND",
            "JAMAICA",
            "JAPAN",
            "KENYA",
            "MEXICO",
            "MOROCCO",
            "NEW ZEALAND",
            "NORWAY",
            "PORTUGAL",
            "SOUTH KOREA",
            "SWITZERLAND",
            "THAILAND",
            "VIETNAM",
        ],
    },
    Category {
        name: "Food",
        words: &[
            "AVOCADO",
            "BROCCOLI",
            "BURRITO",
            "CARROT",
            "CHEESECAKE",
            "CINNAMON",
            "CROISSANT",
            "CUCUMBER",
            "DUMPLING",
            "LASAGNA",
            "MUSHROOM",
            "NOODLES",
            "OMELETTE",
            "PANCAKE",
            "PINEAPPLE",
            "POPCORN",
            "PRETZEL",
            "PUMPKIN",
            "SANDWICH",
            "SPAGHETTI",
            "STRAWBERRY",
            "WAFFLE",
            "WATERMELON",
            "ZUCCHINI",
        ],
    },
    Category {
        name: "Sports",
        words: &[
            "ARCHERY",
            "BADMINTON",
            "BASEBALL",
            "BASKETBALL",
            "BOWLING",
            "CRICKET",
            "CYCLING",
            "FENCING",
            "FOOTBALL",
            "GOLF",
            "GYMNASTICS",
            "HOCKEY",
            "LACROSSE",
            "MARATHON",
            "ROWING",
            "RUGBY",
            "SKATEBOARDING",
            "SKIING",
            "SNOWBOARDING",
            "SURFING",
            "SWIMMING",
            "TABLE TENNIS",
            "VOLLEYBALL",
            "WRESTLING",
        ],
    },
    Category {
        name: "Science",
        words: &[
            "ASTRONOMY",
            "ATMOSPHERE",
            "BACTERIA",
            "CHEMISTRY",
            "ECLIPSE",
            "ELECTRON",
            "EVOLUTION",
            "FOSSIL",
            "GALAXY",
            "GRAVITY",
            "HYDROGEN",
            "LABORATORY",
            "MAGNET",
            "MICROSCOPE",
            "MOLECULE",
            "NEUTRON",
            "OXYGEN",
            "PHOTOSYNTHESIS",
            "PLANET",
            "TELESCOPE",
            "TEMPERATURE",
            "VOLCANO",
        ],
    },
    Category {
        name: "Music",
        words: &[
            "ACCORDION",
            "BAGPIPES",
            "BANJO",
            "CELLO",
            "CLARINET",
            "CONDUCTOR",
            "DRUMS",
            "GUITAR",
            "HARMONICA",
            "HARMONY",
            "MELODY",
            "ORCHESTRA",
            "PIANO",
            "RHYTHM",
            "SAXOPHONE",
            "SYMPHONY",
            "TAMBOURINE",
            "TROMBONE",
            "TRUMPET",
            "UKULELE",
            "VIOLIN",
            "XYLOPHONE",
        ],
    },
    Category {
        name: "Around the house",
        words: &[
            "BATHTUB",
            "BLANKET",
            "BOOKSHELF",
            "CARPET",
            "CHIMNEY",
            "CUPBOARD",
            "CURTAINS",
            "DISHWASHER",
            "DOORBELL",
            "FIREPLACE",
            "FRIDGE",
            "HALLWAY",
            "KETTLE",
            "LAMP",
            "MIRROR",
            "PILLOW",
            "STAIRCASE",
            "TOASTER",
            "VACUUM",
            "WARDROBE",
            "WINDOW",
        ],
    },
    Category {
        name: "Weather",
        words: &[
            "AVALANCHE",
            "BLIZZARD",
            "BREEZE",
            "CLOUDY",
            "DRIZZLE",
            "DROUGHT",
            "FORECAST",
            "FROST",
            "HAILSTORM",
            "HUMIDITY",
            "HURRICANE",
            "LIGHTNING",
            "MONSOON",
            "RAINBOW",
            "SNOWFLAKE",
            "SUNSHINE",
            "THUNDER",
            "TORNADO",
            "TYPHOON",
        ],
    },
];

/// Whether the game is still going.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Letters are still being guessed.
    Playing,
    /// Every letter was found.
    Won,
    /// The drawing was completed.
    Lost,
}

/// What a guess did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Guess {
    /// The letter is in the word this many times.
    Hit(usize),
    /// The letter is not in the word; one more part is drawn.
    Miss,
}

/// Why a guess was refused. The game is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GuessError {
    /// Only the letters A to Z can be guessed.
    #[error("guess a letter from A to Z")]
    NotALetter,
    /// Each letter can be guessed once.
    #[error("{0} was already guessed")]
    AlreadyGuessed(char),
    /// The game has been won or lost.
    #[error("the game is over")]
    GameOver,
}

/// Why a typed-in word was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WordError {
    /// Words use the letters A to Z and single spaces between words.
    #[error("use only the letters A to Z, with single spaces between words")]
    BadCharacter,
    /// The word is too short to be a fair puzzle.
    #[error("use at least {MIN_LETTERS} letters")]
    TooShort,
    /// The word would not fit on the screen.
    #[error("use at most {MAX_LENGTH} characters")]
    TooLong,
}

/// One game of Hangman.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hangman {
    word: String,
    /// The category name when the word came from a built-in list.
    #[serde(deserialize_with = "saved_optional_category")]
    category: Option<BuiltInText>,
    /// Bit `n` is set once letter `'A' + n` has been guessed.
    guessed: u32,
    /// Bit `n` is set when letter `'A' + n` is in the word.
    in_word: u32,
    misses: u8,
}

/// The bit for an upper-case ASCII letter.
fn letter_bit(letter: char) -> u32 {
    // `as u32` reads the character's code point; 'A' is 65.
    1 << (letter as u32 - 'A' as u32)
}

impl Hangman {
    /// Start a game with a random word from `category`, or from any category when `None`.
    ///
    /// # Arguments
    ///
    /// * `seed` - Seed for choosing the word.
    /// * `category` - Index into [`CATEGORIES`]; out-of-range indexes count as `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::hangman::{CATEGORIES, Hangman, Status};
    ///
    /// let game = Hangman::new(7, Some(0));
    /// assert_eq!(game.category(), Some(CATEGORIES[0].name));
    /// assert_eq!(game.status(), Status::Playing);
    /// ```
    #[must_use]
    pub fn new(seed: u64, category: Option<usize>) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let chosen = category
            .and_then(|index| CATEGORIES.get(index))
            .or_else(|| CATEGORIES.choose(&mut rng))
            .unwrap_or(&CATEGORIES[0]);
        let word = chosen.words.choose(&mut rng).copied().unwrap_or("HANGMAN");
        Self::start(word.to_owned(), Some(chosen.name))
    }

    /// Start a game with a word typed in by another player.
    ///
    /// Letters may be in either case; leading and trailing spaces are ignored.
    ///
    /// # Errors
    ///
    /// Returns [`WordError::BadCharacter`] for anything but letters and single spaces,
    /// [`WordError::TooShort`] for fewer than 3 letters and [`WordError::TooLong`] for more
    /// than 24 characters.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::hangman::Hangman;
    ///
    /// let game = Hangman::with_word("  Ice cream ")?;
    /// assert_eq!(game.word(), "ICE CREAM");
    /// # Ok::<(), gameforge_core::hangman::WordError>(())
    /// ```
    pub fn with_word(word: &str) -> Result<Self, WordError> {
        let word = word.trim().to_ascii_uppercase();
        if word.contains("  ") || !word.chars().all(|c| c.is_ascii_uppercase() || c == ' ') {
            return Err(WordError::BadCharacter);
        }
        if word.chars().filter(char::is_ascii_uppercase).count() < MIN_LETTERS {
            return Err(WordError::TooShort);
        }
        if word.len() > MAX_LENGTH {
            return Err(WordError::TooLong);
        }
        Ok(Self::start(word, None))
    }

    fn start(word: String, category: Option<&'static str>) -> Self {
        let in_word = word
            .chars()
            .filter(char::is_ascii_uppercase)
            .fold(0, |bits, letter| bits | letter_bit(letter));
        Self {
            word,
            category,
            guessed: 0,
            in_word,
            misses: 0,
        }
    }

    /// Guess `letter` (either case).
    ///
    /// # Returns
    ///
    /// [`Guess::Hit`] with how many times the letter appears, or [`Guess::Miss`].
    ///
    /// # Errors
    ///
    /// Returns [`GuessError::NotALetter`], [`GuessError::AlreadyGuessed`] or
    /// [`GuessError::GameOver`].
    pub fn guess(&mut self, letter: char) -> Result<Guess, GuessError> {
        if self.status() != Status::Playing {
            return Err(GuessError::GameOver);
        }
        let letter = letter.to_ascii_uppercase();
        if !letter.is_ascii_uppercase() {
            return Err(GuessError::NotALetter);
        }
        let bit = letter_bit(letter);
        if self.guessed & bit != 0 {
            return Err(GuessError::AlreadyGuessed(letter));
        }
        self.guessed |= bit;
        if self.in_word & bit == 0 {
            self.misses += 1;
            return Ok(Guess::Miss);
        }
        Ok(Guess::Hit(
            self.word.chars().filter(|&c| c == letter).count(),
        ))
    }

    /// Whether the game is won, lost or still going.
    #[must_use]
    pub const fn status(&self) -> Status {
        if self.in_word & !self.guessed == 0 {
            Status::Won
        } else if self.misses >= MAX_MISSES {
            Status::Lost
        } else {
            Status::Playing
        }
    }

    /// Whether `letter` (upper case) has been guessed.
    #[must_use]
    pub fn is_guessed(&self, letter: char) -> bool {
        letter.is_ascii_uppercase() && self.guessed & letter_bit(letter) != 0
    }

    /// Whether `letter` (upper case) is in the word. Show this only for guessed letters or
    /// once the game is over.
    #[must_use]
    pub fn contains(&self, letter: char) -> bool {
        letter.is_ascii_uppercase() && self.in_word & letter_bit(letter) != 0
    }

    /// The word as the guesser sees it: each letter if guessed, `None` for a blank, and
    /// spaces kept as `Some(' ')`.
    pub fn revealed(&self) -> impl Iterator<Item = Option<char>> + '_ {
        self.word
            .chars()
            .map(|c| (c == ' ' || self.is_guessed(c)).then_some(c))
    }

    /// The hidden word. Show it only when the game is over.
    #[must_use]
    pub fn word(&self) -> &str {
        &self.word
    }

    /// The category hint, or `None` for a typed-in word.
    #[must_use]
    pub const fn category(&self) -> Option<&'static str> {
        self.category
    }

    /// Letters guessed so far, right or wrong.
    #[must_use]
    pub const fn letters_guessed(&self) -> u32 {
        self.guessed.count_ones()
    }

    /// Wrong guesses so far.
    #[must_use]
    pub const fn misses(&self) -> u8 {
        self.misses
    }

    /// A letter worth guessing next, or `None` once the game is over. Judged only from
    /// what the guesser can see: of the category's words that fit the letters shown and
    /// the misses, the unguessed letter most of them hold. A typed-in word, or one no
    /// listed word fits, falls back to how common each letter is in English.
    #[must_use]
    pub fn hint(&self) -> Option<char> {
        if self.status() != Status::Playing {
            return None;
        }
        let words = CATEGORIES
            .iter()
            .filter(|category| self.category == Some(category.name))
            .flat_map(|category| category.words);
        let mut counts = [0_usize; 26];
        for word in words.filter(|word| self.could_be(word)) {
            let letters = word
                .chars()
                .filter(char::is_ascii_uppercase)
                .fold(0, |bits, letter| bits | letter_bit(letter));
            for (index, count) in counts.iter_mut().enumerate() {
                *count += usize::from(letters & !self.guessed & (1 << index) != 0);
            }
        }
        let by_count = ('A'..='Z')
            .zip(counts)
            .filter(|&(_, count)| count > 0)
            .max_by_key(|&(letter, count)| (count, Reverse(letter)))
            .map(|(letter, _)| letter);
        by_count.or_else(|| {
            ENGLISH_BY_FREQUENCY
                .chars()
                .find(|&letter| !self.is_guessed(letter))
        })
    }

    /// Whether `word` fits what the guesser sees: the same shape, every shown letter in
    /// place, and no guessed letter in any blank.
    fn could_be(&self, word: &str) -> bool {
        word.len() == self.word.len()
            && word
                .chars()
                .zip(self.revealed())
                .all(|(letter, shown)| match shown {
                    Some(shown) => letter == shown,
                    None => letter != ' ' && !self.is_guessed(letter),
                })
    }
}

/// The letters from most to least common in English text, for hints on typed-in words.
const ENGLISH_BY_FREQUENCY: &str = "ETAOINSHRDLCUMWFGYPBVKJXQZ";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_falls_back_to_english_order_for_a_typed_word() {
        let mut game = Hangman::with_word("ZZZQ").expect("a valid word");
        assert_eq!(game.hint(), Some('E'));
        game.guess('E').expect("a letter");

        assert_eq!(game.hint(), Some('T'));
    }

    #[test]
    fn following_hints_wins_built_in_words() {
        for seed in 0..20 {
            let mut game = Hangman::new(seed, None);

            while let Some(letter) = game.hint() {
                game.guess(letter).expect("an unguessed letter");
            }

            assert_eq!(game.status(), Status::Won, "seed {seed}: {}", game.word());
        }
    }

    #[test]
    fn every_built_in_word_is_a_fair_puzzle() {
        for category in CATEGORIES {
            assert!(category.words.len() >= 15, "{}", category.name);
            for word in category.words {
                let game = Hangman::with_word(word).expect("built-in words are valid");
                assert_eq!(game.word(), *word);
            }
        }
    }

    #[test]
    fn hits_fill_every_blank_and_spaces_show() {
        let mut game = Hangman::with_word("ice cream").expect("valid");

        assert_eq!(game.guess('e'), Ok(Guess::Hit(2)));

        let shown: String = game.revealed().map(|c| c.unwrap_or('_')).collect();
        assert_eq!(shown, "__E __E__");
        assert_eq!(game.guess('E'), Err(GuessError::AlreadyGuessed('E')));
        assert_eq!(game.guess('3'), Err(GuessError::NotALetter));
    }

    #[test]
    fn six_misses_lose() {
        let mut game = Hangman::with_word("JAZZ").expect("valid");

        for letter in "BCDEF".chars() {
            assert_eq!(game.guess(letter), Ok(Guess::Miss));
        }
        assert_eq!(game.status(), Status::Playing);
        game.guess('G').expect("sixth miss");

        assert_eq!(game.status(), Status::Lost);
        assert_eq!(game.misses(), MAX_MISSES);
        assert_eq!(game.guess('J'), Err(GuessError::GameOver));
    }

    #[test]
    fn finding_every_letter_wins() {
        let mut game = Hangman::with_word("JAZZ").expect("valid");

        game.guess('X').expect("miss");
        for letter in "JAZ".chars() {
            game.guess(letter).expect("hit");
        }

        assert_eq!(game.status(), Status::Won);
        assert!(game.is_guessed('X') && !game.contains('X'));
    }

    #[test]
    fn typed_words_are_checked() {
        assert_eq!(Hangman::with_word("ab"), Err(WordError::TooShort));
        assert_eq!(
            Hangman::with_word("rock'n'roll"),
            Err(WordError::BadCharacter)
        );
        assert_eq!(
            Hangman::with_word("two  spaces"),
            Err(WordError::BadCharacter)
        );
        assert_eq!(
            Hangman::with_word(&"A".repeat(MAX_LENGTH + 1)),
            Err(WordError::TooLong)
        );
        assert_eq!(
            Hangman::with_word("cat").map(|game| game.category()),
            Ok(None)
        );
    }

    #[test]
    fn random_words_follow_the_category_and_seed() {
        let animals = Hangman::new(3, Some(0));
        let any = Hangman::new(3, None);

        assert!(CATEGORIES[0].words.contains(&animals.word()));
        assert_eq!(any, Hangman::new(3, None));
        assert_eq!(Hangman::new(3, Some(99)).status(), Status::Playing);
    }
}
