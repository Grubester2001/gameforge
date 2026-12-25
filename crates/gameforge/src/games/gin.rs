//! Gin Rummy table: the computer's seat across the top, the stock, the discard pile and a
//! running commentary in the middle, and your hand along the bottom, grouped into melds
//! with the deadwood raised.

use std::borrow::Cow;

use eframe::egui::{Button, Pos2, Sense, Ui};
use gameforge_core::cards::Card;
use gameforge_core::gin::{
    Action, COMPUTER, Event, GAME_TARGET, GinRummy, HandResult, Melding, Phase, YOU, arrange,
};
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::paint_card_face;
use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::KeyCursor;
use crate::seat_table::{Holding, SeatLayout, hand_spots};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Seconds between the computer's actions, so you can follow them.
const COMPUTER_DELAY: f64 = 0.8;

/// Who `player` is, starting a sentence.
const fn player_name(player: usize) -> &'static str {
    if player == YOU { "You" } else { "The computer" }
}

/// One line of commentary for `event`, hiding the computer's stock draws.
fn describe(event: &Event) -> String {
    match *event {
        Event::DrewStock { player: YOU, card } => format!("You drew the {card}"),
        Event::DrewStock { .. } => "The computer drew from the stock".to_owned(),
        Event::TookDiscard { player, card } => {
            format!("{} took the {card}", player_name(player))
        }
        Event::Discarded { player, card } => {
            format!("{} discarded the {card}", player_name(player))
        }
    }
}

/// How a hand ended, in words.
fn result_text(result: &HandResult) -> String {
    match result {
        HandResult::Drawn => "The stock ran out with no knock: nobody scores.".to_owned(),
        HandResult::Knocked {
            knocker,
            winner,
            points,
            gin,
            undercut,
            deadwood,
            laid_off,
        } => {
            let who = player_name(*knocker);
            let how = if *gin {
                format!("{who} went gin")
            } else {
                format!("{who} knocked with {} deadwood", deadwood[*knocker])
            };
            let laid = match laid_off.len() {
                0 => String::new(),
                count => format!(", {count} laid off"),
            };
            let against = if *gin {
                String::new()
            } else {
                format!(" against {}{laid}", deadwood[1 - *knocker])
            };
            let verb = if *winner == YOU { "score" } else { "scores" };
            let undercut = if *undercut { " Undercut!" } else { "" };
            format!(
                "{how}{against}.{undercut} {} {verb} {points}.",
                player_name(*winner)
            )
        }
    }
}

/// The Gin Rummy game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct GinGame {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: GinRummy,
    pacer: Pacer,
    layout: Option<SeatLayout>,
    /// Whether Knock was pressed and the card to discard face down is awaited. Not saved.
    #[serde(skip)]
    knocking: bool,
    /// Whether Hint was pressed this turn. Not saved.
    #[serde(skip)]
    hinting: bool,
}

