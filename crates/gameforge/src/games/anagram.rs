//! Anagram board: seven letter tiles, the word being built, and the hidden answers listed
//! by length as blanks that fill in as they are found.

use std::borrow::Cow;

use eframe::egui::{Button, Key, Modifiers, RichText, Ui, vec2};
use gameforge_core::anagram::{Anagram, LETTERS};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::word_list::{Feedback, word_list};
use super::{hints_used, typed_letters};
use crate::game::Game;
use crate::stats::Outcome;

/// Side of a letter tile, in points.
const TILE: f32 = 56.0;

/// Gap between letter tiles, in points.
const TILE_GAP: f32 = 8.0;

/// Anagram as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct AnagramGame {
    puzzle: Anagram,
    /// The tiles spelling the word being built, in order.
    entry: Vec<usize>,
    #[serde(skip)]
    feedback: Option<Feedback>,
}

impl AnagramGame {
    /// Start a puzzle picked by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            puzzle: Anagram::new(seed),
            entry: Vec::with_capacity(LETTERS),
            feedback: None,
        }
    }

    /// The word being built, in uppercase.
    fn entry_word(&self) -> String {
        let letters = self.puzzle.letters();
        self.entry.iter().map(|&tile| letters[tile]).collect()
    }

    /// Add tile `tile` to the word, unless it is already in it.
    fn push_tile(&mut self, tile: usize) {
        if !self.entry.contains(&tile) {
            self.entry.push(tile);
            self.feedback = None;
        }
    }

    /// Add the first unused tile showing `letter`, if any.
    fn push_letter(&mut self, letter: char) {
        let letter = letter.to_ascii_uppercase();
        let free = self
            .puzzle
            .letters()
            .iter()
            .enumerate()
            .position(|(tile, &shown)| shown == letter && !self.entry.contains(&tile));
        if let Some(tile) = free {
            self.push_tile(tile);
        }
    }

    /// Try the word being built and clear it.
    fn enter(&mut self) {
        if self.entry.is_empty() {
            return;
        }
        let word = self.entry_word();
        self.entry.clear();
        let result = self.puzzle.guess(&word);
        self.feedback = Some(Feedback::new(word, result));
    }

    /// Apply the real keyboard: letters, Backspace and Enter, unless a widget has focus.
    fn handle_keys(&mut self, ui: &Ui) {
        if ui.memory(|memory| memory.focused().is_some()) || self.puzzle.is_revealed() {
            return;
        }
        for letter in typed_letters(ui) {
            self.push_letter(letter);
        }
        let (back, enter) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::NONE, Key::Backspace),
                input.consume_key(Modifiers::NONE, Key::Enter),
            )
        });
        if back {
            self.entry.pop();
        }
        if enter {
            self.enter();
        }
    }

    /// Shuffle, Hint and Give up, then Enter, Back and Clear for the word being built.
    fn toolbar(&mut self, ui: &mut Ui) {
        let playing = !self.puzzle.is_revealed();
        let has_entry = playing && !self.entry.is_empty();
        ui.horizontal(|ui| {
            if ui.add_enabled(playing, Button::new("Shuffle")).clicked() {
                self.entry.clear();
                self.puzzle.shuffle();
            }
            let hint = Button::new("Hint");
            if ui
                .add_enabled(playing && !self.puzzle.hunt().found_all(), hint)
                .on_hover_text("Show one more letter of the shortest word not found")
                .clicked()
            {
                self.puzzle.hint();
            }
            if ui.add_enabled(playing, Button::new("Give up")).clicked() {
                self.entry.clear();
                self.puzzle.reveal();
            }
            ui.separator();
            if ui.add_enabled(has_entry, Button::new("Enter")).clicked() {
                self.enter();
            }
            if ui.add_enabled(has_entry, Button::new("Back")).clicked() {
                self.entry.pop();
            }
            if ui.add_enabled(has_entry, Button::new("Clear")).clicked() {
                self.entry.clear();
            }
        });
    }

    /// The seven tiles, centered; tiles in the word being built are dimmed.
    fn tiles(&mut self, ui: &mut Ui) {
        let playing = !self.puzzle.is_revealed();
        // Exact: seven tiles.
        #[allow(clippy::cast_precision_loss)]
        let row = LETTERS as f32 * (TILE + TILE_GAP);
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - row) / 2.0).max(0.0));
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for (tile, letter) in self.puzzle.letters().into_iter().enumerate() {
                let used = self.entry.contains(&tile);
                let text = RichText::new(letter.to_string()).size(TILE * 0.5).strong();
                let button = Button::new(text).min_size(vec2(TILE, TILE));
                if ui.add_enabled(playing && !used, button).clicked() {
                    self.push_tile(tile);
                }
            }
        });
    }

    /// The word being built, centered under the tiles.
    fn entry_word_label(&self, ui: &mut Ui) {
        let word = self.entry_word();
        // A blank keeps the row's height while nothing is typed.
        let shown = if word.is_empty() {
            " ".to_owned()
        } else {
            word
        };
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(shown).size(TILE * 0.6).strong().monospace());
        });
    }
}

