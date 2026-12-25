//! Word Guess board: six rows of five letter tiles above an on-screen keyboard. Letters can
//! also be typed, with Backspace to erase and Enter to guess.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Button, Color32, FontId, Key, Modifiers, Painter, Rect, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use gameforge_core::random_seed;
use gameforge_core::word_guess::{GuessError, MAX_GUESSES, Mark, Status, WORD_LENGTH, WordGuess};
use serde::{Deserialize, Serialize};

use super::{KEY_ROWS, KEY_SIZE, key_row_indent, typed_letters};
use crate::game::Game;
use crate::keyboard::label_region;
use crate::stats::Outcome;

/// Largest tile side, in points.
const MAX_TILE: f32 = 64.0;
/// Width of the Enter and Back keys, in normal keys.
const WIDE_KEY: f32 = 1.6;

/// Fill and letter colors for each mark. Blue and orange stay distinct for colourblind
/// players, and the tiles also carry a bar or a dot (see [`paint_tile`]).
const fn mark_colors(mark: Mark) -> (Color32, Color32) {
    match mark {
        Mark::Exact => (Color32::from_rgb(0, 114, 178), Color32::WHITE),
        Mark::Present => (
            Color32::from_rgb(230, 159, 0),
            Color32::from_rgb(20, 20, 24),
        ),
        Mark::Absent => (Color32::from_rgb(88, 88, 96), Color32::WHITE),
    }
}

/// A key on the on-screen keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Press {
    Letter(char),
    Back,
    Enter,
}

/// The Word Guess game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct WordGuessGame {
    game: WordGuess,
    /// The letters of the guess being typed.
    input: String,
    /// Why the last guess was refused, until the next key.
    #[serde(skip)]
    refusal: Option<GuessError>,
}

