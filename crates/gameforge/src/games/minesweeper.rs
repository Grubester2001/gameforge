//! Minesweeper board: difficulty picker, timer, painting and mouse input.

use std::borrow::Cow;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui,
    vec2,
};
use gameforge_core::minesweeper::{BoardConfig, Cell, Minesweeper, Status};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::games::{HintRequest, paint_hint};
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::look::{Look, okabe_ito};
use crate::stats::Outcome;
use crate::stopwatch::Stopwatch;

/// Largest cell side in points.
const MAX_CELL: f32 = 40.0;

/// Classic number colors for 1 to 8 neighboring mines.
const NUMBER_COLORS: [Color32; 8] = [
    Color32::from_rgb(66, 135, 245),
    Color32::from_rgb(67, 160, 71),
    Color32::from_rgb(229, 57, 53),
    Color32::from_rgb(142, 68, 173),
    Color32::from_rgb(255, 143, 0),
    Color32::from_rgb(0, 151, 167),
    Color32::from_rgb(200, 200, 200),
    Color32::from_rgb(140, 140, 140),
];
/// [`NUMBER_COLORS`] in [`okabe_ito`] colors, for the color-blind setting.
const COLOR_BLIND_NUMBER_COLORS: [Color32; 8] = [
    okabe_ito::BLUE,
    okabe_ito::BLUISH_GREEN,
    okabe_ito::VERMILION,
    okabe_ito::REDDISH_PURPLE,
    okabe_ito::ORANGE,
    okabe_ito::SKY_BLUE,
    Color32::from_rgb(200, 200, 200),
    Color32::from_rgb(140, 140, 140),
];
const FLAG_COLOR: Color32 = Color32::from_rgb(229, 57, 53);
const EXPLODED_INK: Color32 = Color32::from_rgb(25, 25, 30);
const EXPLODED_BACKGROUND: Color32 = Color32::from_rgb(200, 40, 40);

const DIFFICULTIES: [(BoardConfig, &str); 3] = [
    (BoardConfig::BEGINNER, "Beginner"),
    (BoardConfig::INTERMEDIATE, "Intermediate"),
    (BoardConfig::EXPERT, "Expert"),
];

/// Sizes the player is editing for a custom board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct CustomBoard {
    width: usize,
    height: usize,
    mines: usize,
    /// Whether the custom-size fields are showing.
    open: bool,
}

impl Default for CustomBoard {
    fn default() -> Self {
        Self {
            width: 20,
            height: 12,
            mines: 40,
            open: false,
        }
    }
}

/// The Minesweeper game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct MinesweeperGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Minesweeper,
    /// The seed that placed this board's mines.
    seed: u64,
    stopwatch: Stopwatch,
    custom: CustomBoard,
    layout: Option<GridLayout>,
    #[serde(skip)]
    hint: HintRequest,
    /// The safe cell found when Hint was pressed; it holds until the next reveal, which
    /// also hides it.
    #[serde(skip)]
    hinted: Option<(usize, usize)>,
}

