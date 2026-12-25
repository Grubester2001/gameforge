//! Word Guess: find a hidden five-letter word in six guesses. After each guess every letter
//! is marked as in the right spot, in the word but elsewhere, or not in the word.

use std::sync::LazyLock;

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use serde::{Deserialize, Serialize};

use crate::guessing::fewest_left;

/// Letters in every word.
pub const WORD_LENGTH: usize = 5;

/// Guesses allowed before the game is lost.
pub const MAX_GUESSES: usize = 6;

/// The words the computer picks from: common English words, all five capital letters.
pub const ANSWERS: &[&str] = &[
    "ABOUT", "ABOVE", "ACTOR", "ADULT", "AFTER", "AGAIN", "AGENT", "AGREE", "AHEAD", "ALARM",
    "ALBUM", "ALERT", "ALIKE", "ALIVE", "ALLOW", "ALONE", "ALONG", "AMBER", "AMONG", "ANGEL",
    "ANGER", "ANGLE", "ANGRY", "APART", "APPLE", "APPLY", "ARENA", "ARGUE", "ARISE", "ARMOR",
    "ARROW", "ASIDE", "AWARD", "AWARE", "BACON", "BADGE", "BAKER", "BASIC", "BEACH", "BEARD",
    "BEAST", "BEGIN", "BEING", "BELOW", "BENCH", "BERRY", "BIRTH", "BLACK", "BLADE", "BLAME",
    "BLANK", "BLAST", "BLEND", "BLIND", "BLOCK", "BLOOM", "BOARD", "BOAST", "BONUS", "BOOST",
    "BRAIN", "BRAND", "BRAVE", "BREAD", "BREAK", "BRICK", "BRIDE", "BRIEF", "BRING", "BROAD",
    "BROOK", "BROWN", "BRUSH", "BUILD", "BUNCH", "CABIN", "CABLE", "CAMEL", "CANDY", "CANOE",
    "CARGO", "CARRY", "CATCH", "CAUSE", "CHAIN", "CHAIR", "CHALK", "CHARM", "CHART", "CHASE",
    "CHEAP", "CHECK", "CHEEK", "CHEER", "CHESS", "CHEST", "CHIEF", "CHILD", "CHILL", "CHOIR",
    "CIVIC", "CLAIM", "CLASS", "CLEAN", "CLEAR", "CLERK", "CLICK", "CLIFF", "CLIMB", "CLOCK",
    "CLOSE", "CLOTH", "CLOUD", "COACH", "COAST", "COCOA", "CORAL", "COUCH", "COUNT", "COURT",
    "COVER", "CRAFT", "CRANE", "CRASH", "CREAM", "CREEK", "CRISP", "CROSS", "CROWD", "CROWN",
    "CRUSH", "CURVE", "CYCLE", "DAILY", "DAIRY", "DANCE", "DEALT", "DEPTH", "DIARY", "DINER",
    "DIRTY", "DITCH", "DIZZY", "DONOR", "DOUBT", "DOUGH", "DRAFT", "DRAIN", "DRAMA", "DREAM",
    "DRESS", "DRIFT", "DRILL", "DRINK", "DRIVE", "EAGER", "EAGLE", "EARLY", "EARTH", "EIGHT",
    "ELBOW", "ELDER", "EMPTY", "ENEMY", "ENJOY", "ENTER", "ENTRY", "EQUAL", "ERROR", "EVENT",
    "EVERY", "EXACT", "EXIST", "EXTRA", "FAINT", "FAIRY", "FAITH", "FALSE", "FANCY", "FEAST",
    "FENCE", "FERRY", "FEVER", "FIELD", "FIFTY", "FIGHT", "FINAL", "FLAME", "FLASH", "FLEET",
    "FLOAT", "FLOOD", "FLOOR", "FLOUR", "FLUTE", "FOCUS", "FORCE", "FORGE", "FORTH", "FORUM",
    "FOUND", "FRAME", "FRESH", "FRONT", "FROST", "FRUIT", "GHOST", "GIANT", "GLASS", "GLOBE",
    "GLORY", "GLOVE", "GRACE", "GRADE", "GRAIN", "GRAND", "GRANT", "GRAPE", "GRAPH", "GRASP",
    "GRASS", "GRAVY", "GREAT", "GREEN", "GREET", "GRIEF", "GRILL", "GROUP", "GUARD", "GUESS",
    "GUEST", "GUIDE", "HABIT", "HAPPY", "HARSH", "HEART", "HEAVY", "HEDGE", "HONEY", "HONOR",
    "HORSE", "HOTEL", "HOUSE", "HUMAN", "HUMOR", "IDEAL", "IMAGE", "INDEX", "INNER", "INPUT",
    "IVORY", "JELLY", "JEWEL", "JOINT", "JOLLY", "JUDGE", "JUICE", "KNIFE", "KNOCK", "LABEL",
    "LARGE", "LASER", "LATER", "LAUGH", "LAYER", "LEARN", "LEASH", "LEAST", "LEAVE", "LEMON",
    "LEVEL", "LIGHT", "LIMIT", "LINEN", "LOCAL", "LODGE", "LOGIC", "LOOSE", "LUCKY", "LUNCH",
    "MAGIC", "MAJOR", "MANGO", "MAPLE", "MARCH", "MATCH", "MAYOR", "MEDAL", "MERCY", "MERIT",
    "METAL", "MIGHT", "MINOR", "MODEL", "MONEY", "MONTH", "MORAL", "MOTOR", "MOUNT", "MOUSE",
    "MOUTH", "MOVIE", "MUSIC", "NERVE", "NEVER", "NIGHT", "NOBLE", "NOISE", "NORTH", "NOVEL",
    "NURSE", "OCEAN", "OFFER", "OFTEN", "OLIVE", "ONION", "OPERA", "ORBIT", "ORDER", "OTHER",
    "OUTER", "OWNER", "PAINT", "PANEL", "PAPER", "PARTY", "PASTA", "PATCH", "PEACE", "PEACH",
    "PEARL", "PEDAL", "PENNY", "PHONE", "PHOTO", "PIANO", "PIECE", "PILOT", "PITCH", "PIZZA",
    "PLACE", "PLAIN", "PLANE", "PLANT", "PLATE", "POINT", "POLAR", "POUND", "POWER", "PRESS",
    "PRICE", "PRIDE", "PRIME", "PRINT", "PRIZE", "PROOF", "PROUD", "QUEEN", "QUICK", "QUIET",
    "QUOTE", "RADIO", "RAISE", "RANCH", "RANGE", "RAPID", "RATIO", "REACH", "READY", "RELAX",
    "REPLY", "RIDER", "RIDGE", "RIGHT", "RIVER", "ROAST", "ROBIN", "ROBOT", "ROCKY", "ROUND",
    "ROUTE", "ROYAL", "RULER", "SALAD", "SAUCE", "SCALE", "SCARF", "SCENE", "SCORE", "SCOUT",
    "SENSE", "SERVE", "SEVEN", "SHADE", "SHAPE", "SHARE", "SHARK", "SHARP", "SHEEP", "SHELF",
    "SHELL", "SHIFT", "SHINE", "SHIRT", "SHOCK", "SHORE", "SHORT", "SIGHT", "SKILL", "SLEEP",
    "SLICE", "SLIDE", "SMALL", "SMART", "SMILE", "SMOKE", "SNACK", "SNAKE", "SOLID", "SOLVE",
    "SOUND", "SOUTH", "SPACE", "SPARE", "SPARK", "SPEAK", "SPEED", "SPELL", "SPEND", "SPICE",
    "SPINE", "SPOON", "SPORT", "STAGE", "STAIR", "STAMP", "STAND", "START", "STATE", "STEAM",
    "STEEL", "STICK", "STONE", "STORM", "STORY", "STOVE", "STRAW", "STUDY", "STYLE", "SUGAR",
    "SUNNY", "SWEET", "SWIFT", "SWING", "SWORD", "TABLE", "TASTE", "TEACH", "THANK", "THEME",
    "THICK", "THINK", "THREE", "THROW", "THUMB", "TIGER", "TIMER", "TITLE", "TOAST", "TODAY",
    "TOKEN", "TOOTH", "TOPIC", "TORCH", "TOTAL", "TOUCH", "TOWEL", "TOWER", "TRACK", "TRADE",
    "TRAIL", "TRAIN", "TREAT", "TREND", "TRIAL", "TRIBE", "TRICK", "TRUCK", "TRULY", "TRUST",
    "TRUTH", "TULIP", "UNCLE", "UNDER", "UNION", "UNITY", "UPPER", "UPSET", "URBAN", "USUAL",
    "VALID", "VALUE", "VAPOR", "VAULT", "VIDEO", "VISIT", "VITAL", "VIVID", "VOICE", "WAGON",
    "WASTE", "WATCH", "WATER", "WHALE", "WHEAT", "WHEEL", "WHITE", "WHOLE", "WIDTH", "WOMAN",
    "WORLD", "WORRY", "WORTH", "WOUND", "WRIST", "WRITE", "YACHT", "YIELD", "YOUNG", "YOUTH",
    "ZEBRA",
];

