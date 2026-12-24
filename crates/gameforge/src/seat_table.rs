//! Shared pieces of the card tables where you play against computer seats (Go Fish, Crazy
//! Eights and the like): the layout, the seat panels, the stock, the commentary and your hand.

use std::borrow::Cow;
use std::ops::RangeInclusive;

use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use gameforge_core::cards::Card;

use crate::card_painter::{card_size, paint_card_back, paint_card_face, paint_empty_slot};

/// Widest a card may be drawn, in points.
const MAX_CARD_WIDTH: f32 = 100.0;
/// Lines of commentary shown in the middle of the table.
const LOG_LINES: usize = 7;
/// How far a raised card rises out of the hand, as a fraction of card height.
const LIFT: f32 = 0.15;
/// Size of the face-down cards in a seat panel, as a fraction of a full card.
const SEAT_CARD_SCALE: f32 = 0.6;
/// Space between a seat panel's border and its contents, in points.
const SEAT_PADDING: f32 = 8.0;
/// Border of the seat whose turn it is, or that you can click.
pub const HIGHLIGHT: Color32 = Color32::from_rgb(240, 196, 64);

/// Font size of captions and commentary for cards of size `card`.
fn caption_size(card: Vec2) -> f32 {
    (card.x * 0.17).max(13.0)
}

/// The name of `seat` in commentary: "You" or "Computer 1" upward.
#[must_use]
pub fn seat_name(seat: usize) -> Cow<'static, str> {
    if seat == 0 {
        Cow::Borrowed("You")
    } else {
        Cow::Owned(format!("Computer {seat}"))
    }
}

/// The name of `seat` as the object of a sentence: "you" or "Computer 1" upward.
#[must_use]
pub fn seat_object(seat: usize) -> Cow<'static, str> {
    if seat == 0 {
        Cow::Borrowed("you")
    } else {
        seat_name(seat)
    }
}

/// Selectable labels such as "3 players" for each count in `counts`.
///
/// # Returns
///
/// The count the player clicked, if it differs from `current`.
pub fn player_count_picker(
    ui: &mut Ui,
    current: usize,
    counts: RangeInclusive<usize>,
) -> Option<usize> {
    let mut chosen = None;
    for players in counts {
        let selected = current == players;
        if ui
            .selectable_label(selected, format!("{players} players"))
            .clicked()
            && !selected
        {
            chosen = Some(players);
        }
    }
    chosen
}

/// Screen positions of the table, computed fresh each frame from the available area.
///
/// Computer seats sit in a row across the top; the stock, a pile beside it and the
/// commentary fill the middle; your hand runs along the bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct SeatLayout {
    /// Size of one full card.
    pub card: Vec2,
    /// One panel per computer seat, seat 1 first.
    pub seats: Vec<Rect>,
    /// The face-down stock.
    pub stock: Rect,
    /// A face-up pile to the right of the stock, such as the discard pile.
    pub pile: Rect,
    /// Where the commentary is written.
    pub log: Rect,
    /// Where your hand is fanned.
    pub hand: Rect,
}

impl SeatLayout {
    /// Lay out a table for `players` seats (you plus computers) inside `area`.
    #[must_use]
    pub fn new(area: Rect, players: usize) -> Self {
        let card = card_size(
            (area.height() * 0.24 / card_size(1.0).y)
                .min(area.width() / 9.0)
                .min(MAX_CARD_WIDTH),
        );
        let margin = card.x * 0.2;
        // Room for the title line, the face-down cards, the panel padding and the margin.
        let seat_height =
            caption_size(card) * 1.4 + card.y * SEAT_CARD_SCALE + SEAT_PADDING * 3.0 + margin;
        let computers = players.saturating_sub(1).max(1);
        #[allow(clippy::cast_precision_loss)] // a table has a handful of seats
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
        let pile = stock.translate(vec2(card.x * 1.3, 0.0));
        Self {
            card,
            seats,
            stock,
            pile,
            log: Rect::from_min_max(
                pos2(pile.right() + card.x * 0.5, middle_top),
                pos2(area.right() - margin, hand_top - margin),
            ),
            hand: Rect::from_min_max(
                pos2(area.left() + margin, hand_top),
                pos2(area.right() - margin, area.bottom()),
            ),
        }
    }

    /// The font for captions and commentary, scaled to the cards.
    #[must_use]
    pub fn font(&self) -> FontId {
        FontId::proportional(caption_size(self.card))
    }

