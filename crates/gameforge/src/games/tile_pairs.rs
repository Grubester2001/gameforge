//! Tile Pairs table: stacked tiles drawn with depth, a selection, Hint and Shuffle.

use std::borrow::Cow;

use eframe::egui::{
    Button, Color32, CornerRadius, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    pos2, vec2,
};
use gameforge_core::random_seed;
use gameforge_core::tile_pairs::{Face, PairError, SLOTS, Slot, TILES, TilePairs};
use serde::{Deserialize, Serialize};

use crate::game::Game;
use crate::keyboard::KeyCursor;
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Widest a tile is drawn, in points.
const MAX_TILE_WIDTH: f32 = 64.0;
/// Tile height over width.
const TILE_ASPECT: f32 = 4.0 / 3.0;
/// The layout's size in tiles: 8 across and 6 down on the table.
const TABLE_TILES: Vec2 = vec2(8.0, 6.0);
/// How far each layer is drawn up and to the left of the one below, per tile width.
const DEPTH: f32 = 0.14;
/// Layers above the table, which the layout must leave room for.
const UPPER_LAYERS: f32 = 3.0;

const FACE_COLOR: Color32 = Color32::from_rgb(246, 241, 226);
/// The face of a tile that is not free.
const BLOCKED_COLOR: Color32 = Color32::from_rgb(206, 200, 184);
const SELECTED_COLOR: Color32 = Color32::from_rgb(250, 222, 120);
const SIDE_COLOR: Color32 = Color32::from_rgb(120, 98, 66);
const EDGE_COLOR: Color32 = Color32::from_rgb(90, 80, 60);
const HINT_COLOR: Color32 = Color32::from_rgb(86, 180, 233);
/// Blue circles, orange squares and green diamonds: the shapes tell the suits apart for
/// anyone who cannot tell the colors apart.
/// What each suit's pips are, for screen readers.
const SUIT_NAMES: [&str; 3] = ["blue circles", "orange squares", "green diamonds"];
const SUIT_COLORS: [Color32; 3] = [
    Color32::from_rgb(0, 114, 178),
    Color32::from_rgb(213, 94, 0),
    Color32::from_rgb(0, 140, 100),
];

/// Where the pips go for 1 to 7 pips, as fractions of the face's width and height.
const PIP_SPOTS: [&[(f32, f32)]; 7] = [
    &[(0.5, 0.5)],
    &[(0.3, 0.25), (0.7, 0.75)],
    &[(0.3, 0.22), (0.5, 0.5), (0.7, 0.78)],
    &[(0.3, 0.28), (0.7, 0.28), (0.3, 0.72), (0.7, 0.72)],
    &[
        (0.3, 0.22),
        (0.7, 0.22),
        (0.5, 0.5),
        (0.3, 0.78),
        (0.7, 0.78),
    ],
    &[
        (0.3, 0.2),
        (0.7, 0.2),
        (0.3, 0.5),
        (0.7, 0.5),
        (0.3, 0.8),
        (0.7, 0.8),
    ],
    &[
        (0.27, 0.2),
        (0.73, 0.2),
        (0.27, 0.5),
        (0.5, 0.5),
        (0.73, 0.5),
        (0.27, 0.8),
        (0.73, 0.8),
    ],
];

/// Where the tiles are drawn this frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct TableLayout {
    /// The top left of the table layer.
    origin: Pos2,
    tile: Vec2,
}

impl TableLayout {
    /// The largest layout that fits in `area`, centered.
    fn fit(area: Rect) -> Self {
        // Room for the table plus the upper layers' shift and one layer of tile sides.
        let span = TABLE_TILES + Vec2::splat(DEPTH * (UPPER_LAYERS + 1.0));
        let width = (area.width() / span.x)
            .min(area.height() / (span.y * TILE_ASPECT))
            .clamp(1.0, MAX_TILE_WIDTH);
        let tile = vec2(width, width * TILE_ASPECT);
        let size = span * tile;
        let shift = Vec2::splat(UPPER_LAYERS * DEPTH * width);
        Self {
            origin: area.center() - size / 2.0 + shift,
            tile,
        }
    }

    /// The face of the tile in `slot`.
    fn rect(&self, slot: Slot) -> Rect {
        let depth = f32::from(slot.layer) * DEPTH * self.tile.x;
        let corner = self.origin + vec2(f32::from(slot.x), f32::from(slot.y)) * self.tile / 2.0
            - Vec2::splat(depth);
        Rect::from_min_size(corner, self.tile)
    }
}

