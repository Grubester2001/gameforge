//! Hangman board: the gallows drawing, the word as blanks, the hint and an on-screen
//! keyboard. Letters can also be typed on the real keyboard.

use std::borrow::Cow;

use eframe::egui::{
    Align, Align2, Button, Color32, ComboBox, FontId, Key, Layout, Painter, Pos2, Rect, RichText,
    Role, Sense, Stroke, TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use gameforge_core::hangman::{
    CATEGORIES, GuessError, Hangman, MAX_LENGTH, MAX_MISSES, Status, WordError,
};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::{HintRequest, KEY_ROWS, KEY_SIZE, key_row_indent, paint_hint, typed_letters};
use crate::game::Game;
use crate::keyboard::label_region;
use crate::stats::Outcome;

/// Letters that were found, and the colour of a key guessed right. Blue and vermilion stay
/// distinct for colourblind players, unlike green and red.
const HIT: Color32 = Color32::from_rgb(0, 114, 178);
/// Letters guessed wrong, and those revealed after a loss.
const MISS: Color32 = Color32::from_rgb(213, 94, 0);
/// Largest letter on the board, in points.
const MAX_LETTER: f32 = 44.0;

/// Who chooses the word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Mode {
    /// A random word from the built-in lists.
    Computer,
    /// One person types the word and another guesses it.
    TwoPlayers,
}

/// The Hangman game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct HangmanGame {
    mode: Mode,
    /// The chosen word list, or `None` for any.
    category: Option<usize>,
    /// The game in progress, or `None` while the secret word is being typed.
    game: Option<Hangman>,
    /// The secret word as it is being typed.
    secret: String,
    /// Why the typed word was refused.
    #[serde(skip)]
    word_error: Option<WordError>,
    /// Why the last guess was refused, until the next guess.
    #[serde(skip)]
    refusal: Option<GuessError>,
    #[serde(skip)]
    hint: HintRequest,
}

