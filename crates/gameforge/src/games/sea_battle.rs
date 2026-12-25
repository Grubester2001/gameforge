//! Sea Battle table: your fleet on the left, the enemy sea on the right to fire at. The
//! computer's reply follows after a short pause.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use gameforge_core::random_seed;
use gameforge_core::sea_battle::{COMPUTER, FLEET, Fired, SIZE, SQUARES, SeaBattle, Shot, YOU};
use serde::{Deserialize, Serialize};

use super::{Pacer, hint_button, paint_hint};
use crate::game::Game;
use crate::grid::GridLayout;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Largest square side, in points.
const MAX_CELL: f32 = 40.0;
/// Seconds before the computer fires back.
const COMPUTER_PACE: f64 = 0.6;
/// Room above each sea for its title and below for its ship list, in points.
const TITLE_HEIGHT: f32 = 28.0;
const LIST_HEIGHT: f32 = 48.0;
const WATER: Color32 = Color32::from_rgb(28, 66, 112);
const WATER_LINE: Color32 = Color32::from_rgb(52, 96, 146);
const SHIP: Color32 = Color32::from_rgb(176, 180, 190);
const SUNK: Color32 = Color32::from_rgb(96, 98, 106);
/// Hits are crosses and misses dots, so they never rest on colour alone.
const HIT: Color32 = Color32::from_rgb(230, 120, 40);
const MISS: Color32 = Color32::from_rgb(220, 228, 240);
const LAST_SHOT: Color32 = Color32::from_rgb(250, 220, 90);

/// The two seas, as last laid out.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Layout {
    seas: [GridLayout; 2],
}

impl Layout {
    /// Your sea on the left half of `area`, the enemy's on the right.
    fn new(area: Rect) -> Self {
        let gap = 32.0;
        let half = (area.width() - gap) / 2.0;
        let sea_at = |left: f32| {
            let rect = Rect::from_min_max(
                pos2(left, area.top() + TITLE_HEIGHT),
                pos2(left + half, area.bottom() - LIST_HEIGHT),
            );
            GridLayout::fit(rect, SIZE, SIZE, MAX_CELL)
        };
        Self {
            seas: [sea_at(area.left()), sea_at(area.left() + half + gap)],
        }
    }

    /// The layout of side `side`'s sea.
    fn sea(&self, side: usize) -> &GridLayout {
        &self.seas[side % 2]
    }
}

/// A square's name, such as "C7": a column letter and a row number.
fn square_name(square: usize) -> String {
    let column = char::from(b'A' + u8::try_from(square % SIZE).unwrap_or(0));
    format!("{column}{}", square / SIZE + 1)
}

/// What a shot did, in words.
fn describe(fired: Fired) -> Cow<'static, str> {
    match fired {
        Fired::Miss => Cow::Borrowed("miss"),
        Fired::Hit => Cow::Borrowed("hit"),
        Fired::Sunk(ship) => Cow::Owned(format!("sank the {}", FLEET[ship].0)),
    }
}

