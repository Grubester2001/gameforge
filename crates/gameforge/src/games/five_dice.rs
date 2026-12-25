//! Five Dice table: the dice with a Roll button, and both scorecards side by side. The
//! computer plays its turns step by step so you can follow them.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Color32, FontId, Grid, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use gameforge_core::five_dice::{BONUS_THRESHOLD, Category, DICE, FiveDice, Hint, PLAYERS};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use super::{Pacer, paint_hint};
use crate::game::Game;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// The computer, as a player index.
const COMPUTER: usize = 1;
/// Seconds between the computer's steps.
const COMPUTER_PACE: f64 = 0.7;
/// About the width of the scorecard's row-name column, for centring it, and the least
/// width of every column, in points.
const NAME_COLUMN: f32 = 170.0;
const SCORE_COLUMN: f32 = 80.0;
/// Space between scorecard columns, in points.
const COLUMN_GAP: f32 = 32.0;
/// Side of one die, in points.
const DIE_SIZE: f32 = 64.0;
const DIE_FACE: Color32 = Color32::from_rgb(248, 246, 240);
const KEPT_FACE: Color32 = Color32::from_rgb(196, 222, 255);
const PIP: Color32 = Color32::from_rgb(25, 25, 30);

/// The Five Dice game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct FiveDiceGame {
    game: FiveDice,
    /// The keyboard highlight on the dice.
    cursor: KeyCursor,
    /// Spaces out the computer's steps.
    pace: Pacer,
    /// The dice row, as last laid out.
    dice_area: Option<Rect>,
    /// The hint shown, with the moment it was asked for; it shows until the game moves
    /// on. Not saved.
    #[serde(skip)]
    hint: Option<(Hint, Moment)>,
}

/// What changes with every action in Five Dice: the dice, which are held, the rolls left,
/// whose turn it is and how many rows both players have scored.
type Moment = ([u8; DICE], [bool; DICE], u8, usize, usize);

