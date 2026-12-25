//! Letter Grid board: the tiles on the left, the words to find on the right, and a clock.
//! Words are typed, or traced by dragging across the tiles.

use std::borrow::Cow;
use std::time::Duration;

use eframe::egui::{
    Align2, Button, CornerRadius, FontId, Key, Modifiers, Pos2, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, vec2,
};
use gameforge_core::letter_grid::{LetterGrid, SIZES};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::word_list::{Feedback, word_list};
use super::{hints_used, paint_hint, typed_letters};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::label_region;
use crate::stats::Outcome;

const MAX_CELL: f32 = 96.0;

/// Share of a tile, from its center, that picks it up during a drag. Less than half, so a
/// diagonal stroke crossing a corner does not catch the tiles beside it.
const PICK_RADIUS: f32 = 0.42;

/// Longest gap between frames counted as play, in seconds, so a stalled or hidden window
/// does not lose time all at once.
const MAX_FRAME_GAP: f64 = 1.0;

/// How often the clock redraws while running.
const CLOCK_REFRESH: Duration = Duration::from_millis(250);

/// How a tile shows its letter: Q is always "Qu".
fn tile_label(letter: u8) -> String {
    match letter {
        b'q' => "Qu".to_owned(),
        _ => char::from(letter.to_ascii_uppercase()).to_string(),
    }
}

/// Seconds as minutes and seconds, such as "2:05".
fn clock(seconds: f32) -> String {
    // A round lasts minutes, so the rounded value fits easily.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = seconds.ceil() as u32;
    format!("{}:{:02}", whole / 60, whole % 60)
}

/// Letter Grid as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct LetterGridGame {
    round: LetterGrid,
    /// The word being typed, lowercase.
    entry: String,
    /// The tiles traced by the drag in progress. Not saved.
    #[serde(skip)]
    trace: Vec<usize>,
    /// The tiles of the last word that counted, highlighted until the next word.
    #[serde(skip)]
    last_path: Vec<usize>,
    #[serde(skip)]
    feedback: Option<Feedback>,
    /// The tiles the last hint pointed at, until the next word.
    #[serde(skip)]
    hinted: Option<[usize; 2]>,
    /// The frame time of the last clock tick.
    #[serde(skip)]
    last_time: Option<f64>,
    #[serde(skip)]
    layout: Option<GridLayout>,
}

impl LetterGridGame {
    /// Start a round on a `size` x `size` board picked by `seed`.
    #[must_use]
    pub fn new(size: usize, seed: u64) -> Self {
        Self {
            round: LetterGrid::new(size, seed),
            entry: String::new(),
            trace: Vec::new(),
            last_path: Vec::new(),
            feedback: None,
            hinted: None,
            last_time: None,
            layout: None,
        }
    }

    /// Try `word` and remember how it went.
    fn submit(&mut self, word: String) {
        if word.is_empty() {
            return;
        }
        let result = self.round.guess(&word);
        self.last_path = if result.is_ok() {
            self.round.path(&word).unwrap_or_default()
        } else {
            Vec::new()
        };
        self.hinted = None;
        self.feedback = Some(Feedback::new(word, result));
    }

    /// Run the clock for the time since the last frame, while the window has focus.
    fn tick(&mut self, ui: &Ui) {
        let (now, focused) = ui.input(|input| (input.time, input.focused));
        let gap = self
            .last_time
            .map_or(0.0, |last| (now - last).clamp(0.0, MAX_FRAME_GAP));
        self.last_time = Some(now);
        if focused && !self.round.is_over() {
            // A frame gap of at most a second loses nothing in `f32`.
            #[allow(clippy::cast_possible_truncation)]
            self.round.tick(gap as f32);
            ui.ctx().request_repaint_after(CLOCK_REFRESH);
        }
    }

    /// Apply the real keyboard: letters, Backspace and Enter, unless a widget has focus.
    fn handle_keys(&mut self, ui: &Ui) {
        if ui.memory(|memory| memory.focused().is_some()) || self.round.is_over() {
            return;
        }
        let letters = typed_letters(ui);
        if !letters.is_empty() {
            self.feedback = None;
        }
        self.entry.extend(
            letters
                .into_iter()
                .map(|letter| letter.to_ascii_lowercase()),
        );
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
            let word = std::mem::take(&mut self.entry);
            self.submit(word);
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        let playing = !self.round.is_over();
        ui.horizontal(|ui| {
            for size in SIZES {
                let selected = self.round.size() == size;
                if ui
                    .selectable_label(selected, format!("{size}x{size}"))
                    .clicked()
                    && !selected
                {
                    *self = Self::new(size, random_seed());
                }
            }
            ui.separator();
            if ui
                .add_enabled(playing, Button::new("Hint"))
                .on_hover_text("Mark the first two tiles of a word you have not found")
                .clicked()
            {
                self.hinted = self.round.hint();
            }
            if ui.add_enabled(playing, Button::new("End round")).clicked() {
                self.round.end();
            }
            ui.separator();
            let has_entry = playing && !self.entry.is_empty();
            if ui.add_enabled(has_entry, Button::new("Enter")).clicked() {
                let word = std::mem::take(&mut self.entry);
                self.submit(word);
            }
            if ui.add_enabled(has_entry, Button::new("Clear")).clicked() {
                self.entry.clear();
            }
        });
    }

