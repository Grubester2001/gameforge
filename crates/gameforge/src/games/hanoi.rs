//! Tower of Hanoi: disk-count picker, pegs and click-to-pick, click-to-drop moves.

use std::borrow::Cow;

use eframe::egui::{Color32, CornerRadius, Pos2, Rect, Sense, Ui, pos2, vec2};
use gameforge_core::hanoi::{Hanoi, PEGS};
use serde::{Deserialize, Serialize};

use super::{HintRequest, paint_hint};
use crate::game::Game;
use crate::keyboard::KeyCursor;
use crate::stats::Outcome;

/// Tallest a disk may be drawn, in points.
const MAX_DISK_HEIGHT: f32 = 28.0;
/// Disk colors, smallest disk first, repeating for larger towers.
const DISK_COLORS: [Color32; 4] = [
    Color32::from_rgb(66, 135, 245),
    Color32::from_rgb(67, 160, 71),
    Color32::from_rgb(240, 196, 64),
    Color32::from_rgb(229, 57, 53),
];

/// Where the pegs and disks go, for the current area and disk count.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct PegLayout {
    area: Rect,
    disk_height: f32,
    disks: u8,
}

impl PegLayout {
    fn new(area: Rect, disks: u8) -> Self {
        let disk_height = (area.height() * 0.8 / f32::from(disks + 2)).min(MAX_DISK_HEIGHT);
        Self {
            area,
            disk_height,
            disks,
        }
    }

    /// The column of the window belonging to `peg`.
    fn peg_column(&self, peg: usize) -> Rect {
        #[allow(clippy::cast_precision_loss)] // 3 pegs
        let width = self.area.width() / PEGS as f32;
        #[allow(clippy::cast_precision_loss)] // peg is 0 to 2
        let left = self.area.left() + width * peg as f32;
        Rect::from_min_size(pos2(left, self.area.top()), vec2(width, self.area.height()))
    }

    fn base_y(&self) -> f32 {
        self.area.bottom() - self.disk_height
    }

    /// Rectangle of `disk` (1 = smallest) sitting `level` places up on `peg`.
    fn disk_rect(&self, peg: usize, level: usize, disk: u8) -> Rect {
        let column = self.peg_column(peg);
        let fraction = 0.25 + 0.7 * f32::from(disk) / f32::from(self.disks);
        let width = column.width() * 0.9 * fraction;
        #[allow(clippy::cast_precision_loss)] // at most 8 levels
        let bottom = self.base_y() - level as f32 * self.disk_height;
        Rect::from_min_max(
            pos2(
                column.center().x - width / 2.0,
                bottom - self.disk_height * 0.92,
            ),
            pos2(column.center().x + width / 2.0, bottom),
        )
    }

    fn peg_at(&self, x: f32) -> Option<usize> {
        (0..PEGS).find(|&peg| {
            let column = self.peg_column(peg);
            column.left() <= x && x < column.right()
        })
    }
}

/// The Tower of Hanoi game as hosted by the launcher.
#[derive(Debug, Serialize, Deserialize)]
pub struct HanoiGame {
    /// The keyboard highlight on the board.
    cursor: KeyCursor,
    game: Hanoi,
    /// The peg whose top disk the player has picked up.
    selected: Option<usize>,
    #[serde(skip)]
    hint: HintRequest,
    layout: Option<PegLayout>,
}

impl HanoiGame {
    /// Start with `disks` disks on the left peg.
    #[must_use]
    pub fn new(disks: u8) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: Hanoi::new(disks),
            selected: None,
            hint: HintRequest::default(),
            layout: None,
        }
    }

    /// Moves so far, as a count for [`HintRequest`]. An 8-disk game cannot come near
    /// `u32::MAX` moves in practice.
    fn moves(&self) -> u32 {
        u32::try_from(self.game.moves()).unwrap_or(u32::MAX)
    }

    fn click_peg(&mut self, peg: usize) {
        match self.selected.take() {
            None if !self.game.pegs()[peg].is_empty() => self.selected = Some(peg),
            None => {}
            Some(from) if from == peg => {}
            // An illegal drop just puts the disk back.
            Some(from) => {
                let _ = self.game.move_disk(from, peg);
            }
        }
    }
}

impl Game for HanoiGame {
    fn outcome(&self) -> Option<Outcome> {
        self.game.is_solved().then_some(Outcome::Won)
    }

    fn new_game(&mut self) {
        *self = Self::new(self.game.disks());
    }

    fn can_undo(&self) -> bool {
        self.game.can_undo()
    }

    fn undo(&mut self) {
        self.selected = None;
        self.game.undo();
    }