impl GinGame {
    /// Start a game whose shuffles come from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: GinRummy::new(seed),
            pacer: Pacer::default(),
            layout: None,
            knocking: false,
            hinting: false,
        }
    }

    fn your_turn(&self) -> bool {
        self.game.current() == YOU && self.game.phase() != Phase::HandOver
    }

    /// What the computer would do in your place, once Hint is pressed on your turn. It
    /// sees only your hand, the discard pile and what the computer was seen to take.
    fn hint(&self) -> Option<Action> {
        (self.hinting && self.your_turn()).then(|| self.game.computer_action())
    }

    /// Whether some discard would let you knock now.
    fn can_knock(&self) -> bool {
        self.your_turn()
            && self
                .game
                .hand(YOU)
                .iter()
                .any(|&card| self.game.can_knock_with(card))
    }

    /// Carry out `action` for you; the table offers only legal ones.
    fn act(&mut self, action: Action) {
        if self.your_turn() {
            let _ = on_ok(self.game.act(action), Cue::Card);
            self.knocking = false;
            self.hinting = false;
        }
    }

    /// Your hand as shown: each meld in turn, then the deadwood.
    fn shown(melding: &Melding) -> Vec<Card> {
        melding
            .melds
            .iter()
            .flatten()
            .chain(&melding.deadwood)
            .copied()
            .collect()
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let hint = self.hint();
            let knock = ui.add_enabled(
                self.can_knock(),
                Button::new("Knock").selected(self.knocking),
            );
            if matches!(hint, Some(Action::Knock(_))) {
                paint_hint(ui.painter(), knock.rect.expand(3.0));
            }
            if knock
                .on_hover_text("Pick the card to discard face down and end the hand")
                .clicked()
            {
                self.knocking = !self.knocking;
            }
            let tip = "Show what the computer would do with your hand";
            if hint_button(ui, self.your_turn() && hint.is_none(), tip) {
                self.hinting = true;
            }
            let more_hands = self.game.phase() == Phase::HandOver && self.game.winner().is_none();
            if more_hands && ui.button("Next hand").clicked() {
                self.game.next_hand();
            }
        });
        ui.separator();
    }

    fn handle_press(&mut self, layout: &SeatLayout, shown: &[Card], pos: Pos2) {
        if !self.your_turn() {
            return;
        }
        let action = match self.game.phase() {
            Phase::Draw if layout.stock.contains(pos) => Action::DrawStock,
            Phase::Draw if layout.pile.contains(pos) => Action::TakeDiscard,
            Phase::Discard => {
                let Some(&card) = layout
                    .hand_card_at(shown.len(), pos)
                    .and_then(|index| shown.get(index))
                else {
                    return;
                };
                if self.knocking {
                    Action::Knock(card)
                } else {
                    Action::Discard(card)
                }
            }
            Phase::Draw | Phase::HandOver => return,
        };
        self.act(action);
    }

    fn run_computer(&mut self, ui: &Ui) {
        if self.game.current() == YOU || self.game.phase() == Phase::HandOver {
            self.pacer.hold(ui);
        } else if self.pacer.ready(ui, COMPUTER_DELAY) {
            // The computer only chooses legal actions.
            let _ = on_ok(self.game.act(self.game.computer_action()), Cue::Card);
        }
    }

    /// Whether `card` in your hand is raised: while knocking, the cards you could knock
    /// with; otherwise your deadwood.
    fn raised(&self, melding: &Melding, card: Card) -> bool {
        if self.knocking {
            self.game.can_knock_with(card)
        } else {
            melding.deadwood.contains(&card)
        }
    }

    fn paint(&self, ui: &Ui, layout: &SeatLayout, melding: &Melding, shown: &[Card]) {
        let [your_score, computer_score] = self.game.scores();
        let over = self.game.phase() == Phase::HandOver;
        let computer_hand: Vec<Card>;
        let holding = if over {
            computer_hand = Self::shown(&arrange(self.game.hand(COMPUTER)));
            Holding::FaceUp(&computer_hand)
        } else {
            Holding::FaceDown(self.game.hand(COMPUTER).len())
        };
        let title = format!("The computer    Score: {computer_score}");
        let active = self.game.current() == COMPUTER && !over;
        layout.paint_seat(ui, 1, &title, holding, active);
        let stock = self.game.stock_len();
        layout.paint_stock(ui, stock, &format!("Stock: {stock}"));
        if let Some(top) = self.game.discard_top() {
            paint_card_face(ui.painter(), layout.pile, top);
        }
        let result = self.game.result().map(result_text);
        let lines = result
            .into_iter()
            .chain(self.game.events().iter().rev().map(describe));
        layout.paint_log(ui, lines);
        let caption = format!(
            "Your score: {your_score}    Deadwood: {}",
            melding.deadwood_points()
        );
        layout.paint_hand(ui, shown, |card| self.raised(melding, card), &caption);
        let hinted = match self.hint() {
            Some(Action::DrawStock) => Some(layout.stock),
            Some(Action::TakeDiscard) => Some(layout.pile),
            Some(Action::Discard(card) | Action::Knock(card)) => shown
                .iter()
                .position(|&held| held == card)
                .and_then(|index| {
                    layout.hand_card_rect(shown.len(), index, self.raised(melding, card))
                }),
            None => None,
        };
        if let Some(rect) = hinted {
            paint_hint(ui.painter(), rect);
        }
    }

    /// What a screen reader says for keyboard target `index`: the stock, the discard
    /// pile, then your cards as shown.
    fn describe_target(&self, melding: &Melding, shown: &[Card], index: usize) -> String {
        match index {
            0 => format!("Stock: {} cards", self.game.stock_len()),
            1 => self.game.discard_top().map_or_else(
                || "Discard pile: empty".to_owned(),
                |top| format!("Discard pile: {top}"),
            ),
            _ => {
                // The spots were laid out before this frame's action, so one may be gone.
                let Some(&card) = shown.get(index - 2) else {
                    return String::new();
                };
                let role = if melding.deadwood.contains(&card) {
                    "deadwood"
                } else {
                    "in a meld"
                };
                format!("Your {card}, {role}")
            }
        }
    }
}

