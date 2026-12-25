//! Code Breaker board: guess rows with feedback pegs, a color palette and keyboard entry.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Button, Color32, FontId, Key, Painter, Pos2, Rect, RichText, Role, Sense, Stroke, Ui,
    WidgetInfo, pos2, vec2,
};
use gameforge_core::code_breaker::{
    COLORS, Code, CodeBreaker, Feedback, MAX_GUESSES, PEGS, Status,
};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::keyboard::label_region;
use crate::look::{Look, okabe_ito};
use crate::stats::Outcome;

/// Peg colors with their names and the letter drawn on each peg, so colors never have to
/// be told apart by hue alone.
const PALETTE: [(Color32, &str, &str); COLORS as usize] = [
    (Color32::from_rgb(229, 57, 53), "Red", "R"),
    (Color32::from_rgb(67, 160, 71), "Green", "G"),
    (Color32::from_rgb(66, 135, 245), "Blue", "B"),
    (Color32::from_rgb(240, 196, 64), "Yellow", "Y"),
    (Color32::from_rgb(142, 68, 173), "Purple", "P"),
    (Color32::from_rgb(255, 143, 0), "Orange", "O"),
];
/// [`PALETTE`] in [`okabe_ito`] colors, for the color-blind setting.
const COLOR_BLIND_PALETTE: [(Color32, &str, &str); COLORS as usize] = [
    (okabe_ito::VERMILION, "Red", "R"),
    (okabe_ito::BLUISH_GREEN, "Green", "G"),
    (okabe_ito::BLUE, "Blue", "B"),
    (okabe_ito::YELLOW, "Yellow", "Y"),
    (okabe_ito::REDDISH_PURPLE, "Purple", "P"),
    (okabe_ito::ORANGE, "Orange", "O"),
];

/// The peg colors for the look in effect in `ctx`.
fn palette(ctx: &eframe::egui::Context) -> &'static [(Color32, &'static str, &'static str)] {
    if Look::of(ctx).color_blind {
        &COLOR_BLIND_PALETTE
    } else {
        &PALETTE
    }
}
const COLOR_KEYS: [Key; COLORS as usize] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
];
const PEG_INK: Color32 = Color32::from_rgb(20, 20, 24);
/// Tallest row in points.
const MAX_ROW: f32 = 44.0;

/// The Code Breaker game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct CodeBreakerGame {
    game: CodeBreaker,
    /// Pegs placed so far in the guess being built.
    current: Vec<u8>,
}