/// The Sea Battle game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct SeaBattleGame {
    game: SeaBattle,
    /// The keyboard highlight on the enemy sea.
    cursor: KeyCursor,
    /// Spaces out the computer's reply.
    pace: Pacer,
    /// Your last shot and its result.
    your_shot: Option<(usize, Fired)>,
    /// The computer's last shot and its result.
    their_shot: Option<(usize, Fired)>,
    layout: Option<Layout>,
    /// Whether Hint was pressed this turn. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl SeaBattleGame {
    /// Start a game with both fleets placed by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            game: SeaBattle::new(seed),
            cursor: KeyCursor::default(),
            pace: Pacer::default(),
            your_shot: None,
            their_shot: None,
            layout: None,
            hinting: false,
        }
    }

    /// The square Hint suggests once pressed on your turn.
    fn hint(&self) -> Option<usize> {
        self.hinting.then(|| self.game.hint()).flatten()
    }

    /// Fire at enemy square `square` if it is your turn and the square is open.
    fn fire(&mut self, square: usize) {
        if let Ok(fired) = self.game.fire(square) {
            self.your_shot = Some((square, fired));
            self.hinting = false;
        }
    }

    fn handle_input(&mut self, ui: &Ui, response: &Response, layout: &Layout) {
        let enemy = layout.sea(COMPUTER);
        let targets = enemy.centers();
        if let Some(press) = self.cursor.press(ui, response, &targets)
            && let Some((column, row)) = enemy.cell_at(press.pos)
        {
            self.fire(row * SIZE + column);
        }
    }

    fn paint(&self, ui: &Ui, layout: &Layout) {
        let painter = ui.painter();
        let ink = ui.visuals().text_color();
        for (side, title) in [(YOU, "Your fleet"), (COMPUTER, "Enemy waters")] {
            let grid = layout.sea(side);
            let rect = grid.rect();
            painter.text(
                pos2(rect.center().x, rect.top() - 6.0),
                Align2::CENTER_BOTTOM,
                title,
                FontId::proportional(18.0),
                ink,
            );
            self.paint_sea(painter, grid, side);
            painter.text(
                pos2(rect.center().x, rect.bottom() + 8.0),
                Align2::CENTER_TOP,
                self.afloat(side),
                FontId::proportional(14.0),
                ui.visuals().weak_text_color(),
            );
        }
        if let Some((square, _)) = self.their_shot {
            let cell = layout.sea(YOU).cell_rect(square % SIZE, square / SIZE);
            painter.rect_stroke(cell, 2.0, Stroke::new(2.5, LAST_SHOT), StrokeKind::Inside);
        }
        if let Some(square) = self.hint() {
            paint_hint(
                painter,
                layout.sea(COMPUTER).cell_rect(square % SIZE, square / SIZE),
            );
        }
    }

    /// The ships of side `side` still afloat, as text.
    fn afloat(&self, side: usize) -> String {
        let sea = self.game.sea(side);
        let names: Vec<&str> = FLEET
            .iter()
            .enumerate()
            .filter(|&(ship, _)| !sea.is_sunk(ship))
            .map(|(_, &(name, _))| name)
            .collect();
        if names.is_empty() {
            "All sunk".to_owned()
        } else {
            format!("Afloat: {}", names.join(", "))
        }
    }

    /// Paint side `side`'s sea: its ships (the enemy's only once sunk) and the shots.
    fn paint_sea(&self, painter: &Painter, grid: &GridLayout, side: usize) {
        let sea = self.game.sea(side);
        painter.rect_filled(grid.rect(), CornerRadius::same(3), WATER);
        for square in 0..SQUARES {
            let cell = grid.cell_rect(square % SIZE, square / SIZE);
            painter.rect_stroke(cell, 0.0, Stroke::new(1.0, WATER_LINE), StrokeKind::Inside);
            if let Some(ship) = sea.ship(square) {
                let sunk = sea.is_sunk(ship);
                if side == YOU || sunk {
                    let fill = if sunk { SUNK } else { SHIP };
                    painter.rect_filled(cell.shrink(cell.width() * 0.12), 4.0, fill);
                }
            }
            let width = cell.width();
            match sea.shot(square) {
                Shot::Hit => {
                    let arm = width * 0.28;
                    let stroke = Stroke::new(width * 0.1, HIT);
                    let center = cell.center();
                    painter
                        .line_segment([center - vec2(arm, arm), center + vec2(arm, arm)], stroke);
                    painter
                        .line_segment([center + vec2(-arm, arm), center + vec2(arm, -arm)], stroke);
                }
                Shot::Miss => {
                    painter.circle_filled(cell.center(), width * 0.1, MISS);
                }
                Shot::Open => {}
            }
        }
    }
}