    fn status(&self) -> Cow<'_, str> {
        let best = self.game.minimum_moves();
        Cow::Owned(if self.game.is_solved() {
            format!(
                "Solved in {} moves (fewest possible: {best})",
                self.game.moves()
            )
        } else {
            format!("Moves: {} (fewest possible: {best})", self.game.moves())
        })
    }

    fn ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.weak("Disks:");
            for disks in Hanoi::MIN_DISKS..=Hanoi::MAX_DISKS {
                let selected = self.game.disks() == disks;
                if ui.selectable_label(selected, disks.to_string()).clicked() && !selected {
                    *self = Self::new(disks);
                }
            }
            ui.separator();
            self.hint.button(ui, !self.game.is_solved(), self.moves());
        });
        ui.separator();

        let area = ui.available_rect_before_wrap();
        let layout = PegLayout::new(area, self.game.disks());
        let response = ui.allocate_rect(area, Sense::click());
        let targets: Vec<Pos2> = (0..3).map(|peg| layout.peg_column(peg).center()).collect();
        if let Some(peg) = self
            .cursor
            .press(ui, &response, &targets)
            .and_then(|press| layout.peg_at(press.pos.x))
        {
            self.click_peg(peg);
        }

        let hint = self
            .game
            .next_move()
            .filter(|_| self.hint.showing(self.moves()));
        let painter = ui.painter();
        let wood = ui.visuals().weak_text_color();
        let base = Rect::from_min_max(
            pos2(area.left() + 8.0, layout.base_y()),
            pos2(
                area.right() - 8.0,
                layout.base_y() + layout.disk_height * 0.4,
            ),
        );
        painter.rect_filled(base, CornerRadius::same(3), wood);
        for peg in 0..PEGS {
            let x = layout.peg_column(peg).center().x;
            let top = layout.base_y() - layout.disk_height * (f32::from(self.game.disks()) + 1.5);
            painter.line_segment([pos2(x, top), pos2(x, layout.base_y())], (6.0, wood));
            let stack = &self.game.pegs()[peg];
            for (level, &disk) in stack.iter().enumerate() {
                let mut rect = layout.disk_rect(peg, level, disk);
                // Lift the picked-up disk above its peg.
                if self.selected == Some(peg) && level + 1 == stack.len() {
                    rect =
                        rect.translate(vec2(0.0, top - rect.bottom() - layout.disk_height * 0.3));
                }
                let color = DISK_COLORS[usize::from(disk - 1) % DISK_COLORS.len()];
                painter.rect_filled(rect, CornerRadius::same(6), color);
                if hint.is_some_and(|(from, _)| from == peg) && level + 1 == stack.len() {
                    paint_hint(painter, rect.expand(layout.disk_height * 0.15));
                }
            }
        }
        if let Some((_, to)) = hint {
            paint_hint(painter, layout.peg_column(to).shrink(4.0));
        }
        self.cursor
            .paint(ui, &targets, layout.peg_column(0).width() * 0.8, |peg| {
                let stack = &self.game.pegs()[peg];
                let disks = if stack.is_empty() {
                    Cow::Borrowed("empty")
                } else {
                    // Disk sizes from the bottom up, such as "disks 3, 2, 1".
                    let sizes: Vec<String> = stack.iter().map(u8::to_string).collect();
                    Cow::Owned(format!("disks {}", sizes.join(", ")))
                };
                let picked = if self.selected == Some(peg) {
                    ", top disk picked up"
                } else {
                    ""
                };
                let hinted = match hint {
                    Some((from, _)) if from == peg => ", hint: move the top disk",
                    Some((_, to)) if to == peg => ", hint: move here",
                    Some(_) | None => "",
                };
                format!("Peg {}: {disks}{picked}{hinted}", peg + 1)
            });
        self.layout = Some(layout);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn click(harness: &mut Harness<'_, HanoiGame>, peg: usize) {
        let pos = harness
            .state()
            .layout
            .expect("laid out")
            .peg_column(peg)
            .center();
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.run();
        harness.drop_at(pos);
        harness.run();
    }

    #[test]
    fn click_a_peg_then_another_moves_the_top_disk() {
        let mut harness = Harness::builder()
            .with_size([700.0, 400.0])
            .build_ui_state(|ui, game: &mut HanoiGame| game.ui(ui), HanoiGame::new(3));
        harness.run();

        click(&mut harness, 0);
        assert_eq!(harness.state().selected, Some(0));
        click(&mut harness, 2);

        assert_eq!(harness.state().game.pegs()[2], [1]);
        assert_eq!(harness.state().selected, None);
    }

    #[test]
    fn hint_shows_until_the_next_move() {
        let mut harness = Harness::builder()
            .with_size([700.0, 400.0])
            .build_ui_state(|ui, game: &mut HanoiGame| game.ui(ui), HanoiGame::new(3));
        harness.run();

        harness.get_by_label("Hint").click();
        harness.run();
        assert!(harness.state().hint.showing(0));
        click(&mut harness, 0);
        click(&mut harness, 2);

        assert!(!harness.state().hint.showing(harness.state().moves()));
    }

    #[test]
    fn illegal_drop_leaves_the_disk_in_place() {
        let mut game = HanoiGame::new(3);
        game.click_peg(0);
        game.click_peg(2);

        game.click_peg(0);
        game.click_peg(2);

        assert_eq!(game.game.pegs()[0], [3, 2]);
        assert_eq!(game.game.moves(), 1);
    }

    #[test]
    fn empty_peg_cannot_be_picked_up() {
        let mut game = HanoiGame::new(4);

        game.click_peg(1);

        assert_eq!(game.selected, None);
    }
}
