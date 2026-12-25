//! Shared pieces of the solitaire tables: the column grid, fanned columns and dragging cards.

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Response, Ui, Vec2, pos2, vec2};
use gameforge_core::cards::{Card, Column};
use serde::{Deserialize, Serialize};

use crate::card_painter::{card_size, paint_card_back, paint_card_face, paint_empty_slot};

/// Widest a card may be drawn, in points, however large the window.
const MAX_CARD_WIDTH: f32 = 110.0;
/// Fraction of each column's width taken by the card; the rest is the gap.
const CARD_WIDTH_SHARE: f32 = 0.86;
/// Vertical offset between stacked cards, as a fraction of card height.
const FACE_DOWN_STEP: f32 = 0.12;
const FACE_UP_STEP: f32 = 0.28;
/// The tightest face-up cards may squeeze, as a fraction of card height.
const MIN_FACE_UP_STEP: f32 = 0.1;
/// Seconds between cards during auto-complete, so the player can follow it.
pub const AUTO_COMPLETE_INTERVAL: f64 = 0.06;

/// Equal-width columns across a table, with one card per column and a gap between them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TableGrid {
    /// Size of one card.
    pub card: Vec2,
    /// Space between neighboring cards, also used as the margin.
    pub gap: f32,
    /// Top of the first row of piles.
    pub top_row: f32,
    /// Top of the second row, where the tableau columns start.
    pub tableau_top: f32,
    left: f32,
    column_width: f32,
}

impl TableGrid {
    /// Split `area` into `columns` equal columns.
    ///
    /// # Arguments
    ///
    /// * `area` - The table's screen rectangle.
    /// * `columns` - Number of card columns, at least 1.
    #[must_use]
    pub fn new(area: Rect, columns: usize) -> Self {
        #[allow(clippy::cast_precision_loss)] // a table has at most a few dozen columns
        let column_width = area.width() / columns.max(1) as f32;
        let card = card_size((column_width * CARD_WIDTH_SHARE).min(MAX_CARD_WIDTH));
        let gap = column_width - card.x;
        let top_row = area.top() + gap / 2.0;
        Self {
            card,
            gap,
            top_row,
            tableau_top: top_row + card.y + gap,
            left: area.left(),
            column_width,
        }
    }

    /// The card-sized rectangle in `column` whose top edge is at `top`.
    #[must_use]
    pub fn slot(&self, column: usize, top: f32) -> Rect {
        #[allow(clippy::cast_precision_loss)] // column is a small index
        let left = self.left + self.gap / 2.0 + column as f32 * self.column_width;
        Rect::from_min_size(pos2(left, top), self.card)
    }
}

/// Rectangles of every card in a fanned column, bottom card first.
///
/// Face-up cards squeeze closer together when a long column would run past `bottom`.
///
/// # Arguments
///
/// * `base` - Where the bottom card sits.
/// * `count` - Number of cards in the column.
/// * `face_down` - How many of them, from the bottom, are face down.
/// * `bottom` - The lowest screen coordinate the column may reach.
#[must_use]
pub fn fan_column(base: Rect, count: usize, face_down: usize, bottom: f32) -> Vec<Rect> {
    let card = base.size();
    let down_step = card.y * FACE_DOWN_STEP;
    let face_up = count.saturating_sub(face_down);
    let mut up_step = card.y * FACE_UP_STEP;
    if face_up > 1 {
        #[allow(clippy::cast_precision_loss)] // at most a few hundred cards
        let fitted =
            (bottom - base.top() - card.y - face_down as f32 * down_step) / (face_up - 1) as f32;
        up_step = up_step.min(fitted.max(card.y * MIN_FACE_UP_STEP));
    }
    let mut y = base.top();
    (0..count)
        .map(|position| {
            let rect = Rect::from_min_size(pos2(base.left(), y), card);
            y += if position < face_down {
                down_step
            } else {
                up_step
            };
            rect
        })
        .collect()
}

/// Keyboard spots for a fanned column: the middle of the visible strip of each face-up card,
/// and the middle of the last card.
///
/// # Arguments
///
/// * `rects` - The column's card rectangles, bottom card first, from [`fan_column`].
/// * `face_down` - How many of them are face down; those cannot be picked up.
pub fn column_spots(rects: &[Rect], face_down: usize) -> impl Iterator<Item = Pos2> + '_ {
    rects
        .iter()
        .enumerate()
        .skip(face_down)
        .map(|(index, rect)| match rects.get(index + 1) {
            Some(next) => pos2(rect.center().x, f32::midpoint(rect.top(), next.top())),
            None => rect.center(),
        })
}