impl MinesweeperGame {
    /// Start a game on a board of `config`, with mines chosen by `seed`.
    #[must_use]
    pub fn new(seed: u64, config: BoardConfig) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Minesweeper::new(config, seed),
            seed,
            stopwatch: Stopwatch::default(),
            custom: CustomBoard::default(),
            layout: None,
            hint: HintRequest::default(),
            hinted: None,
        }
    }

    /// Safe cells still hidden, as a count for [`HintRequest`]: it drops with each reveal.
    /// Boards hold at most 2,500 cells.
    fn safe_left(&self) -> u32 {
        u32::try_from(self.game.safe_left()).unwrap_or(u32::MAX)
    }

    /// Whether the player asked for a hint since the last reveal.
    fn hint_asked(&self) -> bool {
        self.hint.showing(self.safe_left())
    }

    /// Start a fresh game on `config`, keeping the custom-board fields.
    fn restart(&mut self, config: BoardConfig) {
        self.seed = random_seed();
        self.game = Minesweeper::new(config, self.seed);
        self.stopwatch = Stopwatch::default();
    }

    /// The preset buttons, plus Custom with its size fields.
    fn board_picker(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let current = self.game.config();
            for (config, label) in DIFFICULTIES {
                let selected = current == config && !self.custom.open;
                if ui.selectable_label(selected, label).clicked() && !selected {
                    self.custom.open = false;
                    self.restart(config);
                }
            }
            let is_custom = self.custom.open || DIFFICULTIES.iter().all(|&(c, _)| c != current);
            if ui.selectable_label(is_custom, "Custom").clicked() {
                self.custom.open = true;
            }
            ui.separator();
            let over = matches!(self.game.status(), Status::Won | Status::Lost);
            let safe_left = self.safe_left();
            if self.hint.button(ui, !over, safe_left) {
                self.hinted = self.game.hint();
            }
        });
        if self.custom.open {
            ui.horizontal(|ui| self.custom_fields(ui));
        }
    }

    fn custom_fields(&mut self, ui: &mut Ui) {
        let custom = &mut self.custom;
        for (name, value, max) in [
            ("Width", &mut custom.width, 50),
            ("Height", &mut custom.height, 50),
        ] {
            let label = ui.label(name);
            ui.add(egui::DragValue::new(value).range(5..=max))
                .labelled_by(label.id);
        }
        // Leave room for the safe 3x3 opening.
        let max_mines = custom.width * custom.height - 9;
        let label = ui.label("Mines");
        ui.add(egui::DragValue::new(&mut custom.mines).range(1..=max_mines))
            .labelled_by(label.id);
        if ui.button("Start").clicked()
            && let Ok(config) = BoardConfig::new(custom.width, custom.height, custom.mines)
        {
            self.restart(config);
        }
    }

    fn handle_input(&mut self, ui: &Ui, response: &egui::Response, layout: &GridLayout) {
        let Some(press) = self.cursor.press(ui, response, &layout.centers()) else {
            return;
        };
        let Some((x, y)) = layout.cell_at(press.pos) else {
            return;
        };
        if press.secondary {
            self.game.toggle_flag(x, y);
        } else {
            match self.game.cell(x, y) {
                Cell::Revealed(_) => self.game.chord(x, y),
                Cell::Hidden => self.game.reveal(x, y),
                Cell::Flagged | Cell::Mine | Cell::Exploded | Cell::WrongFlag => {}
            }
        }
    }

    fn paint(&self, ui: &Ui, layout: &GridLayout) {
        let painter = ui.painter();
        let visuals = ui.visuals();
        let hidden_fill = visuals.widgets.inactive.weak_bg_fill;
        let open_fill = visuals.extreme_bg_color;
        let grid_line = Stroke::new(1.0, visuals.window_stroke.color);
        let config = self.game.config();

        for y in 0..config.height() {
            for x in 0..config.width() {
                let rect = layout.cell_rect(x, y).shrink(0.5);
                let cell = self.game.cell(x, y);
                let fill = match cell {
                    Cell::Hidden | Cell::Flagged | Cell::WrongFlag => hidden_fill,
                    Cell::Revealed(_) | Cell::Mine => open_fill,
                    Cell::Exploded => EXPLODED_BACKGROUND,
                };
                painter.rect(
                    rect,
                    CornerRadius::same(2),
                    fill,
                    grid_line,
                    egui::StrokeKind::Inside,
                );
                paint_cell_symbol(painter, rect, cell, visuals.strong_text_color());
            }
        }
    }
}

