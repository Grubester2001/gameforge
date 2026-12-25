//! Blackjack table: the dealer's cards on top, your hands below, and the bet and play
//! buttons above the felt.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Button, Color32, DragValue, FontId, Painter, Pos2, Rect, Role, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use gameforge_core::blackjack::{
    Blackjack, MIN_BET, Move, Outcome, Phase, STARTING_BANK, hand_value,
};
use gameforge_core::cards::Card;
use gameforge_core::random_seed;
use serde::{Deserialize, Serialize};

use crate::card_painter::{card_size, paint_card_back, paint_card_face};
use crate::game::Game;
use crate::keyboard::label_region;
use crate::sound::{Cue, on_ok};
use crate::stats;

/// Widest a card may be drawn, in points.
const MAX_CARD_WIDTH: f32 = 110.0;
/// Horizontal offset between cards of one hand, as a fraction of card width.
const FAN_STEP: f32 = 0.32;
/// The bet offered at the start.
const DEFAULT_BET: u32 = 50;
const HIGHLIGHT: Color32 = Color32::from_rgb(240, 196, 64);
const WIN_COLOR: Color32 = Color32::from_rgb(96, 200, 120);
const LOSS_COLOR: Color32 = Color32::from_rgb(230, 96, 96);

/// The play buttons in toolbar order, with their labels.
const MOVES: [(Move, &str); 4] = [
    (Move::Hit, "Hit"),
    (Move::Stand, "Stand"),
    (Move::Double, "Double"),
    (Move::Split, "Split"),
];

/// A short label for `outcome` and the chips it won or lost on a `bet`.
fn outcome_label(outcome: Outcome, bet: u32) -> (String, Color32) {
    let net = i64::from(outcome.payout(bet)) - i64::from(bet);
    let name = match outcome {
        Outcome::Blackjack => "Blackjack!",
        Outcome::Win => "Win",
        Outcome::Push => "Push",
        Outcome::Lose => "Lose",
        Outcome::Bust => "Bust",
    };
    let color = match net.signum() {
        1 => WIN_COLOR,
        -1 => LOSS_COLOR,
        _ => Color32::GRAY,
    };
    (format!("{name} {net:+}"), color)
}

/// Screen positions of the table, computed fresh each frame from the available area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct TableLayout {
    card: Vec2,
    /// Where the dealer's first card sits.
    dealer: Pos2,
    /// The strip where your hands are laid out side by side.
    hands: Rect,
}

impl TableLayout {
    fn new(area: Rect) -> Self {
        let card = card_size((area.height() * 0.3 / card_size(1.0).y).min(MAX_CARD_WIDTH));
        let margin = card.x * 0.3;
        let hands_top = area.bottom() - card.y - card.y * 0.45;
        Self {
            card,
            dealer: pos2(area.center().x - card.x, area.top() + margin + 24.0),
            hands: Rect::from_min_max(
                pos2(area.left() + margin, hands_top),
                pos2(area.right() - margin, area.bottom()),
            ),
        }
    }

    /// Width of a hand of `cards` cards when fanned.
    fn hand_width(&self, cards: usize) -> f32 {
        #[allow(clippy::cast_precision_loss)] // a hand holds a dozen cards at most
        let extra = cards.saturating_sub(1) as f32 * self.card.x * FAN_STEP;
        self.card.x + extra
    }

    /// Where hand `index` of `count` starts, with the hands centered side by side.
    fn hand_origin(&self, index: usize, count: usize) -> Pos2 {
        #[allow(clippy::cast_precision_loss)] // at most four hands
        let slot = self.hands.width() / count.max(1) as f32;
        #[allow(clippy::cast_precision_loss)]
        let center = self.hands.left() + slot * (index as f32 + 0.5);
        pos2(center - self.card.x, self.hands.top())
    }