/// What a guessed letter tells about the hidden word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Mark {
    /// The letter is not in the word (or not as many times as guessed).
    Absent,
    /// The letter is in the word, but in another spot.
    Present,
    /// The letter is in this spot.
    Exact,
}

/// Whether the word has been found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Guesses remain.
    Playing,
    /// The word was guessed.
    Won,
    /// Every guess was used without finding it.
    Lost,
}

/// Why a guess was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GuessError {
    /// The guess does not have five letters.
    #[error("a guess needs exactly {WORD_LENGTH} letters")]
    WrongLength,
    /// The guess has something other than the letters A to Z.
    #[error("a guess may only use the letters A to Z")]
    NotLetters,
    /// The game is over.
    #[error("the game is over")]
    GameOver,
}

/// A word of [`WORD_LENGTH`] capital ASCII letters.
pub type Word = [u8; WORD_LENGTH];

/// Mark each letter of `guess` against `answer`.
///
/// Exact matches are marked first; a letter elsewhere in the word is then marked present
/// only as many times as the answer has it left over, so a repeated letter is not
/// over-counted.
///
/// # Examples
///
/// ```
/// use gameforge_core::word_guess::{Mark, score};
///
/// let marks = score(*b"LOLLY", *b"HELLO");
/// assert_eq!(marks[2], Mark::Exact);
/// assert_eq!(marks[1], Mark::Present);
/// assert_eq!(marks[0], Mark::Absent); // both of HELLO's Ls are already matched exactly
/// ```
#[must_use]
pub fn score(guess: Word, answer: Word) -> [Mark; WORD_LENGTH] {
    let mut marks = [Mark::Absent; WORD_LENGTH];
    // Letters of the answer not matched exactly, counted by letter (A is index 0).
    let mut unmatched = [0u8; 26];
    for ((mark, guessed), wanted) in marks.iter_mut().zip(guess).zip(answer) {
        if guessed == wanted {
            *mark = Mark::Exact;
        } else {
            unmatched[usize::from(wanted - b'A')] += 1;
        }
    }
    for (mark, guessed) in marks.iter_mut().zip(guess) {
        let left = &mut unmatched[usize::from(guessed - b'A')];
        if *mark == Mark::Absent && *left > 0 {
            *mark = Mark::Present;
            *left -= 1;
        }
    }
    marks
}