/// The Tile Pairs game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct TilePairsGame {
    /// The keyboard highlight, which moves between free tiles.
    cursor: KeyCursor,
    game: TilePairs,
    /// The first tile of a pair, once picked.
    selected: Option<usize>,
    /// The pair Hint is showing.
    hint: Option<(usize, usize)>,
    /// Why the last pick was refused, until the next one.
    #[serde(skip)]
    refusal: Option<PairError>,
    layout: Option<TableLayout>,
}

impl TilePairsGame {
    /// Start the deal chosen by `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: TilePairs::new(seed),
            selected: None,
            hint: None,
            refusal: None,
            layout: None,
        }
    }

    /// Pick the tile in `slot`: select it, let it go, or pair it with the selected tile.
    fn pick(&mut self, slot: usize) {
        self.refusal = None;
        if !self.game.is_free(slot) {
            self.refusal = Some(PairError::NotFree);
            return;
        }
        self.selected = match self.selected {
            None => Some(slot),
            Some(first) if first == slot => None,
            Some(first) => match on_ok(self.game.remove(first, slot), Cue::Piece) {
                Ok(()) => {
                    self.hint = None;
                    None
                }
                Err(error) => {
                    self.refusal = Some(error);
                    Some(slot)
                }
            },
        };
    }

    fn shuffle(&mut self) {
        self.game.shuffle();
        self.selected = None;
        self.hint = None;
        self.refusal = None;
    }

    /// The topmost tile under `pos`.
    fn tile_at(&self, layout: &TableLayout, pos: Pos2) -> Option<usize> {
        // Later slots are higher, so search from the end.
        (0..TILES)
            .rev()
            .find(|&slot| self.game.face(slot).is_some() && layout.rect(SLOTS[slot]).contains(pos))
    }

    /// The centers of the free tiles: the spots the keyboard moves between.
    fn free_centers(&self, layout: &TableLayout) -> Vec<Pos2> {
        (0..TILES)
            .filter(|&slot| self.game.is_free(slot))
            .map(|slot| layout.rect(SLOTS[slot]).center())
            .collect()
    }

    fn paint(&self, painter: &Painter, layout: &TableLayout) {
        let depth = DEPTH * layout.tile.x;
        let rounding = CornerRadius::same(4);
        let hinted = |slot| self.hint.is_some_and(|(a, b)| a == slot || b == slot);
        for (slot, place) in SLOTS.iter().enumerate() {
            let Some(face) = self.game.face(slot) else {
                continue;
            };
            let rect = layout.rect(*place);
            // The tile's side shows below and to the right of its face.
            painter.rect_filled(rect.translate(Vec2::splat(depth)), rounding, SIDE_COLOR);
            let fill = if self.selected == Some(slot) {
                SELECTED_COLOR
            } else if self.game.is_free(slot) {
                FACE_COLOR
            } else {
                BLOCKED_COLOR
            };
            let edge = if hinted(slot) {
                Stroke::new(3.0, HINT_COLOR)
            } else {
                Stroke::new(1.0, EDGE_COLOR)
            };
            painter.rect(rect, rounding, fill, edge, StrokeKind::Inside);
            paint_pips(painter, rect, face);
        }
    }
}

/// Draw `face`'s pips on a tile face `rect`.
fn paint_pips(painter: &Painter, rect: Rect, face: Face) {
    let color = SUIT_COLORS[usize::from(face.suit())];
    let radius = rect.width() * 0.1;
    for &(across, down) in PIP_SPOTS[usize::from(face.pips() - 1)] {
        let center = rect.min + vec2(across, down) * rect.size();
        let pip = match face.suit() {
            0 => Shape::circle_filled(center, radius, color),
            1 => Shape::rect_filled(
                Rect::from_center_size(center, Vec2::splat(radius * 1.7)),
                CornerRadius::ZERO,
                color,
            ),
            _ => Shape::convex_polygon(
                vec![
                    pos2(center.x, center.y - radius * 1.2),
                    pos2(center.x + radius, center.y),
                    pos2(center.x, center.y + radius * 1.2),
                    pos2(center.x - radius, center.y),
                ],
                color,
                Stroke::NONE,
            ),
        };
        painter.add(pip);
    }
}