    /// Rectangles of `cards` cards fanned from `origin`.
    fn fan(&self, origin: Pos2, cards: usize) -> impl Iterator<Item = Rect> {
        let step = self.card.x * FAN_STEP;
        let card = self.card;
        (0..cards).map(move |index| {
            #[allow(clippy::cast_precision_loss)]
            let offset = vec2(index as f32 * step, 0.0);
            Rect::from_min_size(origin + offset, card)
        })
    }
}

/// The Blackjack game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct BlackjackGame {
    table: Blackjack,
    bet: u32,
    show_hints: bool,
    layout: Option<TableLayout>,
}

impl BlackjackGame {
    /// Open a table shuffled from `seed` with a full bank.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            table: Blackjack::new(seed),
            bet: DEFAULT_BET,
            show_hints: false,
            layout: None,
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let playing = self.table.phase() == Phase::Playing;
            if self.table.is_broke() {
                if ui.button("Reset bank").clicked() {
                    self.table.reset_bank();
                }
            } else if !playing {
                let label = ui.label("Bet").id;
                let most = self.table.bank() - self.table.bank() % MIN_BET;
                self.bet = self.bet.clamp(MIN_BET, most);
                ui.add(
                    DragValue::new(&mut self.bet)
                        .range(MIN_BET..=most)
                        .speed(MIN_BET)
                        .prefix("$"),
                )
                .labelled_by(label);
                // Dragging can land between steps; bets go up in steps of MIN_BET.
                self.bet -= self.bet % MIN_BET;
                if ui.button("Deal").clicked() {
                    // The bet was just clamped to what the bank covers, so this succeeds.
                    let _ = on_ok(self.table.deal(self.bet), Cue::Card);
                }
            }
            ui.separator();
            let hint = self.show_hints.then(|| self.table.hint()).flatten();
            for (action, label) in MOVES {
                let text = if hint == Some(action) {
                    Cow::Owned(format!("{label} (suggested)"))
                } else {
                    Cow::Borrowed(label)
                };
                if ui
                    .add_enabled(self.table.can(action), Button::new(text))
                    .clicked()
                {
                    // Only enabled moves can be clicked, so this succeeds.
                    let _ = on_ok(self.table.act(action), Cue::Card);
                }
            }
            ui.separator();
            ui.checkbox(&mut self.show_hints, "Show hints");
        });
        ui.separator();
    }

    /// The caption over the dealer's cards: the up card's value while you play, then the
    /// total.
    fn dealer_caption(&self) -> String {
        let dealer = self.table.dealer();
        if self.table.phase() == Phase::Playing {
            let shown = dealer
                .first()
                .map(|card| hand_value(&[*card]).0)
                .unwrap_or_default();
            format!("Dealer shows {shown}")
        } else {
            format!("Dealer: {}", total_label(dealer))
        }
    }

    /// Nodes for screen readers: the dealer's cards (keeping the hole card hidden) and each
    /// of your hands with its total, bet and result.
    fn label_table(&self, ui: &Ui, layout: &TableLayout) {
        let phase = self.table.phase();
        if phase == Phase::Betting {
            return;
        }
        let hidden = phase == Phase::Playing;
        let dealer = self.table.dealer();
        let dealer_rect = Rect::from_min_size(
            layout.dealer,
            vec2(layout.hand_width(dealer.len()), layout.card.y),
        );
        label_region(ui, dealer_rect, "dealer", || {
            let cards: Vec<String> = dealer
                .iter()
                .enumerate()
                .map(|(index, card)| {
                    if hidden && index == 1 {
                        "a face-down card".to_owned()
                    } else {
                        card.to_string()
                    }
                })
                .collect();
            let text = format!("{}: {}", self.dealer_caption(), cards.join(", "));
            WidgetInfo::labeled(Role::Label, true, text)
        });
        let hands = self.table.hands();
        for (index, hand) in hands.iter().enumerate() {
            let origin = layout.hand_origin(index, hands.len());
            let rect = Rect::from_min_size(
                origin,
                vec2(layout.hand_width(hand.cards().len()), layout.card.y),
            );
            label_region(ui, rect, ("hand", index), || {
                let cards: Vec<String> = hand.cards().iter().map(ToString::to_string).collect();
                let playing = if hidden && index == self.table.active() {
                    ", your turn"
                } else {
                    ""
                };
                let result = self
                    .table
                    .results()
                    .get(index)
                    .map_or(Cow::Borrowed(""), |&outcome| {
                        Cow::Owned(format!(", {}", outcome_label(outcome, hand.bet()).0))
                    });
                let text = format!(
                    "Hand {}: {}; total {}, bet {}{playing}{result}",
                    index + 1,
                    cards.join(", "),
                    total_label(hand.cards()),
                    hand.bet()
                );
                WidgetInfo::labeled(Role::Label, true, text)
            });
        }
    }

    fn paint(&self, ui: &Ui, layout: &TableLayout) {
        let painter = ui.painter();
        let text = ui.visuals().text_color();
        let font = FontId::proportional((layout.card.x * 0.18).max(13.0));
        let phase = self.table.phase();
        if phase == Phase::Betting {
            painter.text(
                ui.max_rect().center(),
                Align2::CENTER_CENTER,
                "Choose a bet and press Deal",
                font,
                text,
            );
            return;
        }

        let dealer = self.table.dealer();
        let hidden = phase == Phase::Playing;
        for (index, (rect, card)) in layout
            .fan(layout.dealer, dealer.len())
            .zip(dealer)
            .enumerate()
        {
            if hidden && index == 1 {
                paint_card_back(painter, rect);
            } else {
                paint_card_face(painter, rect, *card);
            }
        }
        let dealer_label = self.dealer_caption();
        painter.text(
            layout.dealer - vec2(0.0, 6.0),
            Align2::LEFT_BOTTOM,
            dealer_label,
            font.clone(),
            text,
        );

        let hands = self.table.hands();
        for (index, hand) in hands.iter().enumerate() {
            let origin = layout.hand_origin(index, hands.len());
            for (rect, card) in layout.fan(origin, hand.cards().len()).zip(hand.cards()) {
                paint_card_face(painter, rect, *card);
            }
            if hidden && index == self.table.active() && hands.len() > 1 {
                let outline = Rect::from_min_size(
                    origin,
                    vec2(layout.hand_width(hand.cards().len()), layout.card.y),
                )
                .expand(4.0);
                painter.rect_stroke(
                    outline,
                    6.0,
                    Stroke::new(2.0, HIGHLIGHT),
                    StrokeKind::Outside,
                );
            }
            let below = origin + vec2(0.0, layout.card.y + 6.0);
            let caption = format!("{}    Bet {}", total_label(hand.cards()), hand.bet());
            painter.text(below, Align2::LEFT_TOP, caption, font.clone(), text);
            if let Some(&outcome) = self.table.results().get(index) {
                paint_outcome(painter, origin, layout, outcome, hand.bet());
            }
        }
    }
}

