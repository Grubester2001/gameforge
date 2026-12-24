//! Go Fish table: computer seats across the top, the stock and a running commentary in the
//! middle, and your hand along the bottom.

use std::borrow::Cow;

use eframe::egui::{
    Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use gameforge_core::cards::Rank;
use gameforge_core::go_fish::{Event, GoFish, MAX_PLAYERS, MIN_PLAYERS};
use gameforge_core::random_seed;

use crate::card_painter::{card_size, paint_card_back, paint_card_face, paint_empty_slot};
use crate::game::Game;
use crate::games::Pacer;

/// Widest a card may be drawn, in points.
const MAX_CARD_WIDTH: f32 = 100.0;
/// Seconds between computer asks, so you can read what happened.
const COMPUTER_DELAY: f64 = 1.2;
/// Lines of commentary shown in the middle of the table.
const LOG_LINES: usize = 7;
/// How far a selected card rises out of the hand, as a fraction of card height.
const LIFT: f32 = 0.15;
const HIGHLIGHT: Color32 = Color32::from_rgb(240, 196, 64);
const PLAYER_COUNTS: [usize; MAX_PLAYERS - MIN_PLAYERS + 1] = [2, 3, 4];

/// The name of `seat` for the commentary: "You" or "Computer 1" to "Computer 3".
fn seat_name(seat: usize) -> Cow<'static, str> {
    if seat == 0 {
        Cow::Borrowed("You")
    } else {
        Cow::Owned(format!("Computer {seat}"))
    }
}

/// One line of commentary for `event`, hiding cards that only their owner may see.
fn describe(event: &Event) -> String {
    match *event {
        Event::Asked {
            asker,
            target,
            rank,
            received,
        } => {
            let target = if target == 0 {
                Cow::Borrowed("you")
            } else {
                seat_name(target)
            };
            let answer = match received {
                0 => Cow::Borrowed("Go fish!"),
                1 => Cow::Borrowed("got 1"),
                count => Cow::Owned(format!("got {count}")),
            };
            format!(
                "{} asked {target} for {}: {answer}",
                seat_name(asker),
                rank.plural()
            )
        }
        Event::Fished {
            player,
            card,
            lucky,
        } => match (card, lucky) {
            (None, _) => format!("{} found the pond empty", seat_name(player)),
            (Some(card), true) => format!("{} fished the {card} and goes again", seat_name(player)),
            (Some(card), false) if player == 0 => format!("You drew the {card}"),
            (Some(_), false) => format!("{} drew a card", seat_name(player)),
        },
        Event::Book { player, rank } => {
            format!("{} made a book of {}", seat_name(player), rank.plural())
        }
        Event::Refilled { player } => {
            format!("{} ran out of cards and drew one", seat_name(player))
        }
    }
}

/// Screen positions of the table, computed fresh each frame from the available area.
#[derive(Debug, Clone, PartialEq)]
struct TableLayout {
    card: Vec2,
    /// One panel per computer seat, seat 1 first.
    seats: Vec<Rect>,
    stock: Rect,
    log: Rect,
    /// Where your hand is fanned, along the bottom.
    hand: Rect,
}