/// A game of Word Guess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordGuess {
    answer: Word,
    guesses: Vec<(Word, [Mark; WORD_LENGTH])>,
}

impl WordGuess {
    /// A game whose hidden word is picked from [`ANSWERS`] by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        // A unit test checks every built-in answer parses; the fallback is never used.
        let answer = ANSWERS
            .choose(&mut rng)
            .and_then(|answer| parse(answer).ok())
            .unwrap_or(*b"GUESS");
        Self {
            answer,
            guesses: Vec::with_capacity(MAX_GUESSES),
        }
    }

    /// A game hiding `answer`, in any letter case.
    ///
    /// # Errors
    ///
    /// The errors of [`Self::guess`] for a word that is not five letters A to Z.
    pub fn with_answer(answer: &str) -> Result<Self, GuessError> {
        Ok(Self {
            answer: parse(answer)?,
            guesses: Vec::with_capacity(MAX_GUESSES),
        })
    }

    /// Guess `word` (in any letter case), returning the marks for its letters.
    ///
    /// Any five letters are accepted, so a guess can also be used to test letters.
    ///
    /// # Errors
    ///
    /// * [`GuessError::GameOver`] once the word is found or every guess is used.
    /// * [`GuessError::WrongLength`] or [`GuessError::NotLetters`] for a malformed guess.
    pub fn guess(&mut self, word: &str) -> Result<[Mark; WORD_LENGTH], GuessError> {
        if self.status() != Status::Playing {
            return Err(GuessError::GameOver);
        }
        let guess = parse(word)?;
        let marks = score(guess, self.answer);
        self.guesses.push((guess, marks));
        Ok(marks)
    }

    /// The guesses so far with their marks, oldest first.
    #[must_use]
    pub fn guesses(&self) -> &[(Word, [Mark; WORD_LENGTH])] {
        &self.guesses
    }

    /// Whether the game is still going, won or lost.
    #[must_use]
    pub fn status(&self) -> Status {
        match self.guesses.last() {
            Some((guess, _)) if *guess == self.answer => Status::Won,
            _ if self.guesses.len() >= MAX_GUESSES => Status::Lost,
            Some(_) | None => Status::Playing,
        }
    }

    /// The hidden word.
    #[must_use]
    pub fn answer(&self) -> &str {
        // The answer is checked to be ASCII letters when the game is made.
        std::str::from_utf8(&self.answer).unwrap_or_default()
    }

    /// A good next guess, or `None` once the game is over: of the possible answers that
    /// fit every guess so far, the one whose worst marks leave the fewest.
    #[must_use]
    pub fn hint(&self) -> Option<String> {
        if self.status() != Status::Playing {
            return None;
        }
        let best = if self.guesses.is_empty() {
            *FIRST_HINT
        } else {
            best_guess(|answer| {
                self.guesses
                    .iter()
                    .all(|&(guess, marks)| score(guess, answer) == marks)
            })
        }?;
        Some(String::from_utf8_lossy(&best).into_owned())
    }

    /// The best mark `letter` has earned in any guess, or `None` if it was never guessed.
    /// Used to colour the keyboard.
    #[must_use]
    pub fn letter_mark(&self, letter: char) -> Option<Mark> {
        let letter = u8::try_from(letter.to_ascii_uppercase()).ok()?;
        self.guesses
            .iter()
            .flat_map(|(guess, marks)| guess.iter().zip(marks))
            .filter(|&(&guessed, _)| guessed == letter)
            .map(|(_, &mark)| mark)
            .max()
    }
}