    /// Rectangles of the cards in a hand of `count`, left to right, not raised.
    #[must_use]
    pub fn hand_cards(&self, count: usize) -> Vec<Rect> {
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

    /// Index of the card in a hand of `count` under `pos`; the rightmost card wins overlaps.
    #[must_use]
    pub fn hand_card_at(&self, count: usize, pos: Pos2) -> Option<usize> {
        // Raised cards stick up above their resting place, so accept clicks there too.
        let lift = vec2(0.0, self.card.y * LIFT);
        self.hand_cards(count)
            .iter()
            .rposition(|rect| rect.contains(pos) || rect.translate(-lift).contains(pos))
    }

    /// The computer seat whose panel contains `pos`.
    #[must_use]
    pub fn seat_at(&self, pos: Pos2) -> Option<usize> {
        self.seats
            .iter()
            .position(|rect| rect.contains(pos))
            .map(|index| index + 1)
    }

    /// Paint a computer seat's panel: `title`, then `cards` face-down cards.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `seat` - The seat, 1 or more.
    /// * `title` - Name and status, such as "Computer 2    Books: 1 Q".
    /// * `cards` - How many cards the seat holds.
    /// * `highlighted` - Draw the border in [`HIGHLIGHT`], for the seat to play or to pick.
    pub fn paint_seat(&self, ui: &Ui, seat: usize, title: &str, cards: usize, highlighted: bool) {
        let Some(&rect) = self.seats.get(seat.wrapping_sub(1)) else {
            return;
        };
        let painter = ui.painter();
        let border = if highlighted {
            HIGHLIGHT
        } else {
            ui.visuals().weak_text_color()
        };
        painter.rect_stroke(rect, 6.0, Stroke::new(1.5, border), StrokeKind::Inside);
        painter.text(
            rect.left_top() + vec2(SEAT_PADDING, SEAT_PADDING),
            Align2::LEFT_TOP,
            title,
            self.font(),
            ui.visuals().text_color(),
        );
        let small = self.card * SEAT_CARD_SCALE;
        let room = rect.width() - small.x - SEAT_PADDING * 2.0;
        #[allow(clippy::cast_precision_loss)] // at most 52 cards
        let step = (small.x * 0.3).min(room / cards.saturating_sub(1).max(1) as f32);
        for index in 0..cards {
            #[allow(clippy::cast_precision_loss)]
            let min = rect.left_bottom()
                + vec2(SEAT_PADDING + index as f32 * step, -small.y - SEAT_PADDING);
            paint_card_back(painter, Rect::from_min_size(min, small));
        }
    }

    /// Paint the stock face down (or its empty outline) with `caption` beneath it.
    pub fn paint_stock(&self, ui: &Ui, cards: usize, caption: &str) {
        let painter = ui.painter();
        if cards == 0 {
            paint_empty_slot(painter, self.stock, ui.visuals().weak_text_color());
        } else {
            paint_card_back(painter, self.stock);
        }
        painter.text(
            self.stock.center_bottom() + vec2(0.0, 4.0),
            Align2::CENTER_TOP,
            caption,
            self.font(),
            ui.visuals().text_color(),
        );
    }

    /// Write the newest commentary `lines` (newest first); older lines fade.
    pub fn paint_log(&self, ui: &Ui, lines: impl Iterator<Item = String>) {
        let painter = ui.painter();
        let font = self.font();
        let line_height = font.size * 1.35;
        for (line, text) in lines.take(LOG_LINES).enumerate() {
            #[allow(clippy::cast_precision_loss)] // at most LOG_LINES lines
            let pos = self.log.left_top() + vec2(0.0, line as f32 * line_height);
            let color = if line == 0 {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            painter.text(pos, Align2::LEFT_TOP, text, font.clone(), color);
        }
    }

    /// Fan your `cards` along the bottom, raising each card for which `raised` is true, and
    /// write `caption` beneath them.
    pub fn paint_hand(
        &self,
        ui: &Ui,
        cards: &[Card],
        raised: impl Fn(Card) -> bool,
        caption: &str,
    ) {
        let painter = ui.painter();
        let lift = vec2(0.0, -self.card.y * LIFT);
        for (rect, &card) in self.hand_cards(cards.len()).iter().zip(cards) {
            let rect = if raised(card) {
                rect.translate(lift)
            } else {
                *rect
            };
            paint_card_face(painter, rect, card);
        }
        painter.text(
            self.hand.left_bottom(),
            Align2::LEFT_BOTTOM,
            caption,
            self.font(),
            ui.visuals().text_color(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_keeps_seats_stock_pile_log_and_hand_apart() {
        let layout = SeatLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)), 4);

        assert_eq!(layout.seats.len(), 3);
        let title_bottom = layout.seats[0].top() + SEAT_PADDING + layout.font().size * 1.4;
        let cards_top = layout.seats[0].bottom() - SEAT_PADDING - layout.card.y * SEAT_CARD_SCALE;
        assert!(title_bottom <= cards_top, "the title clears the cards");
        assert!(layout.stock.top() > layout.seats[0].bottom());
        assert!(layout.pile.left() > layout.stock.right());
        assert!(layout.log.left() > layout.pile.right());
        assert!(layout.hand.top() > layout.stock.bottom());
        let cards = layout.hand_cards(20);
        assert!(
            cards
                .last()
                .is_some_and(|rect| rect.right() <= layout.hand.right() + 0.01)
        );
    }

    #[test]
    fn hit_testing_finds_the_top_card_and_the_seat() {
        let layout = SeatLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)), 3);
        let cards = layout.hand_cards(5);

        assert_eq!(layout.hand_card_at(5, cards[4].center()), Some(4));
        assert_eq!(
            layout.hand_card_at(5, cards[0].left_center() + vec2(2.0, 0.0)),
            Some(0)
        );
        assert_eq!(layout.seat_at(layout.seats[1].center()), Some(2));
        assert_eq!(layout.seat_at(layout.stock.center()), None);
    }

    #[test]
    fn seat_names() {
        assert_eq!(seat_name(0), "You");
        assert_eq!(seat_object(0), "you");
        assert_eq!(seat_name(3), "Computer 3");
        assert_eq!(seat_object(2), "Computer 2");
    }
}
