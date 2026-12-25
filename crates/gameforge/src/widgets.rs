//! Reusable widgets: the clickable tiles on the home and category screens, and the chart
//! of recent results on the stats screen.

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Painter, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use gameforge_core::Category;

use crate::stats::{Outcome, RECENT};

/// Size of a category tile on the home screen, in points.
pub const CATEGORY_TILE_SIZE: Vec2 = vec2(230.0, 170.0);

/// Size of a game tile on a category screen, in points.
pub const GAME_TILE_SIZE: Vec2 = vec2(250.0, 120.0);

/// Width of one result's bar in the results chart, in points.
const RESULT_BAR: f32 = 4.0;
/// Space between two results' bars.
const RESULT_GAP: f32 = 2.0;
/// Height of the results chart; wins rise above the middle line, losses drop below.
const RESULT_HEIGHT: f32 = 24.0;
/// Win and loss colors for light and dark themes: the blue and red of a diverging pair,
/// checked to stay apart under color blindness and to stand out on every theme's panels.
const WIN_COLORS: [Color32; 2] = [
    Color32::from_rgb(0x25, 0x7d, 0xe0),
    Color32::from_rgb(0x33, 0x8c, 0xed),
];
const LOSS_COLORS: [Color32; 2] = [
    Color32::from_rgb(0xec, 0x46, 0x47),
    Color32::from_rgb(0xeb, 0x62, 0x63),
];

const TILE_CORNER: f32 = 10.0;
const TILE_PADDING: f32 = 14.0;
const ICON_SIZE: f32 = 44.0;
const TITLE_FONT_SIZE: f32 = 18.0;
const BODY_FONT_SIZE: f32 = 13.0;

/// Draw a clickable tile with an optional category icon, a title and lines of detail text.
///
/// The tile is focusable, so Tab moves between tiles and Enter or Space activates one.
/// Screen readers and UI tests see it as a button labeled with `title`.
///
/// # Arguments
///
/// * `ui` - Where to place the tile.
/// * `size` - Tile size in points.
/// * `icon` - Category whose icon to paint above the title, if any.
/// * `title` - Large first line; also the accessible label.
/// * `lines` - Smaller lines below the title, wrapped to the tile width.
///
/// # Returns
///
/// The tile's response; check `.clicked()` to react.
pub fn tile(
    ui: &mut Ui,
    size: Vec2,
    icon: Option<Category>,
    title: &str,
    lines: &[&str],
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), title));
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let visuals = ui.style().interact(&response);
    let border = if response.has_focus() {
        ui.visuals().selection.stroke
    } else {
        visuals.bg_stroke
    };
    // `painter_at` clips drawing to the tile so long text can never spill outside it.
    let painter = ui.painter_at(rect);
    painter.rect(
        rect,
        TILE_CORNER,
        visuals.weak_bg_fill,
        border,
        StrokeKind::Inside,
    );

    let content = rect.shrink(TILE_PADDING);
    let mut top = content.top();
    if let Some(category) = icon {
        let icon_rect = Rect::from_min_size(pos2(content.left(), top), Vec2::splat(ICON_SIZE));
        let accent = ui.visuals().selection.bg_fill;
        paint_category_icon(&painter, icon_rect, category, accent, visuals.text_color());
        top += ICON_SIZE + TILE_PADDING / 2.0;
    }

    let body_color = ui.visuals().weak_text_color();
    let texts = std::iter::once((title, TITLE_FONT_SIZE, visuals.text_color()))
        .chain(lines.iter().map(|line| (*line, BODY_FONT_SIZE, body_color)));
    for (text, font_size, color) in texts {
        let galley = painter.layout(
            text.to_owned(),
            FontId::proportional(font_size),
            color,
            content.width(),
        );
        let height = galley.size().y;
        painter.galley(pos2(content.left(), top), galley, color);
        top += height + 4.0;
    }
    response
}

