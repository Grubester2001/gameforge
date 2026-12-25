//! Code Breaker: guess a hidden code of colored pegs from black and white feedback.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Pegs in a code.
pub const PEGS: usize = 4;
/// Colors a peg may take, numbered 0 to `COLORS - 1`.
pub const COLORS: u8 = 6;
/// Guesses allowed.
pub const MAX_GUESSES: usize = 10;

/// A code or a guess: one color number per peg.
pub type Code = [u8; PEGS];

/// Feedback on a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Feedback {
    /// Pegs of the right color in the right place.
    pub black: u8,
    /// Further pegs of a right color but in the wrong place.
    pub white: u8,
}

/// Score `guess` against `secret`.
///
/// # Examples
///
/// ```
/// use gameforge_core::code_breaker::{Feedback, score};
///
/// // One exact match (the 0 in front) and one color out of place (the 1).
/// assert_eq!(score(&[0, 1, 2, 2], &[0, 3, 1, 4]), Feedback { black: 1, white: 1 });
/// ```
#[must_use]
pub fn score(secret: &Code, guess: &Code) -> Feedback {
    let black: u8 = secret
        .iter()
        .zip(guess)
        .map(|(s, g)| u8::from(s == g))
        .sum();
    let mut secret_counts = [0u8; COLORS as usize];
    let mut guess_counts = [0u8; COLORS as usize];
    for (&s, &g) in secret.iter().zip(guess) {
        secret_counts[usize::from(s)] += 1;
        guess_counts[usize::from(g)] += 1;
    }
    // Colors in common, counted with repeats, include the exact matches.
    let common: u8 = secret_counts
        .iter()
        .zip(guess_counts)
        .map(|(&s, g)| s.min(g))
        .sum();
    Feedback {
        black,
        white: common - black,
    }
}

/// Why a guess was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GuessError {
    /// The game is already won or lost.
    #[error("the game is over")]
    GameOver,
    /// A peg uses a color number of `COLORS` or more.
    #[error("color {0} does not exist")]
    BadColor(u8),
}

/// Where the game stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// Guesses remain.
    Playing,
    /// The code was found.
    Won,
    /// Every guess was used.
    Lost,
}

/// A game of Code Breaker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeBreaker {
    secret: Code,
    guesses: Vec<(Code, Feedback)>,
}

impl CodeBreaker {
    /// Start a game with a secret chosen by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        Self {
            secret: std::array::from_fn(|_| rng.random_range(0..COLORS)),
            guesses: Vec::with_capacity(MAX_GUESSES),
        }
    }

    /// Guesses so far with their feedback, oldest first.
    #[must_use]
    pub fn guesses(&self) -> &[(Code, Feedback)] {
        &self.guesses
    }

    /// The secret, once the game is over; `None` while playing.
    #[must_use]
    pub fn revealed_secret(&self) -> Option<Code> {
        (self.status() != Status::Playing).then_some(self.secret)
    }

    /// Where the game stands.
    #[must_use]
    pub fn status(&self) -> Status {
        match self.guesses.last() {
            Some((_, feedback)) if usize::from(feedback.black) == PEGS => Status::Won,
            _ if self.guesses.len() >= MAX_GUESSES => Status::Lost,
            _ => Status::Playing,
        }
    }

    /// Submit a guess.
    ///
    /// # Errors
    ///
    /// [`GuessError::GameOver`] after a win or the last guess, and
    /// [`GuessError::BadColor`] for a color number of [`COLORS`] or more.
    pub fn guess(&mut self, guess: Code) -> Result<Feedback, GuessError> {
        if self.status() != Status::Playing {
            return Err(GuessError::GameOver);
        }
        if let Some(&color) = guess.iter().find(|&&color| color >= COLORS) {
            return Err(GuessError::BadColor(color));
        }
        let feedback = score(&self.secret, &guess);
        self.guesses.push((guess, feedback));
        Ok(feedback)
    }

    /// A good next guess, or `None` once the game is over: one that fits every answer so
    /// far and, of those, leaves the fewest codes possible after its worst answer. The
    /// first guess is two pairs, which splits the codes best.
    #[must_use]
    pub fn hint(&self) -> Option<Code> {
        if self.status() != Status::Playing {
            return None;
        }
        if self.guesses.is_empty() {
            return Some([0, 0, 1, 1]);
        }
        let fits = |code: &Code| {
            self.guesses
                .iter()
                .all(|(guess, feedback)| score(code, guess) == *feedback)
        };
        let candidates: Vec<Code> = all_codes().filter(fits).collect();
        candidates.iter().copied().min_by_key(|guess| {
            // Feedback has black and white counts of 0 to 4: 25 kinds at most.
            let mut kinds = [0_usize; 25];
            for code in &candidates {
                let feedback = score(code, guess);
                kinds[usize::from(feedback.black * 5 + feedback.white)] += 1;
            }
            kinds.into_iter().max().unwrap_or(0)
        })
    }
}

