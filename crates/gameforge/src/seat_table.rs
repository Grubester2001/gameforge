//! Shared pieces of the card tables where you play against computer seats (Go Fish, Crazy
//! Eights and the like): the layout, the seat panels, the stock, the commentary and your hand.

use std::borrow::Cow;
use std::ops::RangeInclusive;

use eframe::egui::{
    Align2, Color32, FontId, Pos2, Rect, Role, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use gameforge_core::cards::Card;
use serde::{Deserialize, Serialize};

use crate::card_painter::{card_size, paint_card_back, paint_card_face, paint_empty_slot};
use crate::keyboard::label_region;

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

/// The name of `seat` at a table shared over the network: "You", "Player 2" for a person
/// on another computer, or "Computer 3".
///
/// # Arguments
///
/// * `seat` - The seat, 0 being the person at this screen.
/// * `people` - A bit for each seat a person plays (bit 0 for seat 0).
#[must_use]
pub fn player_name(seat: usize, people: u32) -> Cow<'static, str> {
    if seat != 0 && people & (1 << seat) != 0 {
        Cow::Owned(format!("Player {seat}"))
    } else {
        seat_name(seat)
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

/// What a seat panel shows of the seat's cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holding<'a> {
    /// This many cards, face down.
    FaceDown(usize),
    /// These cards, face up, as at a showdown.
    FaceUp(&'a [Card]),
}

/// A plain count means face-down cards, so `paint_seat(ui, 1, title, 5, false)` works.
impl From<usize> for Holding<'_> {
    fn from(count: usize) -> Self {
        Self::FaceDown(count)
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
        // The panel plus the margin it is shrunk by.
        let seat_height = seat_panel_height(card) + margin;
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
        let hand_top = area.bottom() - hand_height(card);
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

    /// Index of the card in a hand of `count` under `pos`; the rightmost card wins overlaps.
    #[must_use]
    pub fn hand_card_at(&self, count: usize, pos: Pos2) -> Option<usize> {
        hand_card_at(self.hand, self.card, count, pos)
    }

    /// Where your card at `index` in a hand of `count` is drawn; see [`hand_card_rect`].
    #[must_use]
    pub fn hand_card_rect(&self, count: usize, index: usize, raised: bool) -> Option<Rect> {
        hand_card_rect((self.hand, self.card), count, index, raised)
    }

    /// The computer seat whose panel contains `pos`.
    #[must_use]
    pub fn seat_at(&self, pos: Pos2) -> Option<usize> {
        self.seats
            .iter()
            .position(|rect| rect.contains(pos))
            .map(|index| index + 1)
    }

    /// Paint a computer seat's panel; see [`paint_seat_panel`].
    ///
    /// `cards` is a [`Holding`] or just a count of face-down cards. (`impl Into<...>` accepts
    /// any type that converts, a little like duck typing checked at compile time.)
    pub fn paint_seat<'a>(
        &self,
        ui: &Ui,
        seat: usize,
        title: &str,
        cards: impl Into<Holding<'a>>,
        highlighted: bool,
    ) {
        if let Some(&rect) = self.seats.get(seat.wrapping_sub(1)) {
            paint_seat_panel(ui, rect, self.card, title, (cards.into(), highlighted));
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

    /// Fan your `cards` along the bottom; see [`paint_hand`].
    pub fn paint_hand(
        &self,
        ui: &Ui,
        cards: &[Card],
        raised: impl Fn(Card) -> bool,
        caption: &str,
    ) {
        paint_hand(ui, (self.hand, self.card), cards, raised, caption);
    }
}

/// Rectangles of the cards in a hand of `count` fanned across `area`, left to right, not
/// raised. Cards overlap more as the hand grows, so it always fits.
#[must_use]
pub fn hand_cards(area: Rect, card: Vec2, count: usize) -> Vec<Rect> {
    let room = area.width() - card.x;
    #[allow(clippy::cast_precision_loss)] // a hand holds at most 52 cards
    let step = (card.x * 0.6).min(room / count.saturating_sub(1).max(1) as f32);
    let top = area.top() + card.y * LIFT;
    (0..count)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let left = area.left() + index as f32 * step;
            Rect::from_min_size(pos2(left, top), card)
        })
        .collect()
}

/// Where the card at `index` in a hand of `count` is drawn, lifted when `raised`, as
/// [`paint_hand`] draws it; `None` past the end of the hand.
///
/// # Arguments
///
/// * `(area, card)` - The hand's strip and the size of one card.
/// * `count` - Cards in the hand.
/// * `index` - Which card, from the left.
/// * `raised` - Whether the card stands out.
#[must_use]
pub fn hand_card_rect(
    (area, card): (Rect, Vec2),
    count: usize,
    index: usize,
    raised: bool,
) -> Option<Rect> {
    let rect = *hand_cards(area, card, count).get(index)?;
    Some(if raised {
        rect.translate(vec2(0.0, -card.y * LIFT))
    } else {
        rect
    })
}

/// Keyboard spots for a hand of `count` fanned across `area`: the middle of the visible strip
/// of each card, left to right, so each one is picked by [`hand_card_at`].
#[must_use]
pub fn hand_spots(area: Rect, card: Vec2, count: usize) -> Vec<Pos2> {
    let rects = hand_cards(area, card, count);
    rects
        .iter()
        .enumerate()
        .map(|(index, rect)| match rects.get(index + 1) {
            Some(next) => pos2(f32::midpoint(rect.left(), next.left()), rect.center().y),
            None => rect.center(),
        })
        .collect()
}

/// Index of the card under `pos` in a hand of `count` fanned across `area`; the rightmost
/// card wins overlaps, and a raised card answers above its resting place too.
#[must_use]
pub fn hand_card_at(area: Rect, card: Vec2, count: usize, pos: Pos2) -> Option<usize> {
    let lift = vec2(0.0, card.y * LIFT);
    hand_cards(area, card, count)
        .iter()
        .rposition(|rect| rect.contains(pos) || rect.translate(-lift).contains(pos))
}

/// Paint a computer seat's panel: a border, `title`, and the seat's cards.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `rect` - The panel.
/// * `card` - Size of a full card; the panel shows them smaller.
/// * `title` - Name and status, such as "Computer 2    Books: 1 Q".
/// * `(cards, highlighted)` - The seat's cards, and whether to draw the border in
///   [`HIGHLIGHT`] for the seat to play or to pick.
pub fn paint_seat_panel(
    ui: &Ui,
    rect: Rect,
    card: Vec2,
    title: &str,
    (cards, highlighted): (Holding<'_>, bool),
) {
    // Panels never overlap, so where one sits tells it apart for the screen reader.
    let salt = ("seat panel", rect.left().to_bits(), rect.top().to_bits());
    label_region(ui, rect, salt, || {
        let held = match cards {
            Holding::FaceDown(1) => Cow::Borrowed("1 card"),
            Holding::FaceDown(count) => Cow::Owned(format!("{count} cards")),
            Holding::FaceUp(faces) => {
                let names: Vec<String> = faces.iter().map(ToString::to_string).collect();
                Cow::Owned(names.join(", "))
            }
        };
        let turn = if highlighted { ", highlighted" } else { "" };
        WidgetInfo::labeled(Role::Label, true, format!("{title}: {held}{turn}"))
    });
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
        FontId::proportional(caption_size(card)),
        ui.visuals().text_color(),
    );
    let small = card * SEAT_CARD_SCALE;
    let room = rect.width() - small.x - SEAT_PADDING * 2.0;
    // Face-up cards spread wider so their corner labels can be read.
    let (count, spread) = match cards {
        Holding::FaceDown(count) => (count, 0.3),
        Holding::FaceUp(faces) => (faces.len(), 0.55),
    };
    #[allow(clippy::cast_precision_loss)] // at most 52 cards
    let step = (small.x * spread).min(room / count.saturating_sub(1).max(1) as f32);
    for index in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let min =
            rect.left_bottom() + vec2(SEAT_PADDING + index as f32 * step, -small.y - SEAT_PADDING);
        let slot = Rect::from_min_size(min, small);
        match cards {
            Holding::FaceDown(_) => paint_card_back(painter, slot),
            Holding::FaceUp(faces) => paint_card_face(painter, slot, faces[index]),
        }
    }
}