impl TableLayout {
    fn new(area: Rect, players: usize) -> Self {
        let card = card_size(
            (area.height() * 0.24 / card_size(1.0).y)
                .min(area.width() / 9.0)
                .min(MAX_CARD_WIDTH),
        );
        let margin = card.x * 0.2;
        let seat_height = card.y * 0.7 + 40.0;
        let computers = players.saturating_sub(1).max(1);
        #[allow(clippy::cast_precision_loss)] // at most 3 computer seats
        let seat_width = area.width() / computers as f32;
        let seats = (0..computers)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let left = area.left() + index as f32 * seat_width;
                Rect::from_min_size(pos2(left, area.top()), vec2(seat_width, seat_height))
                    .shrink(margin / 2.0)
            })
            .collect();
        let hand_top = area.bottom() - card.y * (1.0 + LIFT) - 24.0;
        let middle_top = area.top() + seat_height + margin;
        let stock = Rect::from_min_size(pos2(area.left() + margin, middle_top), card);
        let log = Rect::from_min_max(
            pos2(stock.right() + card.x * 0.6, middle_top),
            pos2(area.right() - margin, hand_top - margin),
        );
        Self {
            card,
            seats,
            stock,
            log,
            hand: Rect::from_min_max(
                pos2(area.left() + margin, hand_top),
                pos2(area.right() - margin, area.bottom()),
            ),
        }
    }

    /// Rectangles of the cards in a hand of `count`, left to right, at rest.
    fn hand_cards(&self, count: usize) -> Vec<Rect> {
        let room = self.hand.width() - self.card.x;
        #[allow(clippy::cast_precision_loss)] // a hand holds at most 52 cards
        let step = (self.card.x * 0.6).min(room / count.saturating_sub(1).max(1) as f32);
        let top = self.hand.top() + self.card.y * LIFT;
        (0..count)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let left = self.hand.left() + index as f32 * step;
                Rect::from_min_size(pos2(left, top), self.card)
            })
            .collect()
    }

    /// The computer seat whose panel contains `pos`.
    fn seat_at(&self, pos: Pos2) -> Option<usize> {
        self.seats
            .iter()
            .position(|rect| rect.contains(pos))
            .map(|index| index + 1)
    }
}

/// The Go Fish game as hosted by the launcher.
#[derive(Debug)]
pub struct GoFishGame {
    game: GoFish,
    /// The rank you picked from your hand, waiting for you to pick whom to ask.
    selected: Option<Rank>,
    pacer: Pacer,
    layout: Option<TableLayout>,
}

impl GoFishGame {
    /// Deal a game for `players` seats (you plus computers), clamped to 2 to 4.
    #[must_use]
    pub fn new(seed: u64, players: usize) -> Self {
        let players = players.clamp(MIN_PLAYERS, MAX_PLAYERS);
        Self {
            // The count was just clamped into range, so dealing cannot fail.
            game: GoFish::new(seed, players).expect("player count is within range"),
            selected: None,
            pacer: Pacer::default(),
            layout: None,
        }
    }

    fn your_turn(&self) -> bool {
        self.game.current() == 0 && !self.game.is_over()
    }

