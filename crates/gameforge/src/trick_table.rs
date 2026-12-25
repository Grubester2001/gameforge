//! The four-seat table shared by the trick-taking games (Hearts, Spades and Euchre): the
//! computers to your left, across and right, the trick in the middle, and your hand along
//! the bottom.

use std::borrow::Cow;

use eframe::egui::{Align2, FontId, Pos2, Rect, Role, Ui, Vec2, WidgetInfo, pos2, vec2};
use gameforge_core::tricks::{PLAYERS, Play};
use serde::{Deserialize, Serialize};

use crate::card_painter::{card_size, paint_card_face};
use crate::keyboard::label_region;
use crate::seat_table::{hand_height, seat_panel_height};

/// Widest a card may be drawn, in points.
const MAX_CARD_WIDTH: f32 = 100.0;
/// Seconds between computer actions, so you can follow the trick.
pub const COMPUTER_DELAY: f64 = 0.7;
/// Seconds a finished trick stays on the table before the next lead.
pub const TRICK_PAUSE: f64 = 1.4;

/// Screen positions of the table, computed fresh each frame from the available area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TrickLayout {
    /// Size of one card.
    pub card: Vec2,
    /// Panels for seats 1 (left), 2 (across) and 3 (right).
    pub seats: [Rect; PLAYERS - 1],
    /// The center of the trick.
    pub center: Pos2,
    /// Your hand's strip.
    pub hand: Rect,
}

impl TrickLayout {
    /// Lay the table out in `area`.
    #[must_use]
    pub fn new(area: Rect) -> Self {
        let card = card_size(
            (area.height() * 0.2 / card_size(1.0).y)
                .min(area.width() / 10.0)
                .min(MAX_CARD_WIDTH),
        );
        let margin = card.x * 0.2;
        let panel = vec2(area.width() * 0.26, seat_panel_height(card));
        let hand_top = area.bottom() - hand_height(card);
        let top = Rect::from_center_size(
            pos2(area.center().x, area.top() + margin + panel.y / 2.0),
            panel,
        );
        let middle = f32::midpoint(top.bottom(), hand_top);
        let left = Rect::from_min_size(pos2(area.left() + margin, middle - panel.y / 2.0), panel);
        let right = Rect::from_min_size(
            pos2(area.right() - margin - panel.x, middle - panel.y / 2.0),
            panel,
        );
        Self {
            card,
            seats: [left, top, right],
            center: pos2(area.center().x, middle),
            hand: Rect::from_min_max(
                pos2(area.left() + margin, hand_top),
                pos2(area.right() - margin, area.bottom()),
            ),
        }
    }

    /// Where the card `seat` plays to the trick lies: below, left of, above or right of the
    /// center, toward the player.
    #[must_use]
    pub fn trick_card(&self, seat: usize) -> Rect {
        let shift = match seat {
            0 => vec2(0.0, self.card.y * 0.45),
            1 => vec2(-self.card.x * 0.75, 0.0),
            2 => vec2(0.0, -self.card.y * 0.45),
            _ => vec2(self.card.x * 0.75, 0.0),
        };
        Rect::from_center_size(self.center + shift, self.card)
    }

    /// Paint the trick in progress, or, while the next lead is awaited, the finished one
    /// with a caption such as "Partner took the trick" under it.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `trick` - The cards played to the trick in progress.
    /// * `last` - The finished trick and its caption, if any.
    pub fn paint_trick(&self, ui: &Ui, trick: &[Play], last: Option<(&[Play], &str)>) {
        let (shown, caption) = match (trick, last) {
            ([], Some((cards, caption))) => (cards, Some(caption)),
            _ => (trick, None),
        };
        for &(seat, card) in shown {
            paint_card_face(ui.painter(), self.trick_card(seat), card);
        }
        if let Some(caption) = caption {
            ui.painter().text(
                self.trick_card(0).center_bottom() + vec2(0.0, 4.0),
                Align2::CENTER_TOP,
                caption,
                FontId::proportional((self.card.x * 0.17).max(13.0)),
                ui.visuals().text_color(),
            );
        }
    }

    /// Describe the trick in progress for screen readers.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where the node goes.
    /// * `trick` - The cards played so far.
    /// * `name` - The name of a seat, such as "You" or "Partner".
    pub fn label_trick(&self, ui: &Ui, trick: &[Play], name: impl Fn(usize) -> Cow<'static, str>) {
        let text = if trick.is_empty() {
            Cow::Borrowed("Trick: no cards yet")
        } else {
            let plays: Vec<String> = trick
                .iter()
                .map(|&(seat, card)| format!("{} played the {card}", name(seat)))
                .collect();
            Cow::Owned(format!("Trick: {}", plays.join(", ")))
        };
        let rect = Rect::from_center_size(self.center, self.card * 2.0);
        label_region(ui, rect, "trick", || {
            WidgetInfo::labeled(Role::Label, true, text.as_ref())
        });
    }
}

/// How long the next computer action waits: longer while a finished trick is on view.
///
/// # Arguments
///
/// * `trick` - The cards played to the trick in progress.
/// * `finished_shown` - Whether a finished trick is on the table.
#[must_use]
pub fn computer_delay(trick: &[Play], finished_shown: bool) -> f64 {
    if trick.is_empty() && finished_shown {
        TRICK_PAUSE
    } else {
        COMPUTER_DELAY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_keeps_seats_trick_and_hand_apart() {
        let layout = TrickLayout::new(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0)));

        let [left, top, right] = layout.seats;
        assert!(left.right() < layout.trick_card(1).left());
        assert!(right.left() > layout.trick_card(3).right());
        assert!(top.bottom() < layout.trick_card(2).top());
        assert!(layout.trick_card(0).bottom() < layout.hand.top());
    }

    #[test]
    fn a_finished_trick_stays_on_view_longer() {
        assert!(computer_delay(&[], true) > computer_delay(&[], false));
    }
}