impl FiveDiceGame {
    /// Start a game whose rolls come from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            game: FiveDice::new(seed),
            cursor: KeyCursor::default(),
            pace: Pacer::default(),
            dice_area: None,
            hint: None,
        }
    }

    /// The game's state now, to tell when a hint has gone stale.
    fn moment(&self) -> Moment {
        let game = &self.game;
        let scored = (0..PLAYERS)
            .flat_map(|player| Category::ALL.map(|category| game.card(player).get(category)))
            .flatten()
            .count();
        (
            game.dice(),
            game.held(),
            game.rolls_left(),
            game.to_move(),
            scored,
        )
    }

    /// The hint to show, while the game is where it was when Hint was pressed.
    fn shown_hint(&self) -> Option<Hint> {
        self.hint
            .filter(|&(_, moment)| moment == self.moment())
            .map(|(hint, _)| hint)
    }

    /// Whether it is your turn in a game still going.
    fn your_turn(&self) -> bool {
        self.game.to_move() != COMPUTER && !self.game.is_over()
    }

    /// One step of the computer's turn: roll, change what it keeps, or score.
    fn computer_step(&mut self) {
        let game = &mut self.game;
        if !game.has_rolled() {
            let _ = game.roll();
            return;
        }
        let wanted = game.computer_holds();
        if game.rolls_left() > 0 && wanted != [true; DICE] {
            if wanted == game.held() {
                let _ = game.roll();
            } else {
                for (index, (want, held)) in wanted.into_iter().zip(game.held()).enumerate() {
                    if want != held {
                        let _ = game.toggle_hold(index);
                    }
                }
            }
            return;
        }
        let _ = game.choose(game.computer_category());
    }

    /// The middle of each die in `area`, left to right.
    fn die_rects(area: Rect) -> [Rect; DICE] {
        let gap = DIE_SIZE * 0.3;
        #[allow(clippy::cast_precision_loss)] // five dice
        let width = DICE as f32 * DIE_SIZE + (DICE - 1) as f32 * gap;
        let left = area.center().x - width / 2.0;
        std::array::from_fn(|index| {
            #[allow(clippy::cast_precision_loss)]
            let min = pos2(left + index as f32 * (DIE_SIZE + gap), area.top());
            Rect::from_min_size(min, vec2(DIE_SIZE, DIE_SIZE))
        })
    }

    /// The dice, which you can click to keep, and the Roll button.
    fn dice_row(&mut self, ui: &mut Ui) {
        let (area, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), DIE_SIZE * 1.45), Sense::click());
        let rects = Self::die_rects(area);
        let targets: Vec<Pos2> = rects.iter().map(Rect::center).collect();
        if let Some(press) = self.cursor.press(ui, &response, &targets)
            && self.your_turn()
            && let Some(index) = rects.iter().position(|rect| rect.contains(press.pos))
        {
            let _ = self.game.toggle_hold(index);
        }
        let painter = ui.painter();
        let rolled = self.game.has_rolled();
        for ((rect, die), kept) in rects.iter().zip(self.game.dice()).zip(self.game.held()) {
            paint_die(painter, *rect, die, kept, rolled);
        }
        let hint = self.shown_hint();
        if let Some(Hint::Keep(keep)) = hint {
            for (rect, _) in rects.iter().zip(keep).filter(|&(_, kept)| kept) {
                paint_hint(painter, rect.expand(4.0));
            }
        }
        let (dice, held) = (self.game.dice(), self.game.held());
        self.cursor.paint(ui, &targets, DIE_SIZE * 1.15, |index| {
            let face = if rolled {
                Cow::Owned(dice[index].to_string())
            } else {
                Cow::Borrowed("not rolled")
            };
            let kept = if held[index] { ", kept" } else { "" };
            let hinted = match hint {
                Some(Hint::Keep(keep)) if keep[index] => ", hint: keep",
                Some(Hint::Roll | Hint::Keep(_) | Hint::Score(_)) | None => "",
            };
            format!("Die {}: {face}{kept}{hinted}", index + 1)
        });
        self.dice_area = Some(area);

        ui.vertical_centered(|ui| {
            let left = self.game.rolls_left();
            let label = format!("Roll ({left} left)");
            let roll = ui.add_enabled(
                self.your_turn() && left > 0,
                eframe::egui::Button::new(label),
            );
            if matches!(hint, Some(Hint::Roll | Hint::Keep(_))) {
                paint_hint(ui.painter(), roll.rect.expand(3.0));
            }
            if roll.clicked() {
                let _ = self.game.roll();
            }
            if ui
                .add_enabled(
                    self.your_turn() && hint.is_none(),
                    eframe::egui::Button::new("Hint"),
                )
                .on_hover_text("Show what the computer would do with these dice")
                .clicked()
            {
                self.hint = self.game.hint().map(|hint| (hint, self.moment()));
            }
        });
    }

    /// Both scorecards; on your turn your open rows are buttons showing what they would
    /// score.
    fn scorecards(&mut self, ui: &mut Ui) {
        let choosing = self.your_turn() && self.game.has_rolled();
        let dice = self.game.dice();
        let hinted_row = match self.shown_hint() {
            Some(Hint::Score(category)) => Some(category),
            Some(Hint::Roll | Hint::Keep(_)) | None => None,
        };
        let mut chosen = None;
        // A grid lays out from the left, so indent it by half the space it leaves.
        let width = NAME_COLUMN + 2.0 * (SCORE_COLUMN + COLUMN_GAP);
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        Grid::new("five_dice_scores")
            .num_columns(3)
            .striped(true)
            .spacing([COLUMN_GAP, 6.0])
            .min_col_width(SCORE_COLUMN)
            .show(ui, |ui| {
                ui.strong("Row");
                ui.strong("You");
                ui.strong("Computer");
                ui.end_row();
                for category in Category::ALL {
                    ui.label(category.name());
                    let mine = self.game.card(0).get(category);
                    match mine {
                        Some(points) => {
                            ui.label(points.to_string());
                        }
                        None if choosing => {
                            let points = category.score(&dice);
                            let button = ui
                                .button(format!("+{points}"))
                                .on_hover_text(format!("Score {points} in {}", category.name()));
                            if hinted_row == Some(category) {
                                paint_hint(ui.painter(), button.rect.expand(2.0));
                            }
                            if button.clicked() {
                                chosen = Some(category);
                            }
                        }
                        None => {
                            ui.weak("-");
                        }
                    }
                    let theirs = self.game.card(COMPUTER).get(category);
                    ui.label(theirs.map_or_else(|| "-".to_owned(), |points| points.to_string()));
                    ui.end_row();
                    if category == Category::Sixes {
                        ui.label(format!("Upper total (bonus at {BONUS_THRESHOLD})"));
                        for player in 0..PLAYERS {
                            let card = self.game.card(player);
                            ui.label(format!("{} + {}", card.upper(), card.bonus()));
                        }
                        ui.end_row();
                    }
                }
                ui.strong("Total");
                for player in 0..PLAYERS {
                    ui.strong(self.game.card(player).total().to_string());
                }
                ui.end_row();
            });
        if let Some(category) = chosen {
            let _ = self.game.choose(category);
        }
    }
}