impl HangmanGame {
    /// Start a game against a random word from any category.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            mode: Mode::Computer,
            category: None,
            game: Some(Hangman::new(seed, None)),
            secret: String::new(),
            word_error: None,
            refusal: None,
            hint: HintRequest::default(),
        }
    }

    /// The letter to frame on the keyboard, once the player has asked for a hint.
    fn hinted_letter(&self) -> Option<char> {
        let game = self.game.as_ref()?;
        game.hint()
            .filter(|_| self.hint.showing(game.letters_guessed()))
    }

    /// Deal a fresh word, or go back to typing one in a two-player game.
    fn restart(&mut self) {
        self.refusal = None;
        self.word_error = None;
        self.secret.clear();
        self.game = match self.mode {
            Mode::Computer => Some(Hangman::new(random_seed(), self.category)),
            Mode::TwoPlayers => None,
        };
    }

    fn guess(&mut self, letter: char) {
        if let Some(game) = &mut self.game {
            self.refusal = game.guess(letter).err();
        }
    }

    fn start_two_player(&mut self) {
        match Hangman::with_word(&self.secret) {
            Ok(game) => {
                self.game = Some(game);
                self.secret.clear();
                self.word_error = None;
            }
            Err(error) => self.word_error = Some(error),
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (mode, label) in [
                (Mode::Computer, "Computer picks the word"),
                (Mode::TwoPlayers, "Two players"),
            ] {
                if ui.selectable_label(self.mode == mode, label).clicked() && self.mode != mode {
                    self.mode = mode;
                    self.restart();
                }
            }
            if self.mode == Mode::Computer {
                ui.separator();
                let name = |index: Option<usize>| {
                    index
                        .and_then(|index| CATEGORIES.get(index))
                        .map_or("Any category", |category| category.name)
                };
                let before = self.category;
                ComboBox::from_label("Category")
                    .selected_text(name(self.category))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.category, None, name(None));
                        for index in 0..CATEGORIES.len() {
                            ui.selectable_value(&mut self.category, Some(index), name(Some(index)));
                        }
                    });
                if self.category != before {
                    self.restart();
                }
            }
            if let Some(game) = &self.game {
                ui.separator();
                let playing = game.status() == Status::Playing;
                self.hint.button(ui, playing, game.letters_guessed());
            }
        });
        ui.separator();
    }

    /// The box where the first player types the secret word.
    fn setup(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.2);
            ui.heading("Player 1: type a secret word for Player 2 to guess");
            ui.label("Letters and spaces only. The word is hidden as you type.");
            ui.add_space(8.0);
            let label = ui.label("Secret word").id;
            let field = ui
                .add(
                    TextEdit::singleline(&mut self.secret)
                        .password(true)
                        .char_limit(MAX_LENGTH)
                        .desired_width(260.0),
                )
                .labelled_by(label);
            let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if ui.button("Start").clicked() || entered {
                self.start_two_player();
            }
            if let Some(error) = self.word_error {
                ui.colored_label(MISS, format!("Not allowed: {error}"));
            }
        });
    }

    fn keyboard(&mut self, ui: &mut Ui) {
        let Some(game) = &self.game else {
            return;
        };
        let playing = game.status() == Status::Playing;
        let hinted = self.hinted_letter();
        let mut clicked = None;
        for row in KEY_ROWS {
            // Centre each row by padding it on the left.
            ui.horizontal(|ui| {
                #[allow(clippy::cast_precision_loss)] // at most ten keys a row
                ui.add_space(key_row_indent(ui, row.len() as f32));
                for letter in row.chars() {
                    let guessed = game.is_guessed(letter);
                    let mut button = Button::new(RichText::new(letter.to_string()).size(18.0))
                        .min_size(vec2(KEY_SIZE, KEY_SIZE));
                    if guessed {
                        button = button.fill(if game.contains(letter) { HIT } else { MISS });
                    }
                    let key = ui.add_enabled(playing && !guessed, button);
                    if hinted == Some(letter) {
                        paint_hint(ui.painter(), key.rect);
                    }
                    if key.clicked() {
                        clicked = Some(letter);
                    }
                }
            });
        }
        if let Some(letter) = clicked {
            self.guess(letter);
        }
    }

    fn paint(&self, ui: &Ui, area: Rect) {
        let Some(game) = &self.game else {
            return;
        };
        let painter = ui.painter_at(area);
        let ink = ui.visuals().text_color();
        let side = area.height().min(area.width() * 0.4);
        let gallows = Rect::from_min_size(area.left_top(), vec2(side, side)).shrink(side * 0.06);
        paint_gallows(&painter, gallows, game.misses(), ink);

        let text_left = gallows.right() + side * 0.1;
        let width = area.right() - text_left;
        let hint = game
            .category()
            .map_or(Cow::Borrowed("A word chosen by Player 1"), |name| {
                Cow::Owned(format!("Category: {name}"))
            });
        let small = FontId::proportional(18.0);
        painter.text(
            pos2(text_left, gallows.top()),
            Align2::LEFT_TOP,
            hint.as_ref(),
            small.clone(),
            ink,
        );

        let status = game.status();
        let length = game.word().chars().count().max(1);
        #[allow(clippy::cast_precision_loss)] // at most 24 characters
        let cell = (width / length as f32).min(MAX_LETTER * 1.3);
        let baseline = gallows.center().y;
        for (index, (shown, actual)) in game.revealed().zip(game.word().chars()).enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let center = pos2(text_left + (index as f32 + 0.5) * cell, baseline);
            if actual == ' ' {
                continue;
            }
            let half = cell * 0.38;
            painter.line_segment(
                [center + vec2(-half, 4.0), center + vec2(half, 4.0)],
                Stroke::new(2.0, ink),
            );
            let (letter, color) = match (shown, status) {
                (Some(letter), Status::Won) => (letter, HIT),
                (Some(letter), _) => (letter, ink),
                (None, Status::Lost) => (actual, MISS),
                (None, _) => continue,
            };
            painter.text(
                center,
                Align2::CENTER_BOTTOM,
                letter,
                FontId::monospace(cell / 1.3),
                color,
            );
        }

        let wrong: String = ('A'..='Z')
            .filter(|&letter| game.is_guessed(letter) && !game.contains(letter))
            .flat_map(|letter| [letter, ' '])
            .collect();
        let misses = format!(
            "Misses ({} of {MAX_MISSES}): {}",
            game.misses(),
            wrong.trim_end()
        );
        let board = Rect::from_min_max(pos2(text_left, gallows.top()), gallows.right_bottom());
        label_region(ui, board.with_max_x(area.right()), "word", || {
            // Blanks read as "blank", so "C blank T" says what is still to find.
            let word: Vec<String> = game
                .revealed()
                .zip(game.word().chars())
                .map(|(shown, actual)| match (shown, actual) {
                    (_, ' ') => "space".to_owned(),
                    (Some(letter), _) => letter.to_string(),
                    (None, _) => "blank".to_owned(),
                })
                .collect();
            let text = format!("{hint}. Word: {}. {misses}", word.join(" "));
            WidgetInfo::labeled(Role::Label, true, text)
        });
        painter.text(
            pos2(text_left, gallows.bottom()),
            Align2::LEFT_BOTTOM,
            misses.as_str(),
            small,
            ink,
        );
    }
}

