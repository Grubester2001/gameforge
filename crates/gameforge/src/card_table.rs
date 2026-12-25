//! Shared pieces of the solitaire tables: the column grid, fanned columns and dragging cards.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Response, Ui, Vec2, pos2, vec2};
use gameforge_core::cards::{Card, Column};
use serde::{Deserialize, Serialize};

use crate::card_painter::{card_size, paint_card_back, paint_card_face, paint_empty_slot};
use crate::games::{Tween, animation_seconds};

/// Seconds a moved card takes to slide to its new place.
const SLIDE_SECONDS: f64 = 0.16;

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

/// What spot `index` stands for among the spots [`column_spots`] gives for `columns` one
/// after another, for screen readers: "Column 3: Queen of hearts, top card".
///
/// # Arguments
///
/// * `columns` - Each column's cards, bottom first, and how many of them are face down.
/// * `index` - The spot, counted from the first column's lowest face-up card.
///
/// # Returns
///
/// The description, or `None` when `index` is past the last spot.
pub fn column_spot_name<'a>(
    columns: impl IntoIterator<Item = (&'a [Card], usize)>,
    mut index: usize,
) -> Option<String> {
    for (number, (cards, face_down)) in columns.into_iter().enumerate() {
        let face_up = cards.len().saturating_sub(face_down);
        if index >= face_up {
            index -= face_up;
            continue;
        }
        let card = cards[face_down + index];
        let top = if index + 1 == face_up {
            ", top card"
        } else {
            ""
        };
        let below = if index == 0 && face_down > 0 {
            Cow::Owned(format!(", {face_down} face down beneath"))
        } else {
            Cow::Borrowed("")
        };
        return Some(format!("Column {}: {card}{top}{below}", number + 1));
    }
    None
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

    /// Where `count` dragged cards (bottom first) sit, fanned under the `cursor`.
    pub fn card_rects(&self, cursor: Pos2, count: usize, card: Vec2) -> impl Iterator<Item = Rect> {
        let origin = cursor - self.grab_offset;
        let step = card.y * FACE_UP_STEP;
        (0..count).map(move |position| {
            #[allow(clippy::cast_precision_loss)] // a run holds at most 13 cards
            let offset = vec2(0.0, position as f32 * step);
            Rect::from_min_size(origin + offset, card)
        })
    }

    /// Paint `cards` (bottom first) fanned under the `cursor`, above everything else.
    pub fn paint(&self, painter: &Painter, cursor: Pos2, cards: &[Card], card: Vec2) {
        for (rect, face) in self.card_rects(cursor, cards.len(), card).zip(cards) {
            paint_card_face(painter, rect, *face);
        }
    }
}

/// Face-up cards sliding from where they were last drawn to where they now belong, for
/// tables where no two cards are alike (Klondike and FreeCell; Spider's two decks repeat
/// cards, so it does without).
///
/// Each frame: [`Self::begin`], then [`Self::face`] for each face-up card (and
/// [`Self::hold`] for dragged ones), then [`Self::finish`], which draws the sliding cards
/// above the rest. Not saved with a game, being animation state.
#[derive(Debug, Default)]
pub struct CardSlides {
    /// Where each card was drawn last frame, or held while dragged.
    drawn: HashMap<Card, Rect>,
    /// Cards sliding: from where, to where, and the animation.
    moving: HashMap<Card, (Rect, Rect, Tween)>,
    /// Cards drawn this frame; any other card is forgotten, so one that reappears (after
    /// an undo or a new deal) does not slide in from where it used to be.
    seen: HashSet<Card>,
    /// The table area the positions belong to; a resize or zoom starts afresh.
    area: Option<Rect>,
}

impl CardSlides {
    /// Start a frame on a table filling `area`.
    pub fn begin(&mut self, area: Rect) {
        self.seen.clear();
        if self.area != Some(area) {
            self.drawn.clear();
            self.moving.clear();
            self.area = Some(area);
        }
    }

    /// Where `card` is drawn at `now`: part way along its slide, or where it was last drawn.
    fn position(&self, card: Card, now: f64) -> Option<Rect> {
        match self.moving.get(&card) {
            Some((from, to, tween)) => Some(from.lerp_towards(to, tween.eased(now))),
            None => self.drawn.get(&card).copied(),
        }
    }