    /// The tile under `pos` during a drag, if `pos` is near its center.
    fn tile_at(&self, layout: &GridLayout, pos: Pos2) -> Option<usize> {
        let (x, y) = layout.cell_at(pos)?;
        let rect = layout.cell_rect(x, y);
        (pos.distance(rect.center()) <= rect.width() * PICK_RADIUS)
            .then_some(y * self.round.size() + x)
    }

    /// Follow a drag across the tiles: entering a neighbor extends the trace, moving back
    /// onto the previous tile takes the last one off, and letting go tries the word.
    fn trace_drag(&mut self, layout: &GridLayout, response: &eframe::egui::Response) {
        if self.round.is_over() {
            return;
        }
        if response.drag_started() {
            self.trace.clear();
            self.entry.clear();
        }
        if response.dragged()
            && let Some(tile) = response
                .interact_pointer_pos()
                .and_then(|pos| self.tile_at(layout, pos))
        {
            match self.trace.as_slice() {
                [] => self.trace.push(tile),
                [.., before, last] if *before == tile && *last != tile => {
                    self.trace.pop();
                }
                [.., last]
                    if !self.trace.contains(&tile) && self.round.are_neighbors(*last, tile) =>
                {
                    self.trace.push(tile);
                }
                _ => {}
            }
        }
        if response.drag_stopped() {
            let word = self.round.spell(&std::mem::take(&mut self.trace));
            self.submit(word);
        }
    }

    /// The tiles to highlight: the trace being dragged, the path of the typed word, or the
    /// last word that counted.
    fn highlighted(&self) -> Cow<'_, [usize]> {
        if !self.trace.is_empty() {
            return Cow::Borrowed(&self.trace);
        }
        if self.entry.is_empty() {
            return Cow::Borrowed(&self.last_path);
        }
        Cow::Owned(self.round.path(&self.entry).unwrap_or_default())
    }

    /// Draw the tiles in three layers: fills, then the line through the highlighted
    /// tiles, then letters and hint rings on top so the line never hides a letter.
    fn paint_tiles(&self, ui: &Ui, layout: &GridLayout) {
        let size = self.round.size();
        let painter = ui.painter();
        let visuals = ui.visuals();
        let highlighted = self.highlighted();
        let edge = Stroke::new(1.0, visuals.weak_text_color());
        let rect_of = |tile: usize| layout.cell_rect(tile % size, tile / size);
        for tile in 0..self.round.tiles().len() {
            let fill = if highlighted.contains(&tile) {
                visuals.selection.bg_fill
            } else {
                visuals.widgets.inactive.bg_fill
            };
            let inner = rect_of(tile).shrink(layout.cell() * 0.05);
            painter.rect(inner, CornerRadius::same(8), fill, edge, StrokeKind::Inside);
        }
        // A line through the highlighted tiles shows the order of the word.
        let centers: Vec<Pos2> = highlighted
            .iter()
            .map(|&tile| rect_of(tile).center())
            .collect();
        let ink = visuals.selection.stroke.color.gamma_multiply(0.6);
        painter.line(centers, Stroke::new(layout.cell() * 0.05, ink));
        for (tile, &letter) in self.round.tiles().iter().enumerate() {
            let rect = rect_of(tile);
            let label = tile_label(letter);
            label_region(ui, rect, ("tile", tile), || {
                let text = format!("{}: {label}", layout.place_name(tile));
                WidgetInfo::labeled(Role::Cell, true, text)
            });
            let scale = if label.len() > 1 { 0.38 } else { 0.5 };
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                &label,
                FontId::proportional(rect.width() * scale),
                visuals.strong_text_color(),
            );
            if self.hinted.is_some_and(|hinted| hinted.contains(&tile)) {
                paint_hint(painter, rect);
            }
        }
    }

    /// The word being typed or traced, in large letters.
    fn entry_label(&self, ui: &mut Ui) {
        let word = if self.trace.is_empty() {
            self.entry.to_uppercase()
        } else {
            self.round.spell(&self.trace).to_uppercase()
        };
        // A blank keeps the row's height while nothing is typed.
        let shown = if word.is_empty() {
            " ".to_owned()
        } else {
            word
        };
        ui.label(RichText::new(shown).size(28.0).strong().monospace());
    }
}

impl Game for LetterGridGame {
    fn outcome(&self) -> Option<Outcome> {
        if self.round.reached_goal() {
            Some(Outcome::Won)
        } else {
            self.round.is_over().then_some(Outcome::Lost)
        }
    }

