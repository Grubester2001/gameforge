//! Choosing a good guess in games where each guess earns feedback about a hidden answer,
//! such as Code Breaker and Word Guess.

use std::collections::HashMap;
use std::hash::Hash;

/// Of `candidates` (the answers still possible), the guess whose worst feedback leaves
/// the fewest candidates, or `None` when there are none. Ties go to the earliest.
///
/// Comparing every candidate with every other takes `candidates.len()` squared feedback
/// calls, which is quick for the few hundred these games leave after their first guess.
///
/// # Arguments
///
/// * `candidates` - The answers that fit every feedback so far.
/// * `feedback` - The feedback a guess (first argument) earns against an answer.
pub(crate) fn fewest_left<T, F>(candidates: &[T], feedback: impl Fn(&T, &T) -> F) -> Option<&T>
where
    F: Eq + Hash,
{
    candidates.iter().min_by_key(|guess| {
        let mut groups: HashMap<F, usize> = HashMap::new();
        for answer in candidates {
            *groups.entry(feedback(guess, answer)).or_default() += 1;
        }
        groups.into_values().max().unwrap_or(0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guess_that_splits_best_wins() {
        // Feedback is whether the answer is above the guess: 2 splits 1..=4 into 2 and 2.
        let candidates = [1, 2, 3, 4];

        let best = fewest_left(&candidates, |guess, answer| answer > guess);

        assert_eq!(best, Some(&2));
        assert_eq!(fewest_left(&[0_u8; 0], |_, _| true), None);
    }
}
