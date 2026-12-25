//! War table: both piles, the cards of the last round, and an auto-play switch.

use std::borrow::Cow;

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Slider, Ui, Vec2, pos2, vec2,
};
use gameforge_core::random_seed;
use gameforge_core::war::{Battle, Outcome, Player, War};
use serde::{Deserialize, Serialize};

use crate::card_painter::{card_size, paint_card_back, paint_card_face, paint_empty_slot};
use crate::game::Game;
use crate::games::Pacer;
use crate::keyboard::KeyCursor;
use crate::sound::{Cue, on_ok};
use crate::stats;

/// Widest a card may be drawn, in points.
const MAX_CARD_WIDTH: f32 = 110.0;
/// Horizontal distance between flips of one round, as a fraction of card width.
const FLIP_STEP: f32 = 1.45;
/// Offset of each face-down card laid in a war, as a fraction of card width.
const FACE_DOWN_STEP: f32 = 0.12;
/// Slowest and fastest auto-play speeds, in rounds per second.
const SPEEDS: std::ops::RangeInclusive<f32> = 1.0..=30.0;
const DEFAULT_SPEED: f32 = 4.0;
const WIN_COLOR: Color32 = Color32::from_rgb(240, 196, 64);

/// Screen positions of the table, computed fresh each frame from the available area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct TableLayout {
    card: Vec2,
    /// The computer's pile, top left.
    opponent_pile: Rect,
    /// Your pile, bottom left; clicking it plays a round.
    your_pile: Rect,
    /// Where the first flip of a round lands: the computer's card above, yours below.
    battle_origin: Pos2,
    battle_right: f32,
}

impl TableLayout {
    fn new(area: Rect) -> Self {
        // Two rows of cards plus a caption between them must fit the height.
        let card = card_size((area.height() / 3.2 / card_size(1.0).y).min(MAX_CARD_WIDTH));
        let margin = card.x * 0.3;
        let left = area.left() + margin;
        let opponent_pile = Rect::from_min_size(pos2(left, area.top() + margin), card);
        let your_pile = Rect::from_min_size(pos2(left, area.bottom() - margin - card.y), card);
        Self {
            card,
            opponent_pile,
            your_pile,
            battle_origin: pos2(opponent_pile.right() + card.x * 1.2, opponent_pile.top()),
            battle_right: area.right() - margin,
        }
    }

    /// The card rectangle for `player` in flip number `flip`, squeezed to fit `flips` flips.
    fn flip_rect(&self, flip: usize, flips: usize, player: Player) -> Rect {
        let room = self.battle_right - self.battle_origin.x - self.card.x;
        #[allow(clippy::cast_precision_loss)] // a round has a handful of flips
        let step = (self.card.x * FLIP_STEP).min(room / flips.saturating_sub(1).max(1) as f32);
        let top = match player {
            Player::Opponent => self.opponent_pile.top(),
            Player::You => self.your_pile.top(),
        };
        #[allow(clippy::cast_precision_loss)]
        let left = self.battle_origin.x + flip as f32 * step;
        Rect::from_min_size(pos2(left, top), self.card)
    }
}

/// The War game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct WarGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: War,
    auto_play: bool,
    /// Auto-play speed in rounds per second.
    speed: f32,
    auto_pace: Pacer,
    layout: Option<TableLayout>,
}