    /// Paint `card` face up at `rect`; if it has just moved there, it slides there instead,
    /// drawn by [`Self::finish`].
    pub fn face(&mut self, ui: &Ui, card: Card, rect: Rect) {
        self.seen.insert(card);
        let now = ui.input(|input| input.time);
        let from = self.position(card, now);
        let moved = from.is_some_and(|from| from != rect)
            && !self.moving.get(&card).is_some_and(|(_, to, _)| *to == rect);
        if let Some(from) = from.filter(|_| moved) {
            match Tween::new(now, animation_seconds(ui, SLIDE_SECONDS)) {
                Some(tween) => self.moving.insert(card, (from, rect, tween)),
                None => self.moving.remove(&card),
            };
        }
        self.drawn.insert(card, rect);
        if !self.moving.contains_key(&card) {
            paint_card_face(ui.painter(), rect, card);
        }
    }

    /// Note that `card` is being dragged at `rect`, so once dropped it slides on from there.
    pub fn hold(&mut self, card: Card, rect: Rect) {
        self.seen.insert(card);
        self.drawn.insert(card, rect);
        self.moving.remove(&card);
    }

    /// Paint the sliding cards above everything else; the screen keeps repainting while
    /// any slide.
    pub fn finish(&mut self, ui: &Ui) {
        let now = ui.input(|input| input.time);
        let seen = &self.seen;
        self.drawn.retain(|card, _| seen.contains(card));
        self.moving
            .retain(|card, (_, _, tween)| seen.contains(card) && tween.is_running(now));
        for (card, (from, to, tween)) in &self.moving {
            paint_card_face(ui.painter(), from.lerp_towards(to, tween.eased(now)), *card);
        }
        if !self.moving.is_empty() {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Pos2;
    use egui_kittest::Harness;
    use gameforge_core::cards::{Rank, Suit};

    use super::*;

    const ACE: Card = Card::new(Rank::Ace, Suit::Spades);

    /// The slides, where the ace is this frame (if drawn at all), and the table area.
    type SlideState = (CardSlides, Option<Rect>, Rect);

    /// A harness drawing the ace through `CardSlides`, with animations on.
    fn slide_harness() -> Harness<'static, SlideState> {
        let table = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
        let harness = Harness::new_ui_state(
            |ui, (slides, ace, area): &mut SlideState| {
                slides.begin(*area);
                if let Some(rect) = *ace {
                    slides.face(ui, ACE, rect);
                }
                slides.finish(ui);
            },
            (CardSlides::default(), None, table),
        );
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = 0.1);
        harness
    }

    fn card_at(x: f32) -> Rect {
        Rect::from_min_size(pos2(x, 10.0), vec2(50.0, 70.0))
    }

    #[test]
    fn a_moved_card_slides_from_where_it_was() {
        let mut harness = slide_harness();
        harness.state_mut().1 = Some(card_at(10.0));
        harness.step();
        assert!(
            harness.state().0.moving.is_empty(),
            "a card first drawn does not slide"
        );

        harness.state_mut().1 = Some(card_at(200.0));
        harness.step();

        let (from, to, _) = harness.state().0.moving[&ACE];
        assert_eq!((from, to), (card_at(10.0), card_at(200.0)));
    }

    #[test]
    fn a_resize_or_a_card_leaving_the_table_starts_afresh() {
        let mut harness = slide_harness();
        harness.state_mut().1 = Some(card_at(10.0));
        harness.step();
        harness.state_mut().1 = None;
        harness.step();
        harness.state_mut().1 = Some(card_at(200.0));
        harness.step();
        assert!(
            harness.state().0.moving.is_empty(),
            "a card that left is forgotten"
        );

        harness.state_mut().2 = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        harness.state_mut().1 = Some(card_at(300.0));
        harness.step();
        assert!(
            harness.state().0.moving.is_empty(),
            "a resize moves every card at once"
        );
    }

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

    #[test]
    fn column_spots_are_named_across_columns_from_the_lowest_face_up_card() {
        let king = Card::new(Rank::King, Suit::Hearts);
        let queen = Card::new(Rank::Queen, Suit::Clubs);
        let first = [ACE, king];
        let second = [queen];
        let columns = || [(&first[..], 1), (&second[..], 0)];

        assert_eq!(
            column_spot_name(columns(), 0).as_deref(),
            Some("Column 1: King of hearts, top card, 1 face down beneath")
        );
        assert_eq!(
            column_spot_name(columns(), 1).as_deref(),
            Some("Column 2: Queen of clubs, top card")
        );
        assert_eq!(column_spot_name(columns(), 2), None);
    }
}