impl Game for SeaBattleGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.winner().map(|side| {
            if side == YOU {
                Outcome::Won
            } else {
                Outcome::Lost
            }
        })
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        match self.game.winner() {
            Some(YOU) => return Cow::Borrowed("You sank the whole enemy fleet! Press New game"),
            Some(_) => return Cow::Borrowed("The computer sank your fleet. Press New game"),
            None => {}
        }
        let yours = self.your_shot.map(|(square, fired)| {
            format!(
                "You fired at {}: {}. ",
                square_name(square),
                describe(fired)
            )
        });
        let theirs = self.their_shot.map(|(square, fired)| {
            format!(
                "The computer fired at {}: {}. ",
                square_name(square),
                describe(fired)
            )
        });
        let prompt = if self.game.to_move() == YOU {
            "Your turn: fire at the enemy waters"
        } else {
            "The computer is aiming..."
        };
        Cow::Owned(format!(
            "{}{}{prompt}",
            yours.unwrap_or_default(),
            theirs.unwrap_or_default()
        ))
    }

    fn ui(&mut self, ui: &mut Ui) {
        if self.game.to_move() == COMPUTER && self.game.winner().is_none() {
            if self.pace.ready(ui, COMPUTER_PACE)
                && let Ok(shot) = self.game.computer_fire()
            {
                self.their_shot = Some(shot);
            }
        } else {
            self.pace.hold(ui);
        }
        ui.horizontal(|ui| {
            let tip = "Show where the computer would fire, judged from your shots so far";
            let your_turn = self.game.to_move() == YOU && self.game.winner().is_none();
            let enabled = your_turn && !self.hinting;
            if hint_button(ui, enabled, tip) {
                self.hinting = true;
            }
        });
        ui.separator();
        let area = ui.available_rect_before_wrap();
        let layout = Layout::new(area);
        let response = ui.allocate_rect(layout.sea(COMPUTER).rect(), Sense::click());
        self.handle_input(ui, &response, &layout);
        self.paint(ui, &layout);
        let enemy = layout.sea(COMPUTER);
        let sea = self.game.sea(COMPUTER);
        let hint = self.hint();
        self.cursor
            .paint(ui, &enemy.centers(), enemy.cell(), |square| {
                let what = match sea.shot(square) {
                    Shot::Open if hint == Some(square) => "open water, hint",
                    Shot::Open => "open water",
                    Shot::Miss => "miss",
                    Shot::Hit if sea.ship(square).is_some_and(|ship| sea.is_sunk(ship)) => {
                        "hit, ship sunk"
                    }
                    Shot::Hit => "hit",
                };
                format!("Enemy {}: {what}", square_name(square))
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use eframe::egui::{Key, Pos2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(seed: u64) -> Harness<'static, SeaBattleGame> {
        let mut harness = Harness::builder().with_size([960.0, 600.0]).build_ui_state(
            |ui, game: &mut SeaBattleGame| game.ui(ui),
            SeaBattleGame::new(seed),
        );
        harness.run_steps(2);
        harness
    }

    fn enemy_square(harness: &Harness<'_, SeaBattleGame>, square: usize) -> Pos2 {
        harness
            .state()
            .layout
            .expect("laid out")
            .sea(COMPUTER)
            .cell_rect(square % SIZE, square / SIZE)
            .center()
    }

    #[test]
    fn layout_puts_two_whole_seas_side_by_side() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(900.0, 560.0));

        let layout = Layout::new(area);

        let (yours, theirs) = (layout.sea(YOU).rect(), layout.sea(COMPUTER).rect());
        assert!(area.contains_rect(yours) && area.contains_rect(theirs));
        assert!(yours.right() < theirs.left());
        assert!(yours.top() >= area.top() + TITLE_HEIGHT);
    }

    #[test]
    fn hint_marks_an_open_square_until_you_fire() {
        let mut harness = harness(6);

        harness.get_by_label("Hint").click();
        harness.run_steps(2);
        let square = harness.state().hint().expect("your turn");
        assert_eq!(harness.state().game.sea(COMPUTER).shot(square), Shot::Open);
        let pos = enemy_square(&harness, square);
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.drop_at(pos);
        harness.run_steps(2);

        assert_ne!(harness.state().game.sea(COMPUTER).shot(square), Shot::Open);
        assert_eq!(harness.state().hint(), None);
    }

    #[test]
    fn clicking_the_enemy_sea_fires_and_the_computer_replies() {
        let mut harness = harness(6);
        let pos = enemy_square(&harness, 44);

        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.drop_at(pos);
        harness.run_steps(2);
        assert_ne!(harness.state().game.sea(COMPUTER).shot(44), Shot::Open);
        assert_eq!(harness.state().game.to_move(), COMPUTER);
        // Wait out the computer's pause.
        std::thread::sleep(Duration::from_secs_f64(COMPUTER_PACE + 0.1));
        harness.run_steps(2);

        let state = harness.state();
        assert_eq!(state.game.to_move(), YOU);
        assert!(state.their_shot.is_some());
        assert!(state.status().starts_with("You fired at E5"));
    }

    #[test]
    fn keyboard_fires_at_the_highlighted_square() {
        let mut harness = harness(6);

        for key in [Key::ArrowRight, Key::ArrowRight, Key::ArrowDown, Key::Enter] {
            harness.key_press(key);
            harness.run();
        }

        // The first arrow shows the highlight on A1; then one right and one down.
        assert_ne!(
            harness.state().game.sea(COMPUTER).shot(SIZE + 1),
            Shot::Open
        );
    }

    #[test]
    fn sinking_the_enemy_fleet_wins() {
        let mut game = SeaBattleGame::new(2);
        let ships: Vec<usize> = (0..SQUARES)
            .filter(|&square| game.game.sea(COMPUTER).ship(square).is_some())
            .collect();

        for square in ships {
            game.fire(square);
            if game.game.winner().is_none() {
                game.their_shot = game.game.computer_fire().ok();
            }
        }

        assert_eq!(game.outcome(), Some(Outcome::Won));
        assert_eq!(game.afloat(COMPUTER), "All sunk");
        assert_eq!(square_name(0), "A1");
        assert_eq!(square_name(SQUARES - 1), "J10");
    }
}
