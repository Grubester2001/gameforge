//! Square-cell grid layout shared by the grid games (Minesweeper, Sudoku, Lights Out, ...).

use eframe::egui::{Pos2, Rect, Vec2, vec2};
use serde::{Deserialize, Serialize};

/// A grid of square cells, scaled to fit and centered in an area.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GridLayout {
    origin: Pos2,
    cell: f32,
    columns: usize,
    rows: usize,
}

impl GridLayout {
    /// Fit `columns` x `rows` square cells into `area`, centered.
    ///
    /// # Arguments
    ///
    /// * `area` - Space available for the grid.
    /// * `columns` - Number of cells across (at least 1).
    /// * `rows` - Number of cells down (at least 1).
    /// * `max_cell` - Largest cell side in points, so small grids do not become huge.
    #[must_use]
    pub fn fit(area: Rect, columns: usize, rows: usize, max_cell: f32) -> Self {
        // Grids are at most a few dozen cells per side, so the casts are exact.
        #[allow(clippy::cast_precision_loss)]
        let (columns_f, rows_f) = (columns.max(1) as f32, rows.max(1) as f32);
        let cell = (area.width() / columns_f)
            .min(area.height() / rows_f)
            .min(max_cell)
            .max(1.0);
        let size = vec2(cell * columns_f, cell * rows_f);
        Self {
            origin: area.center() - size / 2.0,
            cell,
            columns,
            rows,
        }
    }

    /// The whole grid's outline.
    #[must_use]
    pub fn rect(&self) -> Rect {
        #[allow(clippy::cast_precision_loss)] // small grid dimensions
        let size = vec2(self.columns as f32, self.rows as f32) * self.cell;
        Rect::from_min_size(self.origin, size)
    }

    /// The outline of the cell at column `x`, row `y`.
    #[must_use]
    pub fn cell_rect(&self, x: usize, y: usize) -> Rect {
        #[allow(clippy::cast_precision_loss)] // small grid dimensions
        let offset = vec2(x as f32, y as f32) * self.cell;
        Rect::from_min_size(self.origin + offset, Vec2::splat(self.cell))
    }

    /// Side of one cell, in points.
    #[must_use]
    pub const fn cell(&self) -> f32 {
        self.cell
    }

    /// The center of every cell, row by row: cell (x, y) is at index `y * columns + x`.
    /// These are the spots the keyboard cursor visits.
    #[must_use]
    pub fn centers(&self) -> Vec<Pos2> {
        (0..self.rows)
            .flat_map(|y| (0..self.columns).map(move |x| (x, y)))
            .map(|(x, y)| self.cell_rect(x, y).center())
            .collect()
    }

    /// Where cell `index` (row by row, as in [`Self::centers`]) lies, for screen readers:
    /// "Row 2, column 3", counted from 1 at the top left.
    #[must_use]
    pub fn place_name(&self, index: usize) -> String {
        let columns = self.columns.max(1);
        format!(
            "Row {}, column {}",
            index / columns + 1,
            index % columns + 1
        )
    }

    /// The cell under `pos`, or `None` outside the grid.
    #[must_use]
    pub fn cell_at(&self, pos: Pos2) -> Option<(usize, usize)> {
        let local = (pos - self.origin) / self.cell;
        if local.x < 0.0 || local.y < 0.0 {
            return None;
        }
        // Non-negative and finite here, so truncating to usize is the floor.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (x, y) = (local.x as usize, local.y as usize);
        (x < self.columns && y < self.rows).then_some((x, y))
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    #[test]
    fn fit_centers_square_cells_in_the_limiting_direction() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0));

        let grid = GridLayout::fit(area, 4, 4, 100.0);

        assert!((grid.cell_rect(0, 0).width() - 50.0).abs() < f32::EPSILON);
        assert_eq!(
            grid.rect(),
            Rect::from_min_size(pos2(100.0, 0.0), vec2(200.0, 200.0))
        );
    }

    #[test]
    fn max_cell_caps_small_grids() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1000.0));

        let grid = GridLayout::fit(area, 3, 3, 40.0);

        assert!((grid.cell_rect(0, 0).width() - 40.0).abs() < f32::EPSILON);
    }

    #[test]
    fn centers_run_row_by_row() {
        let grid = GridLayout::fit(
            Rect::from_min_size(Pos2::ZERO, vec2(30.0, 20.0)),
            3,
            2,
            10.0,
        );

        let centers = grid.centers();

        assert_eq!(centers.len(), 6);
        assert_eq!(centers[4], grid.cell_rect(1, 1).center());
        assert!((grid.cell() - 10.0).abs() < f32::EPSILON);
    }

    #[test]
    fn cell_at_inverts_cell_rect_and_rejects_outside_points() {
        let grid = GridLayout::fit(
            Rect::from_min_size(Pos2::ZERO, vec2(90.0, 60.0)),
            9,
            6,
            50.0,
        );

        assert_eq!(grid.cell_at(grid.cell_rect(8, 5).center()), Some((8, 5)));
        assert_eq!(grid.cell_at(grid.cell_rect(0, 0).center()), Some((0, 0)));
        assert_eq!(grid.cell_at(pos2(-1.0, 5.0)), None);
        assert_eq!(grid.cell_at(pos2(95.0, 5.0)), None);
    }
}