impl CodeBreakerGame {
    /// Start a game whose secret is chosen by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            game: CodeBreaker::new(seed),
            current: Vec::with_capacity(PEGS),
        }
    }

    fn add_peg(&mut self, color: u8) {
        if self.current.len() < PEGS {
            self.current.push(color);
        }
    }

    fn submit(&mut self) {
        if let Ok(guess) = Code::try_from(self.current.as_slice())
            && self.game.guess(guess).is_ok()
        {
            self.current.clear();
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        let playing = self.game.status() == Status::Playing;
        ui.horizontal(|ui| {
            for (color, (fill, name, _)) in (0..COLORS).zip(palette(ui.ctx())) {
                let label = RichText::new(*name).color(PEG_INK);
                let button = Button::new(label).fill(*fill);
                if ui.add_enabled(playing, button).clicked() {
                    self.add_peg(color);
                }
            }
            ui.separator();
            let full = self.current.len() == PEGS;
            if ui
                .add_enabled(playing && full, Button::new("Submit"))
                .clicked()
            {
                self.submit();
            }
            if ui
                .add_enabled(playing, Button::new("Hint"))
                .on_hover_text("Fill in a guess that fits every answer so far")
                .clicked()
                && let Some(code) = self.game.hint()
            {
                self.current = code.to_vec();
            }
        });
        ui.separator();
        if !playing {
            return;
        }
        let (color, back, enter) = ui.input(|input| {
            (
                COLOR_KEYS.iter().position(|&key| input.key_pressed(key)),
                input.key_pressed(Key::Backspace),
                input.key_pressed(Key::Enter),
            )
        });
        if let Some(color) = color.and_then(|color| u8::try_from(color).ok()) {
            self.add_peg(color);
        }
        if back {
            self.current.pop();
        }
        if enter {
            self.submit();
        }
    }

    /// The secret row, then one row per guess: number, four pegs and feedback.
    fn paint_board(&self, ui: &mut Ui) {
        let area = ui.available_rect_before_wrap();
        #[allow(clippy::cast_precision_loss)] // 10 guesses
        let rows = MAX_GUESSES as f32 + 1.5;
        let row = (area.height() / rows).min(area.width() / 7.0).min(MAX_ROW);
        let size = vec2(row * 7.0, row * rows);
        let board = Rect::from_center_size(pos2(area.center().x, area.top() + size.y / 2.0), size);
        ui.allocate_rect(board, Sense::hover());
        let painter = ui.painter();
        let ink = ui.visuals().text_color();
        let hole = ui.visuals().extreme_bg_color;

        let secret_row = Rect::from_min_size(board.min, vec2(size.x, row));
        let secret = self.game.revealed_secret();
        label_region(ui, secret_row, "secret", || {
            let text = secret.map_or_else(
                || "Secret code: hidden".to_owned(),
                |code| format!("Secret code: {}", peg_names(code.map(Some))),
            );
            WidgetInfo::labeled(Role::Row, true, text)
        });
        for peg in 0..PEGS {
            let center = peg_center(secret_row, peg);
            if let Some(code) = secret {
                paint_peg(painter, center, row, Some(code[peg]));
            } else {
                painter.circle_filled(center, row * 0.32, hole);
                let font = FontId::proportional(row * 0.4);
                painter.text(center, Align2::CENTER_CENTER, "?", font, ink);
            }
        }
        let line_y = secret_row.bottom() + row * 0.25;
        let line = Stroke::new(1.0, ui.visuals().weak_text_color());
        painter.line_segment(
            [pos2(board.left(), line_y), pos2(board.right(), line_y)],
            line,
        );

        let guesses = self.game.guesses();
        for number in 0..MAX_GUESSES {
            #[allow(clippy::cast_precision_loss)] // 10 guesses
            let top = board.top() + row * (number as f32 + 1.5);
            let rect = Rect::from_min_size(pos2(board.left(), top), vec2(size.x, row));
            let font = FontId::proportional(row * 0.35);
            let label = (number + 1).to_string();
            painter.text(
                pos2(rect.left() + row * 0.4, rect.center().y),
                Align2::CENTER_CENTER,
                label,
                font,
                ui.visuals().weak_text_color(),
            );
            let pegs: [Option<u8>; PEGS] = match guesses.get(number) {
                Some((code, _)) => code.map(Some),
                None if number == guesses.len() => {
                    std::array::from_fn(|peg| self.current.get(peg).copied())
                }
                None => [None; PEGS],
            };
            label_region(ui, rect, ("guess", number), || {
                let score = guesses.get(number).map_or(Cow::Borrowed(""), |(_, feedback)| {
                    Cow::Owned(format!(
                        "; {} right color in the right place, {} right color in the wrong place",
                        feedback.black, feedback.white
                    ))
                });
                let text = format!("Guess {}: {}{score}", number + 1, peg_names(pegs));
                WidgetInfo::labeled(Role::Row, true, text)
            });
            for (peg, color) in pegs.into_iter().enumerate() {
                let center = peg_center(rect, peg);
                match color {
                    Some(_) => paint_peg(painter, center, row, color),
                    None => {
                        painter.circle_filled(center, row * 0.15, hole);
                    }
                }
            }
            if let Some((_, feedback)) = guesses.get(number) {
                paint_feedback(painter, rect, *feedback, ink);
            }
        }
    }
}

/// A row of pegs as words for screen readers, such as "Red, Blue, empty, empty".
fn peg_names(pegs: [Option<u8>; PEGS]) -> String {
    pegs.map(|peg| peg.map_or("empty", |color| PALETTE[usize::from(color)].1))
        .join(", ")
}

/// Where peg `peg` of a row sits: after the guess number, one row-height apart.
fn peg_center(row: Rect, peg: usize) -> Pos2 {
    #[allow(clippy::cast_precision_loss)] // 4 pegs
    let x = row.left() + row.height() * (1.4 + peg as f32 * 1.05);
    pos2(x, row.center().y)
}

/// A colored peg with its letter.
fn paint_peg(painter: &Painter, center: Pos2, row: f32, color: Option<u8>) {
    let Some((fill, _, letter)) =
        color.and_then(|color| palette(painter.ctx()).get(usize::from(color)))
    else {
        return;
    };
    painter.circle(center, row * 0.36, *fill, Stroke::new(1.0, PEG_INK));
    let font = FontId::proportional(row * 0.36);
    painter.text(center, Align2::CENTER_CENTER, *letter, font, PEG_INK);
}

