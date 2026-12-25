//! Pieces shared by the find-the-words games: the list of words to find, drawn by length
//! as blanks that fill in, and the message about the last word tried.

use eframe::egui::{Color32, Label, RichText, ScrollArea, TextWrapMode, Ui, vec2};
use gameforge_core::word_hunt::{Found, GuessError, WordHunt};

/// The fill of a found word.
const FOUND_FILL: Color32 = Color32::from_rgb(0, 114, 178);

/// What the last word tried did, shown until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feedback {
    /// A word counted.
    Scored {
        /// The word, as typed.
        word: String,
        /// How it counted.
        found: Found,
    },
    /// A word was refused.
    Refused(GuessError),
}

impl Feedback {
    /// The feedback for trying `word` with `result`.
    #[must_use]
    pub fn new(word: String, result: Result<Found, GuessError>) -> Self {
        match result {
            Ok(found) => Self::Scored { word, found },
            Err(error) => Self::Refused(error),
        }
    }

    /// A short sentence for the status bar, ending in a space.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::Scored {
                word,
                found: Found::Answer { points },
            } => format!("{}: +{points}. ", word.to_uppercase()),
            Self::Scored {
                word,
                found: Found::Bonus { points },
            } => format!("{}: +{points} bonus. ", word.to_uppercase()),
            Self::Refused(error) => format!("Not counted: {error}. "),
        }
    }
}

/// The words of `hunt` grouped by length, each as its first `visible(index)` letters then
/// blanks, with found words filled in color, then any bonus words.
///
/// # Arguments
///
/// * `ui` - Where to draw; the list scrolls in the space left.
/// * `hunt` - The words and what has been found.
/// * `visible` - How many letters of each answer to show.
/// * `over` - Whether the game has ended, which dims the words not found.
pub fn word_list(ui: &mut Ui, hunt: &WordHunt, visible: impl Fn(usize) -> usize, over: bool) {
    let answers = hunt.answers();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        let mut start = 0;
        while start < answers.len() {
            let length = answers[start].len();
            let end = start + answers[start..].partition_point(|word| word.len() == length);
            ui.label(RichText::new(format!("{length} letters")).strong());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 6.0);
                for (index, word) in answers.iter().enumerate().take(end).skip(start) {
                    let chip = Chip {
                        word,
                        visible: visible(index),
                        found: hunt.is_found(index),
                        over,
                    };
                    chip.show(ui);
                }
            });
            ui.add_space(6.0);
            start = end;
        }
        if !hunt.bonus().is_empty() {
            let bonus = hunt.bonus().join(", ").to_uppercase();
            ui.label(format!("Bonus words: {bonus}"));
        }
    });
}

/// One word in the list.
struct Chip<'a> {
    word: &'a str,
    visible: usize,
    found: bool,
    over: bool,
}

impl Chip<'_> {
    /// Draw the visible letters then underscores, spaced, on a shaded patch.
    fn show(&self, ui: &mut Ui) {
        let text: String = self
            .word
            .chars()
            .enumerate()
            .map(|(position, letter)| {
                if position < self.visible {
                    letter.to_ascii_uppercase()
                } else {
                    '_'
                }
            })
            .flat_map(|letter| [letter, ' '])
            .collect();
        // Each word sits on its own patch so neighboring blanks do not run together.
        let rich = RichText::new(format!(" {text}")).monospace().size(16.0);
        let rich = if self.found {
            rich.color(Color32::WHITE).background_color(FOUND_FILL)
        } else if self.over {
            rich.weak().background_color(ui.visuals().faint_bg_color)
        } else {
            rich.background_color(ui.visuals().faint_bg_color)
        };
        // Extend keeps a word on one line: the row wraps between words, never inside one.
        ui.add(Label::new(rich).wrap_mode(TextWrapMode::Extend));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_describes_scores_bonuses_and_refusals() {
        let answer = Feedback::new("tan".into(), Ok(Found::Answer { points: 1 }));
        let bonus = Feedback::new("nap".into(), Ok(Found::Bonus { points: 2 }));
        let refused = Feedback::new("xx".into(), Err(GuessError::TooShort));

        assert_eq!(answer.describe(), "TAN: +1. ");
        assert_eq!(bonus.describe(), "NAP: +2 bonus. ");
        assert_eq!(
            refused.describe(),
            "Not counted: words need at least three letters. "
        );
    }
}