/// A hand's total for display, such as "17" or "soft 17".
fn total_label(cards: &[Card]) -> String {
    match hand_value(cards) {
        (total, true) if total < 21 => format!("soft {total}"),
        (total, _) => total.to_string(),
    }
}

/// Write how a hand ended above it.
fn paint_outcome(
    painter: &Painter,
    origin: Pos2,
    layout: &TableLayout,
    outcome: Outcome,
    bet: u32,
) {
    let (label, color) = outcome_label(outcome, bet);
    painter.text(
        origin - vec2(0.0, 6.0),
        Align2::LEFT_BOTTOM,
        label,
        FontId::proportional((layout.card.x * 0.22).max(14.0)),
        color,
    );
}

impl Game for BlackjackGame {
    fn outcome(&self) -> Option<stats::Outcome> {
        (self.table.phase() == Phase::Settled).then(|| {
            // Each hand counts +1 for a win, -1 for a loss; the round goes by the total.
            let balance = self
                .table
                .results()
                .iter()
                .map(|result| match result {
                    Outcome::Blackjack | Outcome::Win => 1,
                    Outcome::Push => 0,
                    Outcome::Lose | Outcome::Bust => -1,
                })
                .sum();
            stats::Outcome::from_balance(balance)
        })
    }

    fn new_game(&mut self) {
        *self = Self {
            show_hints: self.show_hints,
            ..Self::new(random_seed())
        };
    }