impl WordGuessGame {
    /// Start a game whose word is picked by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            game: WordGuess::new(seed),
            input: String::with_capacity(WORD_LENGTH),
            refusal: None,
        }
    }

    /// Apply one key, from the on-screen or the real keyboard.
    fn press(&mut self, press: Press) {
        if self.game.status() != Status::Playing {
            return;
        }
        self.refusal = None;
        match press {
            Press::Letter(letter) if self.input.len() < WORD_LENGTH => {
                self.input.push(letter.to_ascii_uppercase());
            }
            Press::Letter(_) => {}
            Press::Back => {
                self.input.pop();
            }
            Press::Enter => match self.game.guess(&self.input) {
                Ok(_) => self.input.clear(),
                Err(error) => self.refusal = Some(error),
            },
        }
    }

    /// Keys pressed on the real keyboard this frame, unless a widget has focus.
    fn typed(ui: &Ui) -> Vec<Press> {
        if ui.memory(|memory| memory.focused().is_some()) {
            return Vec::new();
        }
        let mut presses: Vec<Press> = typed_letters(ui).into_iter().map(Press::Letter).collect();
        ui.input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::Backspace) {
                presses.push(Press::Back);
            }
            if input.consume_key(Modifiers::NONE, Key::Enter) {
                presses.push(Press::Enter);
            }
        });
        presses
    }

    /// The on-screen keyboard, with Enter and Back on the bottom row; returns the key
    /// clicked, if any.
    fn keyboard(&self, ui: &mut Ui) -> Option<Press> {
        let playing = self.game.status() == Status::Playing;
        let mut clicked = None;
        let last = KEY_ROWS.len() - 1;
        for (index, row) in KEY_ROWS.into_iter().enumerate() {
            ui.horizontal(|ui| {
                let wide = if index == last { 2.0 * WIDE_KEY } else { 0.0 };
                #[allow(clippy::cast_precision_loss)] // at most ten keys a row
                ui.add_space(key_row_indent(ui, row.len() as f32 + wide));
                let wide_key = |text: &str| {
                    Button::new(RichText::new(text).size(16.0))
                        .min_size(vec2(KEY_SIZE * WIDE_KEY, KEY_SIZE))
                };
                if index == last && ui.add_enabled(playing, wide_key("Enter")).clicked() {
                    clicked = Some(Press::Enter);
                }
                for letter in row.chars() {
                    let mut button = Button::new(RichText::new(letter.to_string()).size(18.0))
                        .min_size(vec2(KEY_SIZE, KEY_SIZE));
                    if let Some(mark) = self.game.letter_mark(letter) {
                        let (fill, ink) = mark_colors(mark);
                        button =
                            Button::new(RichText::new(letter.to_string()).size(18.0).color(ink))
                                .min_size(vec2(KEY_SIZE, KEY_SIZE))
                                .fill(fill);
                    }
                    if ui.add_enabled(playing, button).clicked() {
                        clicked = Some(Press::Letter(letter));
                    }
                }
                if index == last && ui.add_enabled(playing, wide_key("Back")).clicked() {
                    clicked = Some(Press::Back);
                }
            });
        }
        clicked
    }

    /// What guess row `row` shows, for screen readers: each letter with its mark, the
    /// letters being typed, or nothing yet.
    fn row_text(&self, row: usize) -> String {
        let guesses = self.game.guesses();
        let Some((word, marks)) = guesses.get(row) else {
            return if row == guesses.len() && !self.input.is_empty() {
                format!("Guess {}: typing {}", row + 1, self.input)
            } else {
                format!("Guess {}: empty", row + 1)
            };
        };
        let letters: Vec<String> = word
            .iter()
            .zip(marks)
            .map(|(&letter, mark)| {
                let mark = match mark {
                    Mark::Exact => "in the right place",
                    Mark::Present => "elsewhere in the word",
                    Mark::Absent => "not in the word",
                };
                format!("{} {mark}", char::from(letter))
            })
            .collect();
        format!("Guess {}: {}", row + 1, letters.join(", "))
    }

    /// Paint the six rows of tiles centred in `area`.
    fn paint(&self, ui: &Ui, area: Rect) {
        let painter = ui.painter_at(area);
        #[allow(clippy::cast_precision_loss)] // five columns, six rows
        let tile = (area.width() / WORD_LENGTH as f32)
            .min(area.height() / MAX_GUESSES as f32)
            .min(MAX_TILE);
        let gap = tile * 0.1;
        #[allow(clippy::cast_precision_loss)]
        let width = WORD_LENGTH as f32 * tile;
        let left = area.center().x - width / 2.0;
        let outline = ui.visuals().weak_text_color();
        let ink = ui.visuals().strong_text_color();
        let guesses = self.game.guesses();
        for row in 0..MAX_GUESSES {
            #[allow(clippy::cast_precision_loss)]
            let row_rect = Rect::from_min_size(
                pos2(left, area.top() + row as f32 * tile),
                vec2(width, tile),
            );
            label_region(ui, row_rect, ("guess", row), || {
                WidgetInfo::labeled(Role::Row, true, self.row_text(row))
            });
            for column in 0..WORD_LENGTH {
                #[allow(clippy::cast_precision_loss)]
                let min = pos2(left + column as f32 * tile, area.top() + row as f32 * tile);
                let rect = Rect::from_min_size(min, vec2(tile, tile)).shrink(gap / 2.0);
                if let Some((word, marks)) = guesses.get(row) {
                    paint_tile(&painter, rect, word[column], marks[column]);
                    continue;
                }
                painter.rect_stroke(rect, 4.0, Stroke::new(2.0, outline), StrokeKind::Inside);
                // The row being typed shows its letters in empty tiles.
                if row == guesses.len()
                    && let Some(&letter) = self.input.as_bytes().get(column)
                {
                    paint_letter(&painter, rect, letter, ink);
                }
            }
        }
    }
}

/// Paint a guessed letter's tile: its mark's color, plus a bar under an exact letter and a
/// dot under a present one, so the mark never rests on color alone.
fn paint_tile(painter: &Painter, rect: Rect, letter: u8, mark: Mark) {
    let (fill, ink) = mark_colors(mark);
    painter.rect_filled(rect, 4.0, fill);
    paint_letter(painter, rect, letter, ink);
    let below = pos2(rect.center().x, rect.bottom() - rect.height() * 0.12);
    match mark {
        Mark::Exact => {
            let half = rect.width() * 0.22;
            painter.line_segment(
                [below - vec2(half, 0.0), below + vec2(half, 0.0)],
                Stroke::new(rect.height() * 0.05, ink),
            );
        }
        Mark::Present => {
            painter.circle_filled(below, rect.height() * 0.05, ink);
        }
        Mark::Absent => {}
    }
}

/// Paint `letter` in the middle of `rect`.
fn paint_letter(painter: &Painter, rect: Rect, letter: u8, ink: Color32) {
    painter.text(
        rect.center() - vec2(0.0, rect.height() * 0.04),
        Align2::CENTER_CENTER,
        char::from(letter),
        FontId::proportional(rect.height() * 0.55),
        ink,
    );
}