impl Game for AnagramGame {
    fn outcome(&self) -> Option<Outcome> {
        if self.puzzle.found_full_word() {
            Some(Outcome::Won)
        } else {
            self.puzzle.is_revealed().then_some(Outcome::Lost)
        }
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        let found = self.puzzle.hunt().found_count();
        let total = self.puzzle.hunt().answers().len();
        let score = self.puzzle.hunt().score();
        let hints = hints_used(self.puzzle.hints());
        let tally = format!("{found} of {total} words, {score} points{hints}");
        let lead = match &self.feedback {
            Some(feedback) => feedback.describe(),
            None if self.puzzle.is_revealed() => "Answers shown. ".to_owned(),
            None if self.puzzle.hunt().found_all() => "Every word found! ".to_owned(),
            None => String::new(),
        };
        Cow::Owned(format!("{lead}{tally}"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.handle_keys(ui);
        self.toolbar(ui);
        ui.separator();
        ui.add_space(8.0);
        self.tiles(ui);
        ui.add_space(8.0);
        self.entry_word_label(ui);
        ui.separator();
        let puzzle = &self.puzzle;
        word_list(
            ui,
            puzzle.hunt(),
            |index| puzzle.visible_letters(index),
            puzzle.is_revealed(),
        );
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Event;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness() -> Harness<'static, AnagramGame> {
        let mut harness = Harness::builder().with_size([700.0, 640.0]).build_ui_state(
            |ui, game: &mut AnagramGame| game.ui(ui),
            AnagramGame::new(5),
        );
        harness.run();
        harness
    }

    fn type_word(harness: &mut Harness<'_, AnagramGame>, word: &str) {
        harness.event(Event::Text(word.to_owned()));
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
    }

    #[test]
    fn typing_an_answer_and_enter_finds_it() {
        let mut harness = harness();
        let word = harness.state().puzzle.hunt().answers()[0].clone();

        type_word(&mut harness, &word);

        assert!(harness.state().puzzle.hunt().is_found(0));
        assert_eq!(harness.state().entry, [] as [usize; 0]);
        assert!(harness.state().status().contains("+1"));
    }

    #[test]
    fn typed_letters_must_be_on_the_tiles() {
        let mut harness = harness();
        let letters = harness.state().puzzle.letters();
        let missing = ('A'..='Z')
            .find(|letter| !letters.contains(letter))
            .expect("seven tiles cannot hold every letter");

        harness.event(Event::Text(format!("{missing}{}", letters[0])));
        harness.run();

        assert_eq!(harness.state().entry, [0]);
    }

    #[test]
    fn clicking_tiles_builds_a_word_and_back_removes_a_letter() {
        let mut harness = harness();
        let letters = harness.state().puzzle.letters();

        harness
            .get_all_by_label(&letters[1].to_string())
            .next()
            .expect("tile")
            .click();
        harness.run();
        harness
            .get_all_by_label(&letters[2].to_string())
            .next()
            .expect("tile")
            .click();
        harness.run();
        assert_eq!(harness.state().entry.len(), 2);

        harness.get_by_label("Back").click();
        harness.run();

        assert_eq!(harness.state().entry.len(), 1);
    }

    #[test]
    fn a_refused_word_says_why() {
        let mut harness = harness();
        let letters = harness.state().puzzle.letters();

        type_word(&mut harness, &letters[..2].iter().collect::<String>());

        assert!(harness.state().status().contains("at least three letters"));
    }

    #[test]
    fn giving_up_loses_and_shows_every_answer() {
        let mut harness = harness();

        harness.get_by_label("Give up").click();
        harness.run();

        let game = harness.state();
        assert_eq!(game.outcome(), Some(Outcome::Lost));
        let last = game.puzzle.hunt().answers().len() - 1;
        assert_eq!(
            game.puzzle.visible_letters(last),
            game.puzzle.hunt().answers()[last].len()
        );
    }

    #[test]
    fn finding_the_full_word_wins() {
        let mut harness = harness();
        let full = harness
            .state()
            .puzzle
            .hunt()
            .answers()
            .iter()
            .find(|word| word.len() == LETTERS)
            .expect("a seven-letter answer")
            .clone();

        type_word(&mut harness, &full);

        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
    }

    #[test]
    fn hint_shows_a_letter() {
        let mut harness = harness();

        harness.get_by_label("Hint").click();
        harness.run();

        assert_eq!(harness.state().puzzle.visible_letters(0), 1);
        assert!(harness.state().status().contains("1 hint"));
    }
}