/// Every code, counted like an odometer with the first peg turning fastest.
fn all_codes() -> impl Iterator<Item = Code> {
    // `successors` makes each item from the one before, stopping at the first `None`.
    std::iter::successors(Some([0; PEGS]), |&code| {
        let mut next = code;
        for peg in &mut next {
            *peg += 1;
            if *peg < COLORS {
                return Some(next);
            }
            *peg = 0;
        }
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_codes_lists_each_code_once() {
        let codes: std::collections::HashSet<Code> = all_codes().collect();

        assert_eq!(codes.len(), 6 * 6 * 6 * 6);
        assert_eq!(all_codes().count(), codes.len());
    }

    #[test]
    fn following_hints_cracks_every_code_within_the_guesses() {
        for seed in 0..40 {
            let mut game = CodeBreaker::new(seed);

            while let Some(guess) = game.hint() {
                game.guess(guess).expect("hints are valid codes");
            }

            assert_eq!(game.status(), Status::Won, "seed {seed}");
            assert!(game.guesses().len() <= 6, "seed {seed}");
        }
    }

    #[test]
    fn score_counts_exact_and_misplaced_pegs() {
        assert_eq!(
            score(&[0, 1, 2, 3], &[0, 1, 2, 3]),
            Feedback { black: 4, white: 0 }
        );
        assert_eq!(
            score(&[0, 1, 2, 3], &[3, 2, 1, 0]),
            Feedback { black: 0, white: 4 }
        );
        assert_eq!(
            score(&[0, 1, 2, 3], &[4, 4, 5, 5]),
            Feedback { black: 0, white: 0 }
        );
    }

    #[test]
    fn repeated_colors_are_not_double_counted() {
        // Only one 0 in the secret, so two guessed 0s earn one peg.
        assert_eq!(
            score(&[0, 1, 1, 2], &[0, 0, 3, 3]),
            Feedback { black: 1, white: 0 }
        );
        assert_eq!(
            score(&[0, 1, 1, 2], &[1, 0, 0, 0]),
            Feedback { black: 0, white: 2 }
        );
        assert_eq!(
            score(&[5, 5, 5, 5], &[5, 4, 4, 5]),
            Feedback { black: 2, white: 0 }
        );
    }

    #[test]
    fn score_is_symmetric_over_every_code_pair() {
        let codes: Vec<Code> = (0..1296u16)
            .map(|n| {
                let digits = [n % 6, n / 6 % 6, n / 36 % 6, n / 216];
                digits.map(|d| u8::try_from(d).expect("below 6"))
            })
            .collect();
        for a in codes.iter().step_by(7) {
            for b in &codes {
                let feedback = score(a, b);
                assert_eq!(feedback, score(b, a));
                assert!(usize::from(feedback.black + feedback.white) <= PEGS);
            }
        }
    }

    #[test]
    fn guessing_the_secret_wins() {
        let mut game = CodeBreaker::new(3);
        assert_eq!(game.revealed_secret(), None);
        let secret = game.secret;

        assert_eq!(game.guess(secret), Ok(Feedback { black: 4, white: 0 }));

        assert_eq!(game.status(), Status::Won);
        assert_eq!(game.revealed_secret(), Some(secret));
        assert_eq!(game.guess(secret), Err(GuessError::GameOver));
    }

    #[test]
    fn ten_misses_lose() {
        let mut game = CodeBreaker::new(4);
        let wrong = game.secret.map(|color| (color + 1) % COLORS);

        for _ in 0..MAX_GUESSES {
            game.guess(wrong).expect("still playing");
        }

        assert_eq!(game.status(), Status::Lost);
        assert_eq!(game.guess(wrong), Err(GuessError::GameOver));
    }

    #[test]
    fn colors_out_of_range_are_refused() {
        let mut game = CodeBreaker::new(5);

        assert_eq!(game.guess([0, 6, 0, 0]), Err(GuessError::BadColor(6)));
        assert_eq!(game.guesses(), []);
    }
}