impl WarGame {
    /// Shuffle and deal a game from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: War::new(seed),
            auto_play: false,
            speed: DEFAULT_SPEED,
            auto_pace: Pacer::default(),
            layout: None,
        }
    }

    fn play_round(&mut self) {
        // Rounds after the game ends are refused; the buttons are disabled then anyway.
        let _ = on_ok(self.game.play_round(), Cue::Card);
    }

    fn controls(&mut self, ui: &mut Ui) {
        let over = self.game.outcome().is_some();
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!over, egui::Button::new("Play round"))
                .clicked()
            {
                self.play_round();
            }
            ui.checkbox(&mut self.auto_play, "Auto-play");
            ui.add_enabled(
                self.auto_play,
                Slider::new(&mut self.speed, SPEEDS)
                    .logarithmic(true)
                    .text("rounds per second"),
            );
        });
        ui.separator();
    }

    fn run_auto_play(&mut self, ui: &Ui) {
        if !self.auto_play || self.game.outcome().is_some() {
            return;
        }
        if self.auto_pace.ready(ui, 1.0 / f64::from(self.speed)) {
            self.play_round();
        }
    }

    fn paint(&self, ui: &Ui, layout: &TableLayout) {
        let painter = ui.painter();
        let text_color = ui.visuals().text_color();
        let font = FontId::proportional((layout.card.x * 0.2).max(12.0));
        for (player, pile, name) in [
            (Player::Opponent, layout.opponent_pile, "Computer"),
            (Player::You, layout.your_pile, "You"),
        ] {
            let held = self.game.cards_held(player);
            if held == 0 {
                paint_empty_slot(painter, pile, ui.visuals().weak_text_color());
            } else {
                paint_card_back(painter, pile);
            }
            let caption = pile.center_bottom() + vec2(0.0, 4.0);
            let label = format!("{name}: {held}");
            painter.text(caption, Align2::CENTER_TOP, label, font.clone(), text_color);
        }
        if let Some(battle) = self.game.last_battle() {
            paint_battle(painter, layout, battle);
            let middle = pos2(layout.battle_origin.x, layout.opponent_pile.bottom())
                .lerp(pos2(layout.battle_origin.x, layout.your_pile.top()), 0.5);
            painter.text(
                middle,
                Align2::LEFT_CENTER,
                battle_caption(battle),
                font.clone(),
                text_color,
            );
        }
        if let Some(outcome) = self.game.outcome() {
            let message = match outcome {
                Outcome::Won(Player::You) => "You win!",
                Outcome::Won(Player::Opponent) => "The computer wins",
                Outcome::Draw => "A draw",
            };
            painter.text(
                ui.max_rect().center(),
                Align2::CENTER_CENTER,
                message,
                FontId::proportional(layout.card.x * 0.5),
                WIN_COLOR,
            );
        }
    }
}

/// Paint every flip of `battle`, with each war's face-down cards fanned under the next flip.
fn paint_battle(painter: &Painter, layout: &TableLayout, battle: &Battle) {
    let flips = battle.flips.len();
    for (flip, pair) in battle.flips.iter().enumerate() {
        let laid = flip
            .checked_sub(1)
            .and_then(|war| battle.face_down.get(war))
            .copied()
            .unwrap_or_default();
        for (side, player) in Player::BOTH.into_iter().enumerate() {
            let rect = layout.flip_rect(flip, flips, player);
            for down in 0..laid[side] {
                #[allow(clippy::cast_precision_loss)] // at most 3 cards
                let shift = (laid[side] - down) as f32 * layout.card.x * FACE_DOWN_STEP;
                paint_card_back(painter, rect.translate(vec2(-shift, 0.0)));
            }
            paint_card_face(painter, rect, pair[side]);
        }
    }
}

/// One line describing a round, such as "War! You take 10 cards".
fn battle_caption(battle: &Battle) -> String {
    let war = if battle.was_war() { "War! " } else { "" };
    let pot = battle.pot();
    match battle.winner {
        Some(Player::You) => format!("{war}You take {pot} cards"),
        Some(Player::Opponent) => format!("{war}The computer takes {pot} cards"),
        None => format!("{war}Both players ran out of cards"),
    }
}

impl Game for WarGame {
    fn outcome(&self) -> Option<stats::Outcome> {
        self.game.outcome().map(|result| match result {
            Outcome::Won(Player::You) => stats::Outcome::Won,
            Outcome::Won(Player::Opponent) => stats::Outcome::Lost,
            Outcome::Draw => stats::Outcome::Drawn,
        })
    }