    /// Ask `target` for the selected rank, if both are valid.
    fn ask(&mut self, target: usize) {
        if let Some(rank) = self.selected
            && self.your_turn()
            && self.game.ask(target, rank).is_ok()
        {
            // Keep the rank selected if you still hold it and kept the turn.
            let still_held = self.game.hand(0).iter().any(|card| card.rank() == rank);
            self.selected = (still_held && self.your_turn()).then_some(rank);
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for players in PLAYER_COUNTS {
                let selected = self.game.players() == players;
                if ui
                    .selectable_label(selected, format!("{players} players"))
                    .clicked()
                    && !selected
                {
                    *self = Self::new(random_seed(), players);
                }
            }
        });
        ui.separator();
    }

    fn handle_click(&mut self, layout: &TableLayout, pos: Pos2) {
        if !self.your_turn() {
            return;
        }
        if let Some(index) = layout
            .hand_cards(self.game.hand(0).len())
            .iter()
            .rposition(|rect| rect.contains(pos))
        {
            self.selected = Some(self.game.hand(0)[index].rank());
            // With a single opponent there is nobody else to choose, so ask at once.
            if self.game.players() == 2 {
                self.ask(1);
            }
        } else if let Some(seat) = layout.seat_at(pos) {
            self.ask(seat);
        }
    }

    fn run_computers(&mut self, ui: &Ui) {
        if self.game.current() == 0 || self.game.is_over() {
            return;
        }
        if self.pacer.ready(ui, COMPUTER_DELAY)
            && let Some((target, rank)) = self.game.computer_choice()
        {
            // The computer only makes legal asks; a refusal would leave its turn to retry.
            let _ = self.game.ask(target, rank);
        }
    }

    fn paint(&self, ui: &Ui, layout: &TableLayout) {
        let painter = ui.painter();
        let text = ui.visuals().text_color();
        let font = FontId::proportional((layout.card.x * 0.17).max(13.0));

        for (index, rect) in layout.seats.iter().enumerate() {
            self.paint_seat(ui, layout, index + 1, *rect);
        }

        if self.game.stock_len() == 0 {
            paint_empty_slot(painter, layout.stock, ui.visuals().weak_text_color());
        } else {
            paint_card_back(painter, layout.stock);
        }
        painter.text(
            layout.stock.center_bottom() + vec2(0.0, 4.0),
            Align2::CENTER_TOP,
            format!("Pond: {}", self.game.stock_len()),
            font.clone(),
            text,
        );

        let events = self.game.events();
        let line_height = font.size * 1.35;
        for (line, event) in events.iter().rev().take(LOG_LINES).enumerate() {
            #[allow(clippy::cast_precision_loss)] // at most LOG_LINES lines
            let pos = layout.log.left_top() + vec2(0.0, line as f32 * line_height);
            // The newest line is brightest; older ones fade.
            let color = if line == 0 {
                text
            } else {
                ui.visuals().weak_text_color()
            };
            painter.text(pos, Align2::LEFT_TOP, describe(event), font.clone(), color);
        }

        let hand = self.game.hand(0);
        for (rect, card) in layout.hand_cards(hand.len()).iter().zip(hand) {
            let lifted = self.selected == Some(card.rank());
            let rect = if lifted {
                rect.translate(vec2(0.0, -layout.card.y * LIFT))
            } else {
                *rect
            };
            paint_card_face(painter, rect, *card);
        }

        let books: Vec<&str> = self.game.books(0).iter().map(|rank| rank.label()).collect();
        painter.text(
            layout.hand.left_bottom(),
            Align2::LEFT_BOTTOM,
            format!("Your books: {} {}", books.len(), books.join(" ")),
            font,
            text,
        );
    }

    /// Paint a computer seat: its name, its cards face down and its books.
    fn paint_seat(&self, ui: &Ui, layout: &TableLayout, seat: usize, rect: Rect) {
        let painter = ui.painter();
        let font = FontId::proportional((layout.card.x * 0.17).max(13.0));
        let text = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        let active = self.game.current() == seat && !self.game.is_over();
        let can_pick = self.your_turn() && self.selected.is_some() && self.game.can_ask(seat);
        let border = if active || can_pick { HIGHLIGHT } else { weak };
        painter.rect_stroke(rect, 6.0, Stroke::new(1.5, border), StrokeKind::Inside);

        let books: Vec<&str> = self
            .game
            .books(seat)
            .iter()
            .map(|rank| rank.label())
            .collect();
        let title = format!(
            "{}    Books: {} {}",
            seat_name(seat),
            books.len(),
            books.join(" ")
        );
        painter.text(
            rect.left_top() + vec2(8.0, 6.0),
            Align2::LEFT_TOP,
            title,
            font,
            text,
        );

        let small = layout.card * 0.6;
        let count = self.game.hand(seat).len();
        let room = rect.width() - small.x - 16.0;
        #[allow(clippy::cast_precision_loss)] // at most 52 cards
        let step = (small.x * 0.3).min(room / count.saturating_sub(1).max(1) as f32);
        for index in 0..count {
            #[allow(clippy::cast_precision_loss)]
            let min = rect.left_bottom() + vec2(8.0 + index as f32 * step, -small.y - 6.0);
            paint_card_back(painter, Rect::from_min_size(min, small));
        }
    }
}

impl Game for GoFishGame {
    fn new_game(&mut self) {
        *self = Self::new(random_seed(), self.game.players());
    }

    fn status(&self) -> Cow<'_, str> {
        if self.game.is_over() {
            let leaders = self.game.leaders();
            let books = leaders
                .first()
                .map_or(0, |&seat| self.game.books(seat).len());
            return Cow::Owned(match leaders.as_slice() {
                [0] => format!("You win with {books} books!"),
                [winner] => format!("{} wins with {books} books", seat_name(*winner)),
                _ => format!("A tie at {books} books"),
            });
        }
        match (self.game.current(), self.selected) {
            (0, None) => Cow::Borrowed("Your turn: click a card to choose the rank to ask for"),
            (0, Some(rank)) => Cow::Owned(format!(
                "Your turn: click a computer to ask for {}",
                rank.plural()
            )),
            (seat, _) => Cow::Owned(format!("{} is thinking...", seat_name(seat))),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = TableLayout::new(area, self.game.players());
        let response = ui.allocate_rect(area, Sense::click());
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.handle_click(&layout, pos);
        }
        self.run_computers(ui);
        self.paint(ui, &layout);
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use gameforge_core::cards::{Card, Suit};