impl Game for GinGame {
    fn outcome(&self) -> Option<Outcome> {
        if self.game.phase() != Phase::HandOver {
            return None;
        }
        Some(match self.game.result()?.winner() {
            Some(YOU) => Outcome::Won,
            Some(_) => Outcome::Lost,
            None => Outcome::Drawn,
        })
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn status(&self) -> Cow<'_, str> {
        if let Some(winner) = self.game.winner() {
            let [you, computer] = self.game.scores();
            let verb = if winner == YOU { "win" } else { "wins" };
            return Cow::Owned(format!(
                "{} {verb} the game, {you} to {computer}, first to {GAME_TARGET}. Press New \
                 game to play again.",
                player_name(winner)
            ));
        }
        match (self.game.current(), self.game.phase()) {
            (_, Phase::HandOver) => Cow::Borrowed("Hand over: press Next hand to keep playing"),
            (YOU, Phase::Draw) => Cow::Borrowed(
                "Your turn: click the stock to draw, or the discard pile to take its card",
            ),
            (YOU, Phase::Discard) if self.knocking => {
                Cow::Borrowed("Click the card to discard face down and knock")
            }
            (YOU, Phase::Discard) => {
                Cow::Borrowed("Click a card to discard it. Raised cards are deadwood")
            }
            (_, Phase::Draw | Phase::Discard) => Cow::Borrowed("The computer is playing..."),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = SeatLayout::new(area, 2);
        let response = ui.allocate_rect(area, Sense::click());
        let melding = arrange(self.game.hand(YOU));
        let shown = Self::shown(&melding);
        let targets: Vec<Pos2> = [layout.stock.center(), layout.pile.center()]
            .into_iter()
            .chain(hand_spots(layout.hand, layout.card, shown.len()))
            .collect();
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            self.handle_press(&layout, &shown, press.pos);
        }
        self.run_computer(ui);
        let melding = arrange(self.game.hand(YOU));
        let shown = Self::shown(&melding);
        self.paint(ui, &layout, &melding, &shown);
        self.cursor
            .paint(ui, &targets, layout.card.x * 0.5, |index| {
                self.describe_target(&melding, &shown, index)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(seed: u64) -> Harness<'static, GinGame> {
        let mut harness = Harness::builder()
            .with_size([900.0, 700.0])
            .build_ui_state(|ui, game: &mut GinGame| game.ui(ui), GinGame::new(seed));
        harness.run();
        harness
    }

    fn layout(harness: &Harness<'_, GinGame>) -> SeatLayout {
        harness
            .state()
            .layout
            .clone()
            .expect("laid out after the first frame")
    }

    fn click(harness: &mut Harness<'_, GinGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    /// A seed where you play first (even hand numbers start with you).
    fn your_turn_seed() -> u64 {
        (0..50)
            .find(|&seed| GinRummy::new(seed).current() == YOU)
            .expect("you start the first hand")
    }

    #[test]
    fn drawing_then_clicking_a_card_discards_it() {
        let mut harness = harness(your_turn_seed());
        let table = layout(&harness);

        click(&mut harness, table.stock.center());
        assert_eq!(harness.state().game.phase(), Phase::Discard);
        let melding = arrange(harness.state().game.hand(YOU));
        let shown = GinGame::shown(&melding);
        let last = table
            .hand_card_rect(shown.len(), shown.len() - 1, false)
            .expect("a card")
            .center();
        click(&mut harness, last);

        let state = harness.state();
        assert_eq!(state.game.hand(YOU).len(), 10);
        assert_eq!(state.game.current(), COMPUTER);
        assert_eq!(state.game.discard_top(), shown.last().copied());
    }

    #[test]
    fn hint_suggests_the_computers_choice_and_readers_hear_the_table() {
        let mut harness = harness(your_turn_seed());

        harness.get_by_label("Hint").click();
        harness.run();

        let state = harness.state();
        assert!(matches!(
            state.hint(),
            Some(Action::DrawStock | Action::TakeDiscard)
        ));
        harness.get_by_label_contains("Stock: 31 cards");
        harness.get_by_label_contains("Discard pile: ");
    }

    #[test]
    fn the_computer_takes_its_turn() {
        let mut game = GinGame::new(your_turn_seed());
        game.act(Action::DrawStock);
        let card = game.game.hand(YOU)[0];
        game.act(Action::Discard(card));
        let mut harness = Harness::builder()
            .with_size([900.0, 700.0])
            .build_ui_state(|ui, game: &mut GinGame| game.ui(ui), game);

        // Two actions (a draw and a discard), each after the computer's delay.
        for _ in 0..12 {
            harness.step();
            std::thread::sleep(std::time::Duration::from_millis(200));
            if harness.state().game.current() == YOU {
                break;
            }
        }

        let state = harness.state();
        assert!(
            state.game.current() == YOU || state.game.phase() == Phase::HandOver,
            "the computer has played"
        );
    }

    #[test]
    fn results_read_as_sentences() {
        let knock = HandResult::Knocked {
            knocker: YOU,
            winner: COMPUTER,
            points: 27,
            gin: false,
            undercut: true,
            deadwood: [6, 4],
            laid_off: Vec::new(),
        };
        assert_eq!(
            result_text(&knock),
            "You knocked with 6 deadwood against 4. Undercut! The computer scores 27."
        );
        let gin = HandResult::Knocked {
            knocker: COMPUTER,
            winner: COMPUTER,
            points: 40,
            gin: true,
            undercut: false,
            deadwood: [15, 0],
            laid_off: Vec::new(),
        };
        assert_eq!(
            result_text(&gin),
            "The computer went gin. The computer scores 40."
        );
    }
}