/// Paint one die showing `face` in `rect`; kept dice are tinted and labelled. Before the
/// first roll of a turn the dice are drawn faded.
fn paint_die(painter: &Painter, rect: Rect, face: u8, kept: bool, rolled: bool) {
    let fill = if kept { KEPT_FACE } else { DIE_FACE };
    let opacity = if rolled { 1.0 } else { 0.35 };
    painter.rect(
        rect,
        rect.width() * 0.16,
        fill.gamma_multiply(opacity),
        Stroke::new(1.5, PIP.gamma_multiply(opacity)),
        StrokeKind::Inside,
    );
    // Pip positions on a 3 x 3 grid, as (column, row) from -1 to 1.
    let pips: &[(f32, f32)] = match face {
        1 => &[(0.0, 0.0)],
        2 => &[(-1.0, -1.0), (1.0, 1.0)],
        3 => &[(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)],
        4 => &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)],
        5 => &[
            (-1.0, -1.0),
            (1.0, -1.0),
            (0.0, 0.0),
            (-1.0, 1.0),
            (1.0, 1.0),
        ],
        _ => &[
            (-1.0, -1.0),
            (1.0, -1.0),
            (-1.0, 0.0),
            (1.0, 0.0),
            (-1.0, 1.0),
            (1.0, 1.0),
        ],
    };
    let spread = rect.width() * 0.27;
    for &(x, y) in pips {
        painter.circle_filled(
            rect.center() + vec2(x, y) * spread,
            rect.width() * 0.085,
            PIP.gamma_multiply(opacity),
        );
    }
    if kept {
        painter.text(
            pos2(rect.center().x, rect.bottom() + 4.0),
            Align2::CENTER_TOP,
            "Kept",
            FontId::proportional(14.0),
            KEPT_FACE,
        );
    }
}

