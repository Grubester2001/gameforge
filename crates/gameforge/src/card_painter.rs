//! Draws playing cards with vector shapes, so they stay sharp at every zoom level and need no
//! image files.

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
    vec2,
};
use gameforge_core::cards::{Card, Rank, Suit, SuitColor};

use crate::look::{Look, okabe_ito};

/// Card height divided by card width, matching a real poker card (63 x 88 mm).
pub const CARD_ASPECT_RATIO: f32 = 88.0 / 63.0;

const FACE_COLOR: Color32 = Color32::from_rgb(248, 246, 240);
const RED_INK: Color32 = Color32::from_rgb(200, 38, 56);
const BLACK_INK: Color32 = Color32::from_rgb(30, 30, 36);
const EDGE_COLOR: Color32 = Color32::from_rgb(120, 120, 130);

/// Size of a card that is `width` points wide.
#[must_use]
pub fn card_size(width: f32) -> Vec2 {
    vec2(width, width * CARD_ASPECT_RATIO)
}

/// The ink of a suit's symbols: red or black, or with `four_colors` a color of its own
/// per suit, so hearts and diamonds (and clubs and spades) differ by more than shape.
fn suit_ink(suit: Suit, four_colors: bool) -> Color32 {
    match (four_colors, suit.color()) {
        (true, _) => match suit {
            Suit::Clubs => okabe_ito::BLUISH_GREEN,
            Suit::Diamonds => okabe_ito::BLUE,
            Suit::Hearts => okabe_ito::VERMILION,
            Suit::Spades => BLACK_INK,
        },
        (false, SuitColor::Red) => RED_INK,
        (false, SuitColor::Black) => BLACK_INK,
    }
}

/// Paint the face of `card` filling `rect`.
///
/// # Arguments
///
/// * `painter` - Where to draw.
/// * `rect` - The card's outline; use [`card_size`] for the right proportions.
/// * `card` - Which card to show.
pub fn paint_card_face(painter: &Painter, rect: Rect, card: Card) {
    let width = rect.width();
    painter.rect(
        rect,
        corner(width),
        FACE_COLOR,
        Stroke::new(1.0, EDGE_COLOR),
        StrokeKind::Inside,
    );
    let ink = suit_ink(card.suit(), Look::of(painter.ctx()).color_blind);

    // Corner index: rank above a small suit, top-left and (upside down) bottom-right.
    let label_font = FontId::proportional(width * 0.22);
    let inset = width * 0.12;
    let small_suit = width * 0.16;
    for (anchor, align, suit_offset) in [
        (
            rect.left_top() + vec2(inset, inset * 0.5),
            Align2::CENTER_TOP,
            width * 0.36,
        ),
        (
            rect.right_bottom() - vec2(inset, inset * 0.5),
            Align2::CENTER_BOTTOM,
            -width * 0.36,
        ),
    ] {
        painter.text(anchor, align, card.rank().label(), label_font.clone(), ink);
        paint_suit(
            painter,
            anchor + vec2(0.0, suit_offset),
            small_suit,
            card.suit(),
            ink,
        );
    }

    // Center: a large suit for Ace to 10, the rank letter for court cards.
    let center = rect.center();
    match card.rank() {
        Rank::Jack | Rank::Queen | Rank::King => {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                card.rank().label(),
                FontId::proportional(width * 0.55),
                ink,
            );
        }
        _ => paint_suit(painter, center, width * 0.5, card.suit(), ink),
    }
}