    fn status(&self) -> Cow<'_, str> {
        let bank = self.table.bank();
        let detail: Cow<'_, str> = match self.table.phase() {
            Phase::Betting => Cow::Borrowed("Place your bet"),
            Phase::Playing => match (self.show_hints, self.table.hint()) {
                (true, Some(hint)) => Cow::Owned(format!("Basic strategy says: {hint:?}")),
                _ => Cow::Borrowed("Hit, Stand, Double or Split"),
            },
            Phase::Settled if self.table.is_broke() => {
                Cow::Borrowed("Out of chips: press Reset bank to play on")
            }
            Phase::Settled => Cow::Borrowed("Round over: deal again"),
        };
        let change = i64::from(bank) - i64::from(STARTING_BANK);
        Cow::Owned(format!("Bank: ${bank} ({change:+})    {detail}"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area);
        self.paint(ui, &layout);
        self.label_table(ui, &layout);
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(game: BlackjackGame) -> Harness<'static, BlackjackGame> {
        Harness::builder()
            .with_size([900.0, 600.0])
            .build_ui_state(|ui, game: &mut BlackjackGame| game.ui(ui), game)
    }

    #[test]
    fn dealing_takes_the_bet() {
        let mut harness = harness(BlackjackGame::new(3));
        harness.run();

        harness.get_by_label("Deal").click();
        harness.run();

        let table = &harness.state().table;
        assert_ne!(table.phase(), Phase::Betting);
        assert_eq!(table.hands()[0].bet(), DEFAULT_BET);
    }

    #[test]
    fn standing_settles_the_round() {
        // Find a seed whose first round needs playing (no natural on either side).
        let seed = (0..100)
            .find(|&seed| {
                let mut table = Blackjack::new(seed);
                table.deal(DEFAULT_BET).is_ok() && table.phase() == Phase::Playing
            })
            .expect("some deal has no natural");
        let mut game = BlackjackGame::new(seed);
        game.table.deal(DEFAULT_BET).expect("deal");
        let mut harness = harness(game);
        harness.run();

        harness.get_by_label("Stand").click();
        harness.run();

        assert_eq!(harness.state().table.phase(), Phase::Settled);
        assert_eq!(harness.state().table.results().len(), 1);
    }

    #[test]
    fn hints_mark_the_suggested_button() {
        let seed = (0..100)
            .find(|&seed| {
                let mut table = Blackjack::new(seed);
                table.deal(DEFAULT_BET).is_ok() && table.hint() == Some(Move::Hit)
            })
            .expect("some deal calls for a hit");
        let mut game = BlackjackGame::new(seed);
        game.table.deal(DEFAULT_BET).expect("deal");
        game.show_hints = true;
        let mut harness = harness(game);
        harness.run();

        harness.get_by_label("Hit (suggested)").click();
        harness.run();

        assert!(harness.state().table.hands()[0].cards().len() >= 3);
    }

    #[test]
    fn layout_centers_split_hands_inside_the_strip() {
        let layout = TableLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)));

        for count in 1..=4 {
            for index in 0..count {
                let origin = layout.hand_origin(index, count);
                assert!(origin.x >= 0.0 && origin.x + layout.hand_width(4) <= 900.0 + 0.01);
            }
        }
    }

    #[test]
    fn outcome_labels_show_the_net_chips() {
        assert_eq!(outcome_label(Outcome::Blackjack, 100).0, "Blackjack! +150");
        assert_eq!(outcome_label(Outcome::Push, 100).0, "Push +0");
        assert_eq!(outcome_label(Outcome::Bust, 40).0, "Bust -40");
    }
}