/// Draw the gallows and one body part per miss inside `area`.
fn paint_gallows(painter: &Painter, area: Rect, misses: u8, ink: Color32) {
    let stroke = Stroke::new((area.width() * 0.025).max(2.0), ink);
    // Positions as fractions of the area, so the drawing scales with the window.
    let at = |x: f32, y: f32| -> Pos2 { area.left_top() + vec2(x, y) * area.size() };
    for (from, to) in [
        ((0.05, 1.0), (0.6, 1.0)),
        ((0.2, 1.0), (0.2, 0.0)),
        ((0.2, 0.0), (0.7, 0.0)),
        ((0.2, 0.15), (0.35, 0.0)),
        ((0.7, 0.0), (0.7, 0.12)),
    ] {
        painter.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
    }
    let head_radius = area.width() * 0.08;
    if misses >= 1 {
        painter.circle_stroke(at(0.7, 0.12) + vec2(0.0, head_radius), head_radius, stroke);
    }
    let parts = [
        ((0.7, 0.28), (0.7, 0.58)),
        ((0.7, 0.35), (0.58, 0.48)),
        ((0.7, 0.35), (0.82, 0.48)),
        ((0.7, 0.58), (0.6, 0.78)),
        ((0.7, 0.58), (0.8, 0.78)),
    ];
    for (from, to) in parts.iter().take(usize::from(misses.saturating_sub(1))) {
        painter.line_segment([at(from.0, from.1), at(to.0, to.1)], stroke);
    }
}