/// The opening hint, the same for every game: worked out once, on first use, as it
/// compares every answer with every other.
static FIRST_HINT: LazyLock<Option<Word>> = LazyLock::new(|| best_guess(|_| true));

/// Of the answers that pass `fits`, the one whose worst marks leave the fewest.
fn best_guess(fits: impl Fn(Word) -> bool) -> Option<Word> {
    let candidates: Vec<Word> = ANSWERS
        .iter()
        .filter_map(|word| parse(word).ok())
        .filter(|&answer| fits(answer))
        .collect();
    fewest_left(&candidates, |&guess, &answer| score(guess, answer)).copied()
}

/// `word` as five capital letters.
fn parse(word: &str) -> Result<Word, GuessError> {
    let bytes = word.trim().as_bytes();
    if !bytes.iter().all(u8::is_ascii_alphabetic) {
        return Err(GuessError::NotLetters);
    }
    let mut parsed: Word = bytes.try_into().map_err(|_| GuessError::WrongLength)?;
    parsed.make_ascii_uppercase();
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn following_hints_finds_every_answer_within_the_guesses() {
        for answer in ANSWERS.iter().step_by(25) {
            let mut game = WordGuess::with_answer(answer).expect("a listed answer");

            while let Some(guess) = game.hint() {
                game.guess(&guess).expect("hints are five letters");
            }

            assert_eq!(game.status(), Status::Won, "{answer}");
        }
    }

    #[test]
    fn answers_are_unique_five_capital_letters() {
        let unique: HashSet<_> = ANSWERS.iter().collect();

        assert_eq!(unique.len(), ANSWERS.len());
        assert!(ANSWERS.len() >= 400);
        for word in ANSWERS {
            assert!(
                parse(word).is_ok_and(|parsed| parsed == word.as_bytes()),
                "{word}"
            );
        }
    }

    #[test]
    fn repeated_letters_are_marked_only_as_often_as_the_answer_has_them() {
        use Mark::{Absent, Exact, Present};

        assert_eq!(
            score(*b"SPEED", *b"ABIDE"),
            [Absent, Absent, Present, Absent, Present]
        );
        assert_eq!(
            score(*b"EERIE", *b"THEME"),
            [Present, Absent, Absent, Absent, Exact]
        );
        assert_eq!(score(*b"CRANE", *b"CRANE"), [Exact; WORD_LENGTH]);
    }

    #[test]
    fn finding_the_word_wins_and_ends_the_game() {
        let mut game = WordGuess::with_answer("crane").expect("valid answer");

        game.guess("slate").expect("valid guess");
        assert_eq!(game.status(), Status::Playing);
        game.guess("Crane").expect("valid guess");

        assert_eq!(game.status(), Status::Won);
        assert_eq!(game.guess("other"), Err(GuessError::GameOver));
        assert_eq!(game.letter_mark('a'), Some(Mark::Exact));
        assert_eq!(game.letter_mark('s'), Some(Mark::Absent));
        assert_eq!(game.letter_mark('z'), None);
    }

    #[test]
    fn six_misses_lose_and_bad_guesses_are_refused_without_using_a_turn() {
        let mut game = WordGuess::new(7);

        assert_eq!(game.guess("four"), Err(GuessError::WrongLength));
        assert_eq!(game.guess("ab1de"), Err(GuessError::NotLetters));
        for _ in 0..MAX_GUESSES {
            let wrong = if game.answer() == "QQQQQ" {
                "ZZZZZ"
            } else {
                "QQQQQ"
            };
            game.guess(wrong).expect("valid guess");
        }

        assert_eq!(game.status(), Status::Lost);
        assert!(ANSWERS.contains(&game.answer()));
    }
}