/// Draw the number, flag or mine inside a cell; `ink` is the theme's strong text color.
fn paint_cell_symbol(painter: &Painter, rect: Rect, cell: Cell, ink: Color32) {
    let size = rect.width();
    match cell {
        Cell::Hidden | Cell::Revealed(0) => {}
        Cell::Revealed(count) => {
            let colors = if Look::of(painter.ctx()).color_blind {
                &COLOR_BLIND_NUMBER_COLORS
            } else {
                &NUMBER_COLORS
            };
            let color = colors[usize::from(count - 1).min(colors.len() - 1)];
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                count.to_string(),
                FontId::monospace(size * 0.6),
                color,
            );
        }
        Cell::Flagged => paint_flag(painter, rect, ink),
        Cell::WrongFlag => {
            paint_flag(painter, rect, ink);
            let cross = Stroke::new(size * 0.08, ink);
            let inner = rect.shrink(size * 0.2);
            painter.line_segment([inner.left_top(), inner.right_bottom()], cross);
            painter.line_segment([inner.right_top(), inner.left_bottom()], cross);
        }
        Cell::Mine => paint_mine(painter, rect.center(), size, ink),
        // The exploded cell has a red background, where dark ink reads best.
        Cell::Exploded => paint_mine(painter, rect.center(), size, EXPLODED_INK),
    }
}

fn paint_flag(painter: &Painter, rect: Rect, ink: Color32) {
    let size = rect.width();
    let at = |x: f32, y: f32| rect.left_top() + vec2(x, y) * size;
    let pole = Stroke::new(size * 0.06, ink);
    painter.line_segment([at(0.42, 0.2), at(0.42, 0.8)], pole);
    painter.add(Shape::convex_polygon(
        vec![at(0.42, 0.2), at(0.78, 0.36), at(0.42, 0.52)],
        FLAG_COLOR,
        Stroke::NONE,
    ));
    painter.line_segment([at(0.28, 0.8), at(0.6, 0.8)], pole);
}

fn paint_mine(painter: &Painter, center: Pos2, size: f32, ink: Color32) {
    let spike = Stroke::new(size * 0.06, ink);
    let reach = size * 0.33;
    for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (0.7, 0.7), (0.7, -0.7)] {
        let offset = vec2(dx, dy) * reach;
        painter.line_segment([center - offset, center + offset], spike);
    }
    painter.circle_filled(center, size * 0.22, ink);
}

impl Game for MinesweeperGame {
    fn seed(&self) -> Option<u64> {
        Some(self.seed)
    }

    fn outcome(&self) -> Option<Outcome> {
        match self.game.status() {
            Status::Won => Some(Outcome::Won),
            Status::Lost => Some(Outcome::Lost),
            Status::Ready | Status::Playing => None,
        }
    }

    fn new_game(&mut self) {
        self.restart(self.game.config());
    }