impl Game for WordGuessGame {
    fn outcome(&self) -> Option<Outcome> {
        match self.game.status() {
            Status::Playing => None,
            Status::Won => Some(Outcome::Won),
            Status::Lost => Some(Outcome::Lost),
        }
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        let used = self.game.guesses().len();
        match self.game.status() {
            Status::Playing => match self.refusal {
                Some(error) => Cow::Owned(format!("Not allowed: {error}")),
                None if used == 0 => Cow::Borrowed("Type a five-letter guess and press Enter"),
                None => Cow::Owned(format!("Guess {} of {MAX_GUESSES}", used + 1)),
            },
            Status::Won => Cow::Owned(format!(
                "You found {} in {used} {}! Press New game",
                self.game.answer(),
                if used == 1 { "guess" } else { "guesses" }
            )),
            Status::Lost => Cow::Owned(format!(
                "Out of guesses: the word was {}. Press New game",
                self.game.answer()
            )),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        for press in Self::typed(ui) {
            self.press(press);
        }
        let playing = self.game.status() == Status::Playing;
        if ui
            .add_enabled(playing, Button::new("Hint"))
            .on_hover_text("Type a word that fits every clue so far")
            .clicked()
            && let Some(word) = self.game.hint()
        {
            self.input = word;
            self.refusal = None;
        }
        ui.separator();
        #[allow(clippy::cast_precision_loss)] // three rows
        let keyboard_height = KEY_ROWS.len() as f32 * (KEY_SIZE + ui.spacing().item_spacing.y);
        let size = vec2(
            ui.available_width(),
            (ui.available_height() - keyboard_height - 16.0).max(KEY_SIZE * 3.0),
        );
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        self.paint(ui, area);
        ui.add_space(8.0);
        if let Some(press) = self.keyboard(ui) {
            self.press(press);
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Event;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    #[test]
    fn hint_types_a_word_for_the_player_to_enter() {
        let mut harness = harness("CRANE");

        harness.get_by_label("Hint").click();
        harness.run();

        assert_eq!(harness.state().input.len(), WORD_LENGTH);
        assert!(harness.state().game.guesses().is_empty(), "not yet entered");
    }

    fn harness(answer: &str) -> Harness<'static, WordGuessGame> {
        let mut game = WordGuessGame::new(1);
        game.game = WordGuess::with_answer(answer).expect("valid answer");
        let mut harness = Harness::builder()
            .with_size([700.0, 640.0])
            .build_ui_state(|ui, game: &mut WordGuessGame| game.ui(ui), game);
        harness.run();
        harness
    }

    fn type_word(harness: &mut Harness<'_, WordGuessGame>, word: &str) {
        harness.event(Event::Text(word.to_owned()));
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();
    }

    #[test]
    fn typing_a_word_and_enter_makes_a_guess_and_colors_its_keys() {
        let mut harness = harness("CRANE");

        type_word(&mut harness, "slate");

        let state = harness.state();
        assert_eq!(state.game.guesses().len(), 1);
        assert_eq!(state.input, "");
        assert_eq!(state.game.letter_mark('E'), Some(Mark::Exact));
        assert_eq!(state.status(), "Guess 2 of 6");
    }

    #[test]
    fn on_screen_keys_type_erase_and_guess() {
        let mut harness = harness("CRANE");

        for key in ["C", "R", "A", "N", "X", "Back", "E", "Enter"] {
            harness.get_by_label(key).click();
            harness.run();
        }

        assert_eq!(harness.state().game.status(), Status::Won);
        assert_eq!(harness.state().outcome(), Some(Outcome::Won));
        assert_eq!(
            harness.state().status(),
            "You found CRANE in 1 guess! Press New game"
        );
    }

    #[test]
    fn a_short_guess_is_refused_and_a_sixth_miss_loses() {
        let mut harness = harness("CRANE");

        type_word(&mut harness, "abc");
        assert_eq!(
            harness.state().status(),
            "Not allowed: a guess needs exactly 5 letters"
        );
        harness.key_press(Key::Backspace);
        harness.key_press(Key::Backspace);
        harness.key_press(Key::Backspace);
        harness.run();
        for _ in 0..MAX_GUESSES {
            type_word(&mut harness, "moody");
        }

        assert_eq!(harness.state().outcome(), Some(Outcome::Lost));
        assert_eq!(
            harness.state().status(),
            "Out of guesses: the word was CRANE. Press New game"
        );
    }
}