impl Game for TilePairsGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.is_won().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(random_seed());
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        self.game.undo();
        self.selected = None;
        self.hint = None;
        self.refusal = None;
    }

    fn status(&self) -> Cow<'_, str> {
        let shuffles = self.game.shuffles();
        if self.game.is_won() {
            return Cow::Owned(format!("Cleared with {shuffles} shuffles!"));
        }
        let state = if self.game.is_stuck() {
            "No free pair matches: press Shuffle".to_owned()
        } else {
            format!("Tiles left: {}", self.game.tiles_left())
        };
        let refusal = self
            .refusal
            .map(|error| format!("{}. ", capitalized(&error.to_string())))
            .unwrap_or_default();
        Cow::Owned(format!("{refusal}{state}    Shuffles: {shuffles}"))
    }

    fn ui(&mut self, ui: &mut Ui) {
        let playing = !self.game.is_won();
        ui.horizontal(|ui| {
            if ui.add_enabled(playing, Button::new("Hint")).clicked() {
                self.hint = self.game.hint();
            }
            if ui.add_enabled(playing, Button::new("Shuffle")).clicked() {
                self.shuffle();
            }
        });
        ui.separator();

        let layout = TableLayout::fit(ui.available_rect_before_wrap());
        let response = ui.allocate_rect(ui.available_rect_before_wrap(), Sense::click());
        let targets = self.free_centers(&layout);
        if let Some(slot) = self
            .cursor
            .press(ui, &response, &targets)
            .and_then(|press| self.tile_at(&layout, press.pos))
        {
            self.pick(slot);
        }
        self.paint(ui.painter(), &layout);
        let targets = self.free_centers(&layout);
        let free: Vec<usize> = (0..TILES).filter(|&slot| self.game.is_free(slot)).collect();
        self.cursor.paint(ui, &targets, layout.tile.x, |index| {
            let slot = free[index];
            let Some(face) = self.game.face(slot) else {
                return String::new();
            };
            let picked = if self.selected == Some(slot) {
                ", selected"
            } else {
                ""
            };
            let hinted = if self.hint.is_some_and(|(a, b)| a == slot || b == slot) {
                ", hint"
            } else {
                ""
            };
            let suit = SUIT_NAMES[usize::from(face.suit())];
            format!("Free tile: {} {suit}{picked}{hinted}", face.pips())
        });
        self.layout = Some(layout);
    }
}

/// `text` with its first letter in upper case.
fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness() -> Harness<'static, TilePairsGame> {
        let mut harness = Harness::builder().with_size([760.0, 680.0]).build_ui_state(
            |ui, game: &mut TilePairsGame| game.ui(ui),
            TilePairsGame::new(3),
        );
        harness.run_steps(2);
        harness
    }

    fn click_tile(harness: &mut Harness<'_, TilePairsGame>, slot: usize) {
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .rect(SLOTS[slot])
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run_steps(2);
        harness.drop_at(pos);
        harness.run_steps(2);
    }

    #[test]
    fn clicking_a_matching_pair_removes_it_and_undo_puts_it_back() {
        let mut harness = harness();
        let (first, second) = harness.state().game.hint().expect("pair");

        click_tile(&mut harness, first);
        assert_eq!(harness.state().selected, Some(first));
        click_tile(&mut harness, second);

        assert_eq!(harness.state().game.tiles_left(), 82);
        assert_eq!(harness.state().selected, None);
        harness.state_mut().undo();
        assert_eq!(harness.state().game.tiles_left(), 84);
    }

    #[test]
    fn blocked_tiles_and_mismatches_are_refused() {
        let mut harness = harness();
        // Slot 1, second on the table's top row, is in plain sight but hemmed in.
        click_tile(&mut harness, 1);
        assert!(
            harness
                .state()
                .status()
                .starts_with("That tile is not free.")
        );
        assert_eq!(harness.state().selected, None);

        let game = &harness.state().game;
        let (first, _) = game.hint().expect("pair");
        let other = (0..TILES)
            .find(|&slot| game.is_free(slot) && game.face(slot) != game.face(first))
            .expect("a free tile with another face");
        click_tile(&mut harness, first);
        click_tile(&mut harness, other);

        assert!(
            harness
                .state()
                .status()
                .starts_with("Those tiles do not match.")
        );
        assert_eq!(harness.state().selected, Some(other));
        assert_eq!(harness.state().game.tiles_left(), 84);
    }

    #[test]
    fn clicking_the_selected_tile_lets_it_go() {
        let mut harness = harness();
        let (first, _) = harness.state().game.hint().expect("pair");

        click_tile(&mut harness, first);
        click_tile(&mut harness, first);

        assert_eq!(harness.state().selected, None);
    }

    #[test]
    fn hint_and_shuffle_buttons_work() {
        let mut harness = harness();

        harness.get_by_label("Hint").click();
        harness.run_steps(2);
        assert_eq!(harness.state().hint, harness.state().game.hint());
        assert!(harness.state().hint.is_some());

        harness.get_by_label("Shuffle").click();
        harness.run_steps(2);
        assert_eq!(harness.state().game.shuffles(), 1);
        assert_eq!(harness.state().hint, None);
        assert!(harness.state().status().ends_with("Shuffles: 1"));
    }
}