impl Game for FiveDiceGame {
    fn outcome(&self) -> Option<Outcome> {
        if !self.game.is_over() {
            return None;
        }
        let [yours, theirs] = [0, COMPUTER].map(|player| self.game.card(player).total());
        Some(match yours.cmp(&theirs) {
            std::cmp::Ordering::Greater => Outcome::Won,
            std::cmp::Ordering::Less => Outcome::Lost,
            std::cmp::Ordering::Equal => Outcome::Drawn,
        })
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        let [yours, theirs] = [0, COMPUTER].map(|player| self.game.card(player).total());
        if let Some(outcome) = self.outcome() {
            let verdict = match outcome {
                Outcome::Won => "You win",
                Outcome::Lost => "The computer wins",
                Outcome::Drawn => "A tie",
            };
            return Cow::Owned(format!("{verdict}, {yours} to {theirs}. Press New game"));
        }
        if !self.your_turn() {
            return Cow::Borrowed("The computer is rolling...");
        }
        Cow::Borrowed(match self.game.rolls_left() {
            3 => "Your turn: press Roll",
            0 => "No rolls left: choose a row to score",
            _ => "Keep dice and roll again, or choose a row to score",
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        if self.game.is_over() || self.your_turn() {
            self.pace.hold(ui);
        } else if self.pace.ready(ui, COMPUTER_PACE) {
            self.computer_step();
        }
        ui.add_space(8.0);
        self.dice_row(ui);
        ui.add_space(12.0);
        ui.separator();
        ui.horizontal(|ui| self.scorecards(ui));
        if !self.game.is_over() {
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Kept dice stay put when you roll again.").weak());
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(seed: u64) -> Harness<'static, FiveDiceGame> {
        let mut harness = Harness::builder().with_size([800.0, 760.0]).build_ui_state(
            |ui, game: &mut FiveDiceGame| game.ui(ui),
            FiveDiceGame::new(seed),
        );
        harness.run();
        harness
    }

    #[test]
    fn rolling_keeping_a_die_and_scoring_a_row_passes_the_turn() {
        let mut harness = harness(4);

        harness.get_by_label("Roll (3 left)").click();
        harness.run();
        let first = harness.state().dice_area.expect("laid out");
        let first_die = FiveDiceGame::die_rects(first)[0].center();
        harness.hover_at(first_die);
        harness.drag_at(first_die);
        harness.drop_at(first_die);
        harness.run();
        assert!(harness.state().game.held()[0]);
        harness.get_by_label("Roll (2 left)").click();
        harness.run();
        // Buttons show only the points, so pick a row whose points no other row shares.
        let dice = harness.state().game.dice();
        let scores = Category::ALL.map(|category| category.score(&dice));
        let row = Category::ALL
            .into_iter()
            .find(|category| {
                let points = category.score(&dice);
                scores.iter().filter(|&&other| other == points).count() == 1
            })
            .expect("some row scores differently from the rest");
        harness
            .get_by_label(&format!("+{}", row.score(&dice)))
            .click();
        harness.run();

        let state = harness.state();
        assert!(state.game.card(0).get(row).is_some());
        assert_eq!(state.game.to_move(), COMPUTER);
        assert_eq!(state.status(), "The computer is rolling...");
    }

    #[test]
    fn hint_shows_until_the_dice_change() {
        let mut harness = harness(4);

        harness.get_by_label("Hint").click();
        harness.run();
        assert_eq!(harness.state().shown_hint(), Some(Hint::Roll));
        harness.get_by_label("Roll (3 left)").click();
        harness.run();

        assert_eq!(harness.state().shown_hint(), None);
    }

    #[test]
    fn the_computer_plays_its_turn_and_hands_back_the_dice() {
        let mut game = FiveDiceGame::new(2);
        game.game.roll().expect("roll");
        game.game.choose(Category::Chance).expect("score");

        // At most: one roll plus two rounds of keeping and rolling, then scoring.
        for _ in 0..6 {
            if game.your_turn() {
                break;
            }
            game.computer_step();
        }

        assert!(game.your_turn());
        assert_eq!(
            Category::ALL
                .iter()
                .filter(|&&category| game.game.card(COMPUTER).get(category).is_some())
                .count(),
            1
        );
    }

    #[test]
    fn a_finished_game_reports_the_winner() {
        let mut game = FiveDiceGame::new(5);
        while !game.game.is_over() {
            if game.your_turn() {
                game.game.roll().expect("roll");
                game.game
                    .choose(game.game.computer_category())
                    .expect("score");
            } else {
                game.computer_step();
            }
        }

        let [yours, theirs] = [0, COMPUTER].map(|player| game.game.card(player).total());
        let expected = match yours.cmp(&theirs) {
            std::cmp::Ordering::Greater => Outcome::Won,
            std::cmp::Ordering::Less => Outcome::Lost,
            std::cmp::Ordering::Equal => Outcome::Drawn,
        };
        assert_eq!(game.outcome(), Some(expected));
        assert!(game.status().ends_with("Press New game"));
    }
}
