//! The Go board shared by Go and Go Problems: the wooden board with its lines and star
//! points, the stones, fading captures, the last-move dot, a hint and a marked area.

use eframe::egui::{Color32, CornerRadius, Pos2, Stroke, Ui};
use gameforge_core::go::{Go, POINTS, SIZE, move_name};

use super::paint_hint;
use crate::grid::GridLayout;

/// Largest spacing between lines, in points.
pub const MAX_CELL: f32 = 64.0;
const BOARD_COLOR: Color32 = Color32::from_rgb(214, 170, 96);
const LINE_COLOR: Color32 = Color32::from_rgb(60, 40, 20);
const STONE_COLORS: [Color32; 2] = [
    Color32::from_rgb(25, 25, 28),
    Color32::from_rgb(240, 240, 235),
];
/// Names of the sides, Black first.
pub const SIDE_NAMES: [&str; 2] = ["Black", "White"];
const LAST_MOVE_COLOR: Color32 = Color32::from_rgb(229, 57, 53);
/// The tint over a marked area, premultiplied: each channel already scaled by alpha.
const AREA_TINT: Color32 = Color32::from_rgba_premultiplied(40, 60, 90, 70);
/// The marked points of a 9 x 9 board, as (row, column).
const STAR_POINTS: [(usize, usize); 5] = [(2, 2), (2, 6), (4, 4), (6, 2), (6, 6)];

/// What the board shows besides the stones.
#[derive(Debug, Clone, Copy)]
pub struct GoView<'a> {
    /// The position drawn.
    pub board: &'a Go,
    /// The last stone played, marked with a dot.
    pub last: Option<u8>,
    /// A suggested point, framed.
    pub hint: Option<u8>,
    /// Stones (point, side) just captured, and how far they have faded, from 0 to 1.
    pub fading: (&'a [(usize, usize)], Option<f32>),
    /// Whether each point is in a marked area, tinted, if there is one.
    pub area: Option<&'a [bool; POINTS]>,
}

impl GoView<'_> {
    /// Whether `point` is in the marked area.
    fn in_area(&self, point: usize) -> bool {
        self.area.is_some_and(|area| area[point])
    }
}

/// Draw the board, the stones and the marks.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `layout` - The 9 x 9 grid; stones sit at the centers of its cells.
/// * `view` - The position and marks.
pub fn paint_board(ui: &Ui, layout: &GridLayout, view: &GoView<'_>) {
    let painter = ui.painter();
    let cell = layout.cell();
    painter.rect_filled(layout.rect(), CornerRadius::same(4), BOARD_COLOR);
    for point in (0..POINTS).filter(|&point| view.in_area(point)) {
        painter.rect_filled(layout.cell_rect(point % SIZE, point / SIZE), 0.0, AREA_TINT);
    }
    let center = |row: usize, column: usize| -> Pos2 { layout.cell_rect(column, row).center() };
    // Lines run from the first point to the last, so stones sit on the crossings.
    let line = Stroke::new(1.0, LINE_COLOR);
    for index in 0..SIZE {
        painter.line_segment([center(index, 0), center(index, SIZE - 1)], line);
        painter.line_segment([center(0, index), center(SIZE - 1, index)], line);
    }
    for (row, column) in STAR_POINTS {
        painter.circle_filled(center(row, column), cell * 0.08, LINE_COLOR);
    }
    for point in 0..POINTS {
        let Some(side) = view.board.stone(point) else {
            continue;
        };
        let position = center(point / SIZE, point % SIZE);
        painter.circle_filled(position, cell * 0.46, STONE_COLORS[side]);
        painter.circle_stroke(position, cell * 0.46, Stroke::new(1.0, STONE_COLORS[0]));
    }
    if let (captured, Some(t)) = view.fading {
        for &(point, side) in captured {
            let position = center(point / SIZE, point % SIZE);
            let fade = 1.0 - t;
            painter.circle_filled(
                position,
                cell * 0.46,
                STONE_COLORS[side].gamma_multiply(fade),
            );
        }
    }
    if let Some(point) = view.hint.map(usize::from).filter(|&point| point < POINTS) {
        paint_hint(painter, layout.cell_rect(point % SIZE, point / SIZE));
    }
    if let Some(point) = view.last.map(usize::from) {
        painter.circle_filled(
            center(point / SIZE, point % SIZE),
            cell * 0.1,
            LAST_MOVE_COLOR,
        );
    }
}

/// What a screen reader says for `point`, such as "C7: Black, hint".
#[must_use]
pub fn describe_point(view: &GoView<'_>, point: usize) -> String {
    let stone = view
        .board
        .stone(point)
        .map_or("empty", |side| SIDE_NAMES[side]);
    // Go has 81 points, so the index fits in a u8.
    let mv = u8::try_from(point).unwrap_or(u8::MAX);
    let hinted = if view.hint == Some(mv) { ", hint" } else { "" };
    let area = if view.in_area(point) {
        ", in the area"
    } else {
        ""
    };
    format!("{}: {stone}{area}{hinted}", move_name(mv))
}