    fn new_game(&mut self) {
        let auto_play = self.auto_play;
        let speed = self.speed;
        *self = Self::new(random_seed());
        self.auto_play = auto_play;
        self.speed = speed;
    }

    fn status(&self) -> Cow<'_, str> {
        let rounds = self.game.rounds();
        let wars = self.game.wars();
        Cow::Owned(match self.game.outcome() {
            Some(Outcome::Won(Player::You)) => format!("You won after {rounds} rounds"),
            Some(Outcome::Won(Player::Opponent)) => {
                format!("The computer won after {rounds} rounds")
            }
            Some(Outcome::Draw) => format!("A draw after {rounds} rounds"),
            None => format!("Round {rounds}    Wars: {wars}"),
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area);
        let response = ui.allocate_rect(area, Sense::click());
        let targets = [layout.your_pile.center()];
        if self
            .cursor
            .press(ui, &response, &targets)
            .is_some_and(|press| layout.your_pile.contains(press.pos))
        {
            self.play_round();
        }
        self.run_auto_play(ui);
        self.paint(ui, &layout);
        self.cursor
            .paint(ui, &targets, layout.your_pile.height(), |_| {
                format!(
                    "Your pile: {} cards; press to play the top card",
                    self.game.cards_held(Player::You)
                )
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(game: WarGame) -> Harness<'static, WarGame> {
        Harness::builder()
            .with_size([900.0, 600.0])
            .build_ui_state(|ui, game: &mut WarGame| game.ui(ui), game)
    }

    #[test]
    fn layout_keeps_both_piles_and_flips_inside_the_area() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 500.0));

        let layout = TableLayout::new(area);

        assert!(area.contains_rect(layout.opponent_pile));
        assert!(area.contains_rect(layout.your_pile));
        assert!(!layout.opponent_pile.intersects(layout.your_pile));
        for flips in 1..=6 {
            let last = layout.flip_rect(flips - 1, flips, Player::You);
            assert!(last.right() <= layout.battle_right + 0.01, "{flips} flips");
        }
    }

    #[test]
    fn the_play_button_plays_a_round() {
        let mut harness = harness(WarGame::new(1));
        harness.run();

        harness.get_by_label("Play round").click();
        harness.run();

        assert_eq!(harness.state().game.rounds(), 1);
        assert!(harness.state().game.last_battle().is_some());
    }

    #[test]
    fn clicking_your_pile_plays_a_round() {
        let mut harness = harness(WarGame::new(2));
        harness.run();
        let pile = harness.state().layout.expect("laid out").your_pile.center();

        harness.hover_at(pile);
        harness.drag_at(pile);
        harness.run();
        harness.drop_at(pile);
        harness.run();

        assert_eq!(harness.state().game.rounds(), 1);
    }

    #[test]
    fn auto_play_keeps_playing_rounds() {
        let mut game = WarGame::new(3);
        game.auto_play = true;
        game.speed = *SPEEDS.end();
        let mut harness = harness(game);

        for _ in 0..10 {
            harness.step();
            std::thread::sleep(Duration::from_millis(40));
        }

        assert!(harness.state().game.rounds() >= 2);
    }

    #[test]
    fn new_game_keeps_the_auto_play_settings() {
        let mut game = WarGame::new(4);
        game.auto_play = true;
        game.speed = 9.0;
        game.play_round();

        game.new_game();

        assert!(game.auto_play);
        assert!((game.speed - 9.0).abs() < f32::EPSILON);
        assert_eq!(game.game.rounds(), 0);
    }

    #[test]
    fn captions_name_the_winner_and_mark_wars() {
        let mut game = War::new(1);
        while !game.last_battle().is_some_and(Battle::was_war) && game.outcome().is_none() {
            game.play_round().expect("round");
        }

        let caption = game.last_battle().map(battle_caption).unwrap_or_default();

        assert!(caption.starts_with("War! "), "{caption}");
    }
}