    use super::*;

    fn harness(game: GoFishGame) -> Harness<'static, GoFishGame> {
        Harness::builder()
            .with_size([900.0, 650.0])
            .build_ui_state(|ui, game: &mut GoFishGame| game.ui(ui), game)
    }

    fn click(harness: &mut Harness<'_, GoFishGame>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    fn layout(harness: &Harness<'_, GoFishGame>) -> TableLayout {
        harness.state().layout.clone().expect("laid out")
    }

    #[test]
    fn layout_keeps_seats_stock_log_and_hand_apart() {
        let layout = TableLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)), 4);

        assert_eq!(layout.seats.len(), 3);
        assert!(layout.stock.top() > layout.seats[0].bottom());
        assert!(layout.log.left() > layout.stock.right());
        assert!(layout.hand.top() > layout.stock.bottom());
        let cards = layout.hand_cards(20);
        assert!(
            cards
                .last()
                .is_some_and(|rect| rect.right() <= layout.hand.right() + 0.01)
        );
    }

    #[test]
    fn with_one_opponent_clicking_a_card_asks_for_its_rank() {
        let mut harness = harness(GoFishGame::new(1, 2));
        harness.step();
        let first = layout(&harness).hand_cards(7)[0].center();

        click(&mut harness, first);

        let events = harness.state().game.events();
        assert!(matches!(
            events
                .iter()
                .find(|event| matches!(event, Event::Asked { .. })),
            Some(Event::Asked {
                asker: 0,
                target: 1,
                ..
            })
        ));
    }

    #[test]
    fn with_more_players_you_pick_a_card_then_a_seat() {
        let mut harness = harness(GoFishGame::new(2, 3));
        harness.step();
        let table = layout(&harness);

        click(&mut harness, table.hand_cards(7)[0].center());
        assert!(harness.state().selected.is_some());
        let asked_before = harness.state().game.events().len();
        click(&mut harness, table.seats[1].center());

        assert!(harness.state().game.events().len() > asked_before);
        assert!(matches!(
            harness
                .state()
                .game
                .events()
                .iter()
                .find(|event| matches!(event, Event::Asked { .. })),
            Some(Event::Asked { target: 2, .. })
        ));
    }

    #[test]
    fn computers_take_their_turns_on_their_own() {
        let mut game = GoFishGame::new(3, 2);
        // Hand the turn to the computer by making a refused ask on your behalf.
        while game.game.current() == 0 && !game.game.is_over() {
            let rank = game.game.hand(0)[0].rank();
            game.game.ask(1, rank).expect("ask");
        }
        let before = game.game.events().len();
        let mut harness = harness(game);

        for _ in 0..4 {
            harness.step();
            std::thread::sleep(Duration::from_millis(400));
        }

        assert!(harness.state().game.events().len() > before);
    }

    #[test]
    fn choosing_a_player_count_deals_a_new_game() {
        let mut harness = harness(GoFishGame::new(1, 2));
        harness.step();

        harness.get_by_label("4 players").click();
        harness.step();

        assert_eq!(harness.state().game.players(), 4);
    }

    #[test]
    fn commentary_hides_computer_draws_but_shows_yours() {
        let card = Card::new(Rank::Nine, Suit::Clubs);
        let mine = Event::Fished {
            player: 0,
            card: Some(card),
            lucky: false,
        };
        let theirs = Event::Fished {
            player: 2,
            card: Some(card),
            lucky: false,
        };

        assert_eq!(describe(&mine), "You drew the 9 of clubs");
        assert_eq!(describe(&theirs), "Computer 2 drew a card");
    }
}