    fn status(&self) -> Cow<'_, str> {
        let seconds = self.stopwatch.seconds();
        Cow::Owned(match self.game.status() {
            Status::Ready => format!(
                "Mines: {}    Click any square to start",
                self.game.mines_left()
            ),
            Status::Playing if self.hint_asked() && self.hinted.is_none() => {
                "No square is sure to be safe: this one needs a guess".to_owned()
            }
            Status::Playing => format!(
                "Mines left: {}    Time: {seconds} s",
                self.game.mines_left()
            ),
            Status::Won => format!("Field cleared in {seconds} s"),
            Status::Lost => "Boom! Click New game to try again".to_owned(),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.board_picker(ui);
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let config = self.game.config();
        let layout = GridLayout::fit(area, config.width(), config.height(), MAX_CELL);
        let response = ui.allocate_rect(layout.rect(), Sense::click());
        self.handle_input(ui, &response, &layout);
        let playing = self.game.status() == Status::Playing;
        self.stopwatch.update(ui, playing);
        self.paint(ui, &layout);
        if let Some((x, y)) = self.hinted.filter(|_| self.hint_asked()) {
            paint_hint(ui.painter(), layout.cell_rect(x, y));
        }
        let width = config.width();
        let hinted = self.hinted.filter(|_| self.hint_asked());
        self.cursor
            .paint(ui, &layout.centers(), layout.cell(), |index| {
                let (x, y) = (index % width, index / width);
                let what: Cow<'_, str> = match self.game.cell(x, y) {
                    Cell::Hidden if hinted == Some((x, y)) => "hidden, hint: safe".into(),
                    Cell::Hidden => "hidden".into(),
                    Cell::Flagged => "flagged".into(),
                    Cell::Revealed(0) => "open, no mines around".into(),
                    Cell::Revealed(1) => "open, 1 mine around".into(),
                    Cell::Revealed(count) => format!("open, {count} mines around").into(),
                    Cell::Mine => "mine".into(),
                    Cell::Exploded => "exploded mine".into(),
                    Cell::WrongFlag => "flagged, but no mine".into(),
                };
                format!("{}: {what}", layout.place_name(index))
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui::{Event, Modifiers, PointerButton};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use eframe::egui::Key;

    use super::*;

    fn harness(seed: u64) -> Harness<'static, MinesweeperGame> {
        Harness::builder().with_size([700.0, 600.0]).build_ui_state(
            |ui, game: &mut MinesweeperGame| game.ui(ui),
            MinesweeperGame::new(seed, BoardConfig::BEGINNER),
        )
    }

    fn center_of(harness: &Harness<'_, MinesweeperGame>, x: usize, y: usize) -> Pos2 {
        harness
            .state()
            .layout
            .expect("laid out")
            .cell_rect(x, y)
            .center()
    }

    fn press(harness: &mut Harness<'_, MinesweeperGame>, pos: Pos2, button: PointerButton) {
        harness.hover_at(pos);
        for pressed in [true, false] {
            harness.event(Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Modifiers::NONE,
            });
            harness.run();
        }
    }

    #[test]
    fn hint_marks_the_centre_first_and_hides_after_the_reveal() {
        let mut harness = harness(5);
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();
        assert_eq!(harness.state().hinted, Some((4, 4)));
        assert!(harness.state().hint_asked());
        let centre = center_of(&harness, 4, 4);
        press(&mut harness, centre, PointerButton::Primary);

        assert_eq!(harness.state().game.status(), Status::Playing);
        assert!(!harness.state().hint_asked());
    }

    #[test]
    fn left_click_reveals_and_starts_the_game() {
        let mut harness = harness(2);
        harness.run();
        let pos = center_of(&harness, 4, 4);

        press(&mut harness, pos, PointerButton::Primary);

        assert_eq!(harness.state().game.status(), Status::Playing);
        assert_eq!(harness.state().game.cell(4, 4), Cell::Revealed(0));
    }

    #[test]
    fn right_click_toggles_a_flag() {
        let mut harness = harness(2);
        harness.run();
        let pos = center_of(&harness, 0, 0);

        press(&mut harness, pos, PointerButton::Secondary);
        assert_eq!(harness.state().game.cell(0, 0), Cell::Flagged);
        press(&mut harness, pos, PointerButton::Secondary);

        assert_eq!(harness.state().game.cell(0, 0), Cell::Hidden);
    }

    #[test]
    fn custom_board_starts_with_the_chosen_size() {
        let mut harness = harness(4);
        harness.run();

        harness.get_by_label("Custom").click();
        harness.run();
        harness.state_mut().custom.width = 12;
        harness.state_mut().custom.mines = 30;
        harness.get_by_label("Start").click();
        harness.run();

        let config = harness.state().game.config();
        assert_eq!(
            (config.width(), config.height(), config.mines()),
            (12, 12, 30)
        );
        // New game keeps the custom board.
        harness.state_mut().new_game();
        assert_eq!(harness.state().game.config(), config);
    }

    #[test]
    fn new_game_keeps_the_difficulty_and_resets_the_timer() {
        let mut game = MinesweeperGame::new(1, BoardConfig::EXPERT);
        game.game.reveal(3, 3);
        game.stopwatch = Stopwatch::stopped_at(12.0);

        game.new_game();

        assert_eq!(game.game.config(), BoardConfig::EXPERT);
        assert_eq!(game.game.status(), Status::Ready);
        assert_eq!(game.stopwatch, Stopwatch::default());
        assert!(game.status().contains("Click any square"));
    }

    #[test]
    fn f_flags_the_highlighted_square() {
        let mut harness = harness(2);
        harness.run();

        harness.key_press(Key::ArrowDown);
        harness.run();
        harness.key_press(Key::F);
        harness.run();

        assert_eq!(harness.state().game.cell(0, 0), Cell::Flagged);
    }
}