    fn new_game(&mut self) {
        *self = Self::new(self.round.size(), random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        let hunt = self.round.hunt();
        let lead = self
            .feedback
            .as_ref()
            .map(Feedback::describe)
            .unwrap_or_default();
        let time = if self.round.is_over() {
            "Round over".to_owned()
        } else {
            format!("{} left", clock(self.round.remaining()))
        };
        Cow::Owned(format!(
            "{lead}{time}: {} of {} words, {} of {} points{}",
            hunt.found_count(),
            hunt.answers().len(),
            hunt.score(),
            self.round.goal(),
            hints_used(self.round.hints()),
        ))
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.tick(ui);
        self.handle_keys(ui);
        self.toolbar(ui);
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let board_side = area.height().min(area.width() * 0.55);
        let tiles_across = self.round.size();
        ui.horizontal_top(|ui| {
            let board = vec2(board_side, board_side);
            let (rect, response) = ui.allocate_exact_size(board, Sense::drag());
            let layout = GridLayout::fit(rect, tiles_across, tiles_across, MAX_CELL);
            self.trace_drag(&layout, &response);
            self.paint_tiles(ui, &layout);
            self.layout = Some(layout);
            ui.vertical(|ui| {
                self.entry_label(ui);
                let round = &self.round;
                let over = round.is_over();
                word_list(
                    ui,
                    round.hunt(),
                    |index| {
                        if over || round.hunt().is_found(index) {
                            round.hunt().answers()[index].len()
                        } else {
                            0
                        }
                    },
                    over,
                );
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Event;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::letter_grid::ROUND_SECONDS;

    use super::*;

    fn harness() -> Harness<'static, LetterGridGame> {
        let mut harness = Harness::builder().with_size([900.0, 560.0]).build_ui_state(
            |ui, game: &mut LetterGridGame| game.ui(ui),
            LetterGridGame::new(4, 2),
        );
        harness.run();
        harness
    }

    fn first_answer(harness: &Harness<'static, LetterGridGame>) -> String {
        harness.state().round.hunt().answers()[0].clone()
    }

    #[test]
    fn typing_a_word_and_enter_finds_it() {
        let mut harness = harness();
        let word = first_answer(&harness);

        harness.event(Event::Text(word.clone()));
        harness.run();
        assert!(
            !harness.state().highlighted().is_empty(),
            "path shown while typing"
        );
        harness.key_press(Key::Enter);
        harness.run();

        assert!(harness.state().round.hunt().is_found(0));
        assert_eq!(harness.state().last_path.len(), word.len());
    }

    #[test]
    fn tracing_a_word_across_the_tiles_finds_it() {
        let mut harness = harness();
        let word = first_answer(&harness);
        let path = harness.state().round.path(&word).expect("on the board");
        let layout = harness.state().layout.expect("laid out");
        let size = harness.state().round.size();
        let center = |tile: usize| layout.cell_rect(tile % size, tile / size).center();

        harness.hover_at(center(path[0]));
        harness.drag_at(center(path[0]));
        harness.step();
        for &tile in &path {
            harness.hover_at(center(tile));
            harness.step();
        }
        harness.drop_at(center(path[path.len() - 1]));
        harness.run();

        assert!(harness.state().round.hunt().is_found(0));
    }

    #[test]
    fn hint_marks_two_neighboring_tiles() {
        let mut harness = harness();

        harness.get_by_label("Hint").click();
        harness.run();

        let [a, b] = harness.state().hinted.expect("a hint");
        assert!(harness.state().round.are_neighbors(a, b));
        assert!(harness.state().status().contains("1 hint"));
    }

    #[test]
    fn running_out_of_time_below_the_goal_loses() {
        let mut game = LetterGridGame::new(4, 2);

        game.round.tick(ROUND_SECONDS);

        assert_eq!(game.outcome(), Some(Outcome::Lost));
        assert!(game.status().starts_with("Round over"));
    }

    #[test]
    fn reaching_the_goal_wins() {
        let mut game = LetterGridGame::new(5, 1);
        let answers = game.round.hunt().answers().to_vec();

        for word in answers.iter().rev() {
            if game.round.reached_goal() {
                break;
            }
            game.submit(word.clone());
        }

        assert_eq!(game.outcome(), Some(Outcome::Won));
    }

    #[test]
    fn picking_a_size_starts_a_new_board() {
        let mut harness = harness();

        harness.get_by_label("5x5").click();
        harness.run();

        assert_eq!(harness.state().round.tiles().len(), 25);
    }

    #[test]
    fn clock_reads_minutes_and_seconds() {
        assert_eq!(clock(180.0), "3:00");
        assert_eq!(clock(64.2), "1:05");
        assert_eq!(clock(0.0), "0:00");
    }
}