/// Feedback pegs in a 2x2 block right of the guess: black first, then white.
fn paint_feedback(painter: &Painter, row: Rect, feedback: Feedback, ink: Color32) {
    let origin = pos2(row.left() + row.height() * 5.75, row.center().y);
    let step = row.height() * 0.32;
    let small = row.height() * 0.12;
    let kinds = std::iter::repeat_n(true, usize::from(feedback.black))
        .chain(std::iter::repeat_n(false, usize::from(feedback.white)));
    for (slot, black) in kinds.enumerate() {
        #[allow(clippy::cast_precision_loss)] // 4 slots
        let offset = vec2((slot % 2) as f32 - 0.5, (slot / 2) as f32 - 0.5) * step;
        // Black pegs get an outline in the text color so they show on dark themes.
        let (fill, outline) = if black {
            (Color32::BLACK, ink)
        } else {
            (Color32::WHITE, PEG_INK)
        };
        painter.circle(origin + offset, small, fill, Stroke::new(1.0, outline));
    }
}

impl Game for CodeBreakerGame {
    fn outcome(&self) -> Option<Outcome> {
        match self.game.status() {
            Status::Won => Some(Outcome::Won),
            Status::Lost => Some(Outcome::Lost),
            Status::Playing => None,
        }
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn can_undo(&self) -> bool {
        !self.current.is_empty()
    }

    /// Take back the last peg placed in the guess being built.
    fn undo(&mut self) {
        self.current.pop();
    }

    fn status(&self) -> Cow<'_, str> {
        let used = self.game.guesses().len();
        Cow::Owned(match self.game.status() {
            Status::Playing => format!("Guess {} of {MAX_GUESSES}", used + 1),
            Status::Won if used == 1 => "Cracked it in 1 guess!".to_owned(),
            Status::Won => format!("Cracked it in {used} guesses!"),
            Status::Lost => "Out of guesses. The code is shown at the top.".to_owned(),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        self.paint_board(ui);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness() -> Harness<'static, CodeBreakerGame> {
        let mut harness = Harness::builder().with_size([700.0, 600.0]).build_ui_state(
            |ui, game: &mut CodeBreakerGame| game.ui(ui),
            CodeBreakerGame::new(12),
        );
        harness.run();
        harness
    }

    #[test]
    fn hint_fills_the_guess_row_for_the_player_to_submit() {
        let mut harness = harness();

        harness.get_by_label("Hint").click();
        harness.run();

        assert_eq!(harness.state().current, [0, 0, 1, 1]);
        assert!(
            harness.state().game.guesses().is_empty(),
            "not yet submitted"
        );
    }

    #[test]
    fn palette_buttons_build_a_guess_and_submit_scores_it() {
        let mut harness = harness();

        for name in ["Red", "Green", "Blue", "Yellow"] {
            harness.get_by_label(name).click();
            harness.run();
        }
        assert_eq!(harness.state().current, [0, 1, 2, 3]);
        harness.get_by_label("Submit").click();
        harness.run();

        let state = harness.state();
        assert_eq!(state.game.guesses().len(), 1);
        assert_eq!(state.current, [0_u8; 0]);
        assert_eq!(state.status(), "Guess 2 of 10");
    }

    #[test]
    fn keyboard_enters_colors_erases_and_submits() {
        let mut harness = harness();

        for key in [Key::Num6, Key::Num6, Key::Num1, Key::Num2, Key::Num3] {
            harness.key_press(key);
            harness.run();
        }
        assert_eq!(
            harness.state().current,
            [5, 5, 0, 1],
            "a fifth peg is ignored"
        );
        harness.key_press(Key::Backspace);
        harness.run();
        harness.key_press(Key::Num4);
        harness.run();
        harness.key_press(Key::Enter);
        harness.run();

        assert_eq!(harness.state().game.guesses()[0].0, [5, 5, 0, 3]);
    }

    #[test]
    fn undo_removes_the_last_peg() {
        let mut game = CodeBreakerGame::new(1);
        game.add_peg(2);
        game.add_peg(4);

        game.undo();

        assert_eq!(game.current, [2]);
        assert!(game.can_undo());
    }

    #[test]
    fn winning_reveals_the_secret() {
        let mut game = CodeBreakerGame::new(3);
        let mut probe = game.game.clone();
        // Lose a copy of the game to read its secret.
        while probe.status() == Status::Playing {
            probe.guess([0; PEGS]).expect("still playing");
        }
        let secret = probe.revealed_secret().expect("game over");

        for color in secret {
            game.add_peg(color);
        }
        game.submit();

        assert_eq!(game.game.status(), Status::Won);
        assert!(game.status().starts_with("Cracked it in 1 guess"));
    }
}