/// Paint a solitaire column: an empty outline when it has no cards, else its cards face down
/// or face up, leaving out the cards from `lifted_from` up while they are being dragged.
///
/// # Arguments
///
/// * `ui` - Where to draw; its visuals color the empty outline.
/// * `base` - Where the bottom card sits, outlined when the column is empty.
/// * `rects` - Each card's rectangle, from [`fan_column`].
/// * `column` - The cards to paint.
/// * `lifted_from` - Index of the first dragged card, or the column length when none is.
pub fn paint_column(ui: &Ui, base: Rect, rects: &[Rect], column: &Column, lifted_from: usize) {
    let painter = ui.painter();
    if column.cards().is_empty() {
        paint_empty_slot(painter, base, ui.visuals().weak_text_color());
    }
    let shown = rects.iter().zip(column.cards()).take(lifted_from);
    for (position, (rect, card)) in shown.enumerate() {
        if position < column.face_down() {
            paint_card_back(painter, *rect);
        } else {
            paint_card_face(painter, *rect, *card);
        }
    }
}

/// Write "Solved!" across the middle of `area`, sized to the cards.
pub fn paint_solved(painter: &Painter, area: Rect, card: Vec2) {
    painter.text(
        area.center(),
        Align2::CENTER_CENTER,
        "Solved!",
        FontId::proportional(card.x * 0.6),
        Color32::from_rgb(240, 196, 64),
    );
}

/// Cards being dragged: where they came from and where the pointer grabbed them.
///
/// `S` is the game's own description of a pile position, such as a column and an index.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Drag<S> {
    /// Where the dragged cards came from.
    pub source: S,
    grab_offset: Vec2,
}

impl<S: Copy> Drag<S> {
    /// Start a drag if one began on this frame. Callers keep a drag already in progress with
    /// `Drag::begin(...).or(current)`.
    ///
    /// By the time egui reports a drag the pointer has moved, so the cards are picked up where
    /// the button first went down.
    ///
    /// # Arguments
    ///
    /// * `response` - The table's response for this frame.
    /// * `pick` - Finds the source under a point and the top-left corner of its bottom card.
    ///
    /// # Returns
    ///
    /// The new drag, or `None` if no drag started or nothing can be picked up there.
    pub fn begin(
        response: &Response,
        pick: impl FnOnce(Pos2) -> Option<(S, Pos2)>,
    ) -> Option<Self> {
        if !response.drag_started() {
            return None;
        }
        let pressed_at = response.ctx.input(|input| input.pointer.press_origin())?;
        let (source, origin) = pick(pressed_at)?;
        Some(Self {
            source,
            grab_offset: pressed_at - origin,
        })
    }

    /// The center of the dragged bottom card when the pointer is at `pointer`, which is where
    /// a drop lands.
    #[must_use]
    pub fn drop_point(&self, pointer: Pos2, card: Vec2) -> Pos2 {
        pointer - self.grab_offset + card / 2.0
    }

    /// Paint `cards` (bottom first) fanned under the `cursor`, above everything else.
    pub fn paint(&self, painter: &Painter, cursor: Pos2, cards: &[Card], card: Vec2) {
        let origin = cursor - self.grab_offset;
        let step = card.y * FACE_UP_STEP;
        for (position, face) in cards.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)] // a run holds at most 13 cards
            let offset = vec2(0.0, position as f32 * step);
            paint_card_face(painter, Rect::from_min_size(origin + offset, card), *face);
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Pos2;

    use super::*;

    #[test]
    fn grid_slots_sit_side_by_side_inside_the_area() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));

        let grid = TableGrid::new(area, 8);

        assert!(area.contains_rect(grid.slot(7, grid.tableau_top)));
        assert!(
            !grid
                .slot(0, grid.top_row)
                .intersects(grid.slot(1, grid.top_row))
        );
        assert!(grid.tableau_top > grid.slot(0, grid.top_row).bottom());
        assert!(grid.card.x <= MAX_CARD_WIDTH);
    }

    #[test]
    fn long_columns_squeeze_above_the_bottom() {
        let base = Rect::from_min_size(Pos2::ZERO, card_size(60.0));

        let rects = fan_column(base, 20, 5, 400.0);

        assert_eq!(rects.len(), 20);
        assert!(rects.iter().all(|rect| rect.bottom() <= 400.0 + 0.01));
        assert!(rects[1].top() - rects[0].top() < rects[6].top() - rects[5].top() + 0.01);
    }

    #[test]
    fn drop_point_is_the_center_of_the_grabbed_card() {
        let drag = Drag {
            source: (),
            grab_offset: vec2(10.0, 5.0),
        };

        let point = drag.drop_point(pos2(110.0, 105.0), vec2(60.0, 80.0));

        assert_eq!(point, pos2(130.0, 140.0));
    }
}