/// Paint a small vector icon for `category` inside `rect`.
///
/// Icons are drawn with shapes rather than image files, so they stay sharp at every zoom level.
fn paint_category_icon(
    painter: &Painter,
    rect: Rect,
    category: Category,
    accent: Color32,
    ink: Color32,
) {
    // Map fractions of the icon square (0.0 to 1.0) to screen positions.
    let at = |x: f32, y: f32| rect.min + rect.size() * vec2(x, y);
    let part = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let outline = Stroke::new(1.5, ink);
    let round = CornerRadius::same(3);

    match category {
        Category::Card => {
            for (card, fill) in [
                (part(0.08, 0.05, 0.58, 0.80), Color32::TRANSPARENT),
                (part(0.38, 0.20, 0.88, 0.95), accent),
            ] {
                painter.rect(card, round, fill, outline, StrokeKind::Inside);
            }
        }
        Category::Board => {
            const SQUARES: u8 = 4;
            let cell = 1.0 / f32::from(SQUARES);
            for row in 0..SQUARES {
                for col in 0..SQUARES {
                    let (x, y) = (f32::from(col) * cell, f32::from(row) * cell);
                    let fill = if (row + col) % 2 == 0 {
                        accent
                    } else {
                        Color32::TRANSPARENT
                    };
                    painter.rect_filled(part(x, y, x + cell, y + cell), 0, fill);
                }
            }
            painter.rect_stroke(part(0.0, 0.0, 1.0, 1.0), 0, outline, StrokeKind::Inside);
        }
        Category::Brain => {
            painter.rect_filled(part(0.36, 0.36, 0.64, 0.64), 0, accent);
            for line in [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] {
                painter.line_segment([at(line, 0.0), at(line, 1.0)], outline);
                painter.line_segment([at(0.0, line), at(1.0, line)], outline);
            }
        }
        Category::LogicPuzzles => {
            painter.line_segment([at(0.5, 0.05), at(0.5, 0.95)], outline);
            for (half_width, y) in [(0.20, 0.25), (0.32, 0.48), (0.45, 0.71)] {
                let disk = part(0.5 - half_width, y, 0.5 + half_width, y + 0.2);
                painter.rect(disk, round, accent, outline, StrokeKind::Inside);
            }
        }
        Category::Word => {
            painter.rect(
                part(0.0, 0.1, 1.0, 0.9),
                round,
                accent,
                outline,
                StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Abc",
                FontId::proportional(rect.height() * 0.4),
                ink,
            );
        }
        Category::Arcade => {
            // A row of bricks, a ball and a paddle.
            for x in [0.0, 0.35, 0.7] {
                painter.rect(
                    part(x, 0.08, x + 0.3, 0.26),
                    round,
                    accent,
                    outline,
                    StrokeKind::Inside,
                );
            }
            painter.circle_filled(at(0.6, 0.58), rect.width() * 0.08, ink);
            painter.rect_filled(part(0.25, 0.84, 0.75, 0.94), round, ink);
        }
    }
}

/// Chart a game's latest results, oldest at the left: a blue bar rising above the middle
/// line for a win, a red bar dropping below it for a loss, and a short gray mark on the
/// line for a draw, so the direction tells the result apart without color. Hovering a
/// bar names its result; screen readers hear the whole run in words.
///
/// # Arguments
///
/// * `ui` - Where to draw the chart.
/// * `results` - Up to [`RECENT`] results, oldest first, such as `Record::recent()`.
///
/// # Returns
///
/// The chart's response.
pub fn results_chart(ui: &mut Ui, results: impl Iterator<Item = Outcome> + Clone) -> Response {
    let step = RESULT_BAR + RESULT_GAP;
    #[allow(clippy::cast_precision_loss)] // RECENT is 30
    let size = vec2(step * RECENT as f32, RESULT_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let count = results.clone().count();
    let words = results.clone();
    response.widget_info(|| {
        let names: Vec<&str> = words.clone().map(outcome_name).collect();
        let text = format!("Last {count} results, oldest first: {}", names.join(", "));
        WidgetInfo::labeled(egui::Role::Image, true, text)
    });
    let painter = ui.painter();
    let mode = usize::from(ui.visuals().dark_mode);
    let middle = rect.center().y;
    let quiet = ui.visuals().weak_text_color();
    painter.hline(
        rect.x_range(),
        middle,
        Stroke::new(1.0, quiet.gamma_multiply(0.5)),
    );
    // Bars end 1 point short of the middle line, so it stays visible between them.
    let reach = RESULT_HEIGHT / 2.0 - 1.0;
    let rounded = CornerRadius::same(2);
    for (index, outcome) in results.enumerate() {
        #[allow(clippy::cast_precision_loss)] // at most 30 results
        let left = rect.left() + index as f32 * step;
        let column = |top: f32, bottom: f32| {
            Rect::from_min_max(pos2(left, top), pos2(left + RESULT_BAR, bottom))
        };
        match outcome {
            Outcome::Won => {
                let bar = column(middle - reach, middle - 1.0);
                painter.rect_filled(bar, rounded, WIN_COLORS[mode]);
            }
            Outcome::Lost => {
                let bar = column(middle + 1.0, middle + reach);
                painter.rect_filled(bar, rounded, LOSS_COLORS[mode]);
            }
            Outcome::Drawn => {
                painter.rect_filled(column(middle - 1.5, middle + 1.5), 1.0, quiet);
            }
        }
    }
    let hovered = response.hover_pos().and_then(|pos| {
        // The pointer is right of the chart's left edge, so the cast floors it.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = ((pos.x - rect.left()) / step) as usize;
        (index < count).then_some(index)
    });
    match hovered {
        Some(index) => {
            let name = outcome_name(words.clone().nth(index).unwrap_or(Outcome::Drawn));
            response.on_hover_text(format!("Game {} of the last {count}: {name}", index + 1))
        }
        None => response,
    }
}

/// A result in a word, for tooltips and screen readers.
const fn outcome_name(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Won => "won",
        Outcome::Lost => "lost",
        Outcome::Drawn => "drawn",
    }
}