/// Paint the back of a face-down card filling `rect`, in the card back chosen in Settings.
pub fn paint_card_back(painter: &Painter, rect: Rect) {
    let width = rect.width();
    let (panel, pattern) = Look::of(painter.ctx()).card_back.colors();
    painter.rect(
        rect,
        corner(width),
        FACE_COLOR,
        Stroke::new(1.0, EDGE_COLOR),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(width * 0.07);
    painter.rect_filled(inner, corner(width) * 0.6, panel);
    // A diamond lattice, clipped to the inner panel.
    let clipped = painter.with_clip_rect(inner);
    let step = width * 0.18;
    let stroke = Stroke::new((width * 0.02).max(1.0), pattern);
    let span = inner.width() + inner.height();
    let mut offset = 0.0;
    while offset <= span {
        let start = inner.left_top() + vec2(offset, 0.0);
        clipped.line_segment([start, start + vec2(-span, span)], stroke);
        clipped.line_segment([start - vec2(span, 0.0), start + vec2(0.0, span)], stroke);
        offset += step;
    }
}

/// Paint an empty pile outline, such as an unused foundation.
pub fn paint_empty_slot(painter: &Painter, rect: Rect, color: Color32) {
    painter.rect_stroke(
        rect,
        corner(rect.width()),
        Stroke::new(1.5, color),
        StrokeKind::Inside,
    );
}

fn corner(width: f32) -> CornerRadius {
    // Corner radius is stored in whole points (u8); the clamp keeps the cast in range.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    CornerRadius::same((width * 0.08).clamp(2.0, 255.0) as u8)
}

/// Paint a suit symbol of height `size` centered on `center`.
fn paint_suit(painter: &Painter, center: Pos2, size: f32, suit: Suit, color: Color32) {
    painter.extend(suit_shapes(center, size, suit, color));
}

/// The shapes of a suit symbol of height `size` centered on `center`.
///
/// Each suit is built from circles and convex polygons, the shapes egui fills exactly.
fn suit_shapes(center: Pos2, size: f32, suit: Suit, color: Color32) -> Vec<Shape> {
    // Map coordinates in a unit box (-0.5 to 0.5) onto the screen.
    let at = |x: f32, y: f32| center + vec2(x, y) * size;
    let circle = |x: f32, y: f32, radius: f32| Shape::circle_filled(at(x, y), radius * size, color);
    let polygon = |points: &[(f32, f32)]| {
        Shape::convex_polygon(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            color,
            Stroke::NONE,
        )
    };
    let stem = || polygon(&[(0.0, 0.05), (0.14, 0.5), (-0.14, 0.5)]);

    match suit {
        Suit::Diamonds => vec![polygon(&[
            (0.0, -0.5),
            (0.38, 0.0),
            (0.0, 0.5),
            (-0.38, 0.0),
        ])],
        Suit::Hearts => vec![
            circle(-0.22, -0.2, 0.25),
            circle(0.22, -0.2, 0.25),
            polygon(&[(-0.46, -0.1), (0.46, -0.1), (0.0, 0.5)]),
        ],
        Suit::Spades => vec![
            circle(-0.22, 0.08, 0.24),
            circle(0.22, 0.08, 0.24),
            polygon(&[(-0.45, 0.0), (0.0, -0.5), (0.45, 0.0)]),
            stem(),
        ],
        Suit::Clubs => vec![
            circle(0.0, -0.24, 0.2),
            circle(-0.22, 0.08, 0.2),
            circle(0.22, 0.08, 0.2),
            polygon(&[(0.0, -0.1), (0.12, 0.1), (-0.12, 0.1)]),
            stem(),
        ],
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;
    use egui_kittest::Harness;
    use gameforge_core::cards::Deck;

    use super::*;

    #[test]
    fn the_four_color_deck_gives_every_suit_its_own_ink() {
        let inks = Suit::ALL.map(|suit| suit_ink(suit, true));

        for (index, ink) in inks.iter().enumerate() {
            assert!(
                !inks[index + 1..].contains(ink),
                "{:?} has its own ink",
                Suit::ALL[index]
            );
        }
        assert_eq!(
            suit_ink(Suit::Hearts, false),
            suit_ink(Suit::Diamonds, false)
        );
    }

    #[test]
    fn card_size_keeps_poker_proportions() {
        let size = card_size(63.0);

        assert!((size.y - 88.0).abs() < 1e-4);
    }

    #[test]
    fn every_suit_symbol_fits_inside_its_box() {
        let center = pos2(100.0, 100.0);
        let bounds = Rect::from_center_size(center, Vec2::splat(41.0));

        for suit in Suit::ALL {
            let shapes = suit_shapes(center, 40.0, suit, BLACK_INK);

            assert_ne!(shapes.len(), 0, "{suit:?} has no shapes");
            for shape in shapes {
                let shape_bounds = shape.visual_bounding_rect();
                assert!(
                    bounds.contains_rect(shape_bounds),
                    "{suit:?}: {shape_bounds:?}"
                );
            }
        }
    }

    #[test]
    fn every_card_face_back_and_slot_paints_without_panicking() {
        let mut harness = Harness::new_ui(|ui| {
            let size = card_size(60.0);
            for (index, card) in Deck::standard().cards().iter().enumerate() {
                #[allow(clippy::cast_precision_loss)] // index is below 52
                let origin = pos2(index as f32 * 4.0, 0.0);
                paint_card_face(ui.painter(), Rect::from_min_size(origin, size), *card);
            }
            paint_card_back(ui.painter(), Rect::from_min_size(pos2(0.0, 100.0), size));
            paint_empty_slot(
                ui.painter(),
                Rect::from_min_size(pos2(80.0, 100.0), size),
                BLACK_INK,
            );
        });

        harness.run();
    }
}