/// Height of a seat panel for cards of size `card`: the title line, the face-down cards and
/// the padding.
#[must_use]
pub fn seat_panel_height(card: Vec2) -> f32 {
    caption_size(card) * 1.4 + card.y * SEAT_CARD_SCALE + SEAT_PADDING * 3.0
}

/// Fan `cards` across a hand area, raising each card for which `raised` is true, and write
/// `caption` beneath them.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `(area, card)` - The hand's strip and the size of one card.
/// * `cards` - The cards, left to right.
/// * `raised` - Which cards stand out, such as the playable ones.
/// * `caption` - A line under the hand, such as the score.
pub fn paint_hand(
    ui: &Ui,
    (area, card): (Rect, Vec2),
    cards: &[Card],
    raised: impl Fn(Card) -> bool,
    caption: &str,
) {
    let painter = ui.painter();
    let lift = vec2(0.0, -card.y * LIFT);
    for (rect, &face) in hand_cards(area, card, cards.len()).iter().zip(cards) {
        let rect = if raised(face) {
            rect.translate(lift)
        } else {
            *rect
        };
        paint_card_face(painter, rect, face);
    }
    painter.text(
        area.left_bottom(),
        Align2::LEFT_BOTTOM,
        caption,
        FontId::proportional(caption_size(card)),
        ui.visuals().text_color(),
    );
}

/// Height of a hand strip for cards of size `card`: a raised card plus the caption.
#[must_use]
pub fn hand_height(card: Vec2) -> f32 {
    card.y * (1.0 + LIFT) + 24.0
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
        let cards = hand_cards(layout.hand, layout.card, 20);
        assert!(
            cards
                .last()
                .is_some_and(|rect| rect.right() <= layout.hand.right() + 0.01)
        );
    }

    #[test]
    fn hit_testing_finds_the_top_card_and_the_seat() {
        let layout = SeatLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)), 3);
        let cards = hand_cards(layout.hand, layout.card, 5);

        assert_eq!(layout.hand_card_at(5, cards[4].center()), Some(4));
        assert_eq!(
            layout.hand_card_at(5, cards[0].left_center() + vec2(2.0, 0.0)),
            Some(0)
        );
        assert_eq!(layout.seat_at(layout.seats[1].center()), Some(2));
        assert_eq!(layout.seat_at(layout.stock.center()), None);
    }

    #[test]
    fn hand_spots_pick_each_card_in_turn() {
        let layout = SeatLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0)), 3);

        let spots = hand_spots(layout.hand, layout.card, 13);

        for (index, &spot) in spots.iter().enumerate() {
            assert_eq!(layout.hand_card_at(13, spot), Some(index));
        }
    }

    #[test]
    fn seat_names() {
        assert_eq!(seat_name(0), "You");
        assert_eq!(seat_object(0), "you");
        assert_eq!(seat_name(3), "Computer 3");
        assert_eq!(seat_object(2), "Computer 2");
    }
}