impl Game for HangmanGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.as_ref().and_then(|game| match game.status() {
            Status::Won => Some(Outcome::Won),
            Status::Lost => Some(Outcome::Lost),
            Status::Playing => None,
        })
    }

    fn new_game(&mut self) {
        self.restart();
    }

    fn status(&self) -> Cow<'_, str> {
        let Some(game) = &self.game else {
            return Cow::Borrowed("Player 1: type the secret word, then press Start");
        };
        if let Some(refusal) = self.refusal {
            return Cow::Owned(format!("Not allowed: {refusal}"));
        }
        let left = MAX_MISSES - game.misses();
        match game.status() {
            Status::Playing => Cow::Owned(format!(
                "Click or type a letter: {left} wrong {} left",
                if left == 1 { "guess" } else { "guesses" }
            )),
            Status::Won => Cow::Owned(format!(
                "You found {} with {} wrong guesses! Press New game",
                game.word(),
                game.misses()
            )),
            Status::Lost => Cow::Owned(format!(
                "Out of guesses: the word was {}. Press New game",
                game.word()
            )),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        if self.game.is_none() {
            self.setup(ui);
            return;
        }
        for letter in typed_letters(ui) {
            self.guess(letter);
        }
        #[allow(clippy::cast_precision_loss)] // three rows
        let keyboard_height = KEY_ROWS.len() as f32 * (KEY_SIZE + ui.spacing().item_spacing.y);
        let size = vec2(
            ui.available_width(),
            (ui.available_height() - keyboard_height - 16.0).max(KEY_SIZE * 3.0),
        );
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        self.paint(ui, area);
        ui.with_layout(Layout::top_down(Align::Min), |ui| self.keyboard(ui));
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Event;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(game: HangmanGame) -> Harness<'static, HangmanGame> {
        Harness::builder()
            .with_size([900.0, 650.0])
            .build_ui_state(|ui, game: &mut HangmanGame| game.ui(ui), game)
    }

    fn with_word(word: &str) -> HangmanGame {
        let mut game = HangmanGame::new(1);
        game.game = Some(Hangman::with_word(word).expect("valid word"));
        game
    }

    #[test]
    fn hint_frames_a_letter_until_the_next_guess() {
        let mut harness = harness(with_word("ZEBRA"));
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();
        assert_eq!(harness.state().hinted_letter(), Some('E'));
        harness.state_mut().guess('E');
        harness.run();

        assert_eq!(harness.state().hinted_letter(), None);
    }

    #[test]
    fn clicking_keys_guesses_letters() {
        let mut harness = harness(with_word("JAZZ"));
        harness.run();

        harness.get_by_label("Z").click();
        harness.run();
        harness.get_by_label("Q").click();
        harness.run();

        let game = harness.state().game.as_ref().expect("playing");
        assert!(game.is_guessed('Z') && game.is_guessed('Q'));
        assert_eq!(game.misses(), 1);
        assert!(harness.state().status().contains("5 wrong guesses left"));
    }

    #[test]
    fn typing_on_the_keyboard_guesses_and_repeats_are_explained() {
        let mut harness = harness(with_word("JAZZ"));
        harness.run();

        harness.event(Event::Text(String::from("aa")));
        harness.run();

        let state = harness.state();
        assert!(state.game.as_ref().is_some_and(|game| game.is_guessed('A')));
        assert_eq!(state.status(), "Not allowed: A was already guessed");
    }

    #[test]
    fn winning_and_losing_are_announced() {
        let mut won = with_word("JAZZ");
        for letter in "JAZ".chars() {
            won.guess(letter);
        }
        let mut lost = with_word("JAZZ");
        for letter in "BCDEFG".chars() {
            lost.guess(letter);
        }

        assert!(
            won.status()
                .starts_with("You found JAZZ with 0 wrong guesses")
        );
        assert!(
            lost.status()
                .starts_with("Out of guesses: the word was JAZZ")
        );
    }

    #[test]
    fn two_players_type_a_secret_word_first() {
        let mut harness = harness(HangmanGame::new(1));
        harness.run();
        harness.get_by_label("Two players").click();
        harness.run();
        assert!(harness.state().game.is_none());

        harness.get_by_label("Secret word").click();
        harness.run();
        harness.get_by_label("Secret word").type_text("ab");
        harness.run();
        harness.get_by_label("Start").click();
        harness.run();
        assert_eq!(harness.state().word_error, Some(WordError::TooShort));

        harness.get_by_label("Secret word").click();
        harness.run();
        harness.get_by_label("Secret word").type_text("c");
        harness.run();
        harness.get_by_label("Start").click();
        harness.run();

        let game = harness.state().game.as_ref().expect("playing");
        assert_eq!(game.word(), "ABC");
        assert_eq!(game.category(), None);
    }

    #[test]
    fn choosing_a_category_deals_from_it() {
        let mut game = HangmanGame::new(1);
        game.category = Some(2);

        game.new_game();

        let word = game.game.as_ref().expect("playing").word().to_owned();
        assert!(CATEGORIES[2].words.contains(&word.as_str()));
    }
}
