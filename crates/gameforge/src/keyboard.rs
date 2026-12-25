//! Keyboard play for boards and tables: arrow keys move a highlight between the spots a game
//! can be clicked, Enter or Space clicks the highlighted spot, and F does what a right-click
//! does (such as flagging a mine).
//!
//! A game lists its clickable spots each frame and asks [`KeyCursor::press`] where the
//! player pressed, whether with the mouse or the keyboard, so both share one code path.

use eframe::egui::{
    AsIdSalt, Color32, Key, Modifiers, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, vec2,
};
use serde::{Deserialize, Serialize};

/// Border of the keyboard highlight.
const CURSOR_COLOR: Color32 = Color32::from_rgb(64, 196, 255);

/// A press on the board from the mouse or the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Press {
    /// Where the press landed.
    pub pos: Pos2,
    /// Whether it was the secondary action: a right-click, or F on the keyboard.
    pub secondary: bool,
}

/// Give `rect` a node for screen readers, described by `info` (only called while a screen
/// reader or a test asks). The node only senses hovering, so clicks reach what lies below.
///
/// # Arguments
///
/// * `ui` - Where the region is.
/// * `rect` - The region on screen.
/// * `salt` - Tells this region apart from the others in `ui`, such as `("spot", 3)`.
/// * `info` - The node's role and text.
pub fn label_region(ui: &Ui, rect: Rect, salt: impl AsIdSalt, info: impl Fn() -> WidgetInfo) {
    ui.interact(rect, ui.scope_id().with(salt), Sense::hover())
        .widget_info(info);
}

/// The keyboard highlight on one board.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCursor {
    /// Index of the highlighted spot, once the keyboard has been used.
    target: Option<usize>,
}

/// The arrow keys with the direction each one moves on screen (y grows downward).
const ARROWS: [(Key, Vec2); 4] = [
    (Key::ArrowLeft, vec2(-1.0, 0.0)),
    (Key::ArrowRight, vec2(1.0, 0.0)),
    (Key::ArrowUp, vec2(0.0, -1.0)),
    (Key::ArrowDown, vec2(0.0, 1.0)),
];

/// The spot to move to from `from` in `direction`: the nearest one ahead, preferring spots
/// in line over ones off to the side.
fn step(targets: &[Pos2], from: usize, direction: Vec2) -> Option<usize> {
    let origin = targets.get(from)?;
    targets
        .iter()
        .enumerate()
        .filter_map(|(index, &spot)| {
            let offset = spot - *origin;
            let ahead = offset.dot(direction);
            // Half a point ahead or less is beside, not ahead.
            (ahead > 0.5).then(|| {
                let aside = (offset - direction * ahead).length();
                (index, ahead + aside * 2.0)
            })
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

impl KeyCursor {
    /// Where the player pressed this frame: a click on `response`, or a key on the
    /// highlighted spot among `targets`.
    ///
    /// Arrow keys move the highlight (the first press shows it on the first spot). Keys are
    /// ignored while a widget such as a button has keyboard focus, so Tab and Enter keep
    /// working there.
    ///
    /// # Arguments
    ///
    /// * `ui` - Supplies the keyboard input.
    /// * `response` - The board's response, for mouse clicks.
    /// * `targets` - Every spot that does something when clicked, in a stable order.
    pub fn press(&mut self, ui: &Ui, response: &Response, targets: &[Pos2]) -> Option<Press> {
        if let Some(pos) = response.interact_pointer_pos()
            && (response.clicked() || response.secondary_clicked())
        {
            // A mouse player does not need the highlight.
            self.target = None;
            return Some(Press {
                pos,
                secondary: response.secondary_clicked(),
            });
        }
        self.keyboard(ui, targets)
    }

    /// Keyboard moves and presses alone, for a board that reads the mouse itself (such as
    /// one painted by dragging). Ignored while a widget has focus.
    ///
    /// # Arguments
    ///
    /// * `ui` - Supplies the keyboard input.
    /// * `targets` - Every spot that does something when pressed, in a stable order.
    pub fn keyboard(&mut self, ui: &Ui, targets: &[Pos2]) -> Option<Press> {
        if targets.is_empty() || ui.memory(|memory| memory.focused().is_some()) {
            return None;
        }
        // A hand that shrank may leave the highlight past the end.
        if let Some(target) = self.target {
            self.target = Some(target.min(targets.len() - 1));
        }
        let (moves, primary, secondary) = ui.input_mut(|input| {
            let moves: Vec<Vec2> = ARROWS
                .iter()
                .filter(|(key, _)| input.consume_key(Modifiers::NONE, *key))
                .map(|&(_, direction)| direction)
                .collect();
            let primary = input.consume_key(Modifiers::NONE, Key::Enter)
                | input.consume_key(Modifiers::NONE, Key::Space);
            let secondary = input.consume_key(Modifiers::NONE, Key::F);
            (moves, primary, secondary)
        });
        for direction in moves {
            self.target = match self.target {
                None => Some(0),
                Some(from) => Some(step(targets, from, direction).unwrap_or(from)),
            };
        }
        let pos = targets[self.target?];
        (primary || secondary).then_some(Press {
            pos,
            secondary: secondary && !primary,
        })
    }

    /// The highlighted spot, if the keyboard is in use.
    #[must_use]
    pub fn spot(&self, targets: &[Pos2]) -> Option<Pos2> {
        targets.get(self.target?).copied()
    }

    /// Outline the highlighted spot with a square of side `size`, and give every spot a
    /// node for screen readers, read out as `describe(index)` and marked selected under the
    /// highlight. The nodes only sense hovering, so clicks still reach the board below.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `targets` - The spots, as given to [`Self::press`].
    /// * `size` - Side of the square around each spot.
    /// * `describe` - What is at a spot, such as "E5, open water". It is only called while
    ///   a screen reader (or a test) asks, so building the text costs nothing otherwise.
    pub fn paint(&self, ui: &Ui, targets: &[Pos2], size: f32, describe: impl Fn(usize) -> String) {
        for (index, &spot) in targets.iter().enumerate() {
            let rect = Rect::from_center_size(spot, Vec2::splat(size));
            let selected = self.target == Some(index);
            label_region(ui, rect, ("spot", index), || {
                WidgetInfo::selected(Role::Cell, true, selected, describe(index))
            });
        }
        if let Some(spot) = self.spot(targets) {
            ui.painter().rect_stroke(
                Rect::from_center_size(spot, Vec2::splat(size)),
                4.0,
                Stroke::new(3.0, CURSOR_COLOR),
                StrokeKind::Middle,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Toggled;
    use eframe::egui::{Sense, pos2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;

    /// A 3 x 2 grid of spots 10 points apart.
    fn grid() -> Vec<Pos2> {
        (0..2_u8)
            .flat_map(|row| {
                (0..3_u8).map(move |column| pos2(f32::from(column) * 10.0, f32::from(row) * 10.0))
            })
            .collect()
    }

    #[test]
    fn steps_go_to_the_nearest_spot_in_line() {
        let spots = grid();

        assert_eq!(step(&spots, 0, vec2(1.0, 0.0)), Some(1));
        assert_eq!(step(&spots, 1, vec2(0.0, 1.0)), Some(4));
        assert_eq!(step(&spots, 3, vec2(-1.0, 0.0)), None);
        assert_eq!(step(&spots, 2, vec2(-1.0, 0.0)), Some(1));
    }

    #[derive(Default)]
    struct Board {
        cursor: KeyCursor,
        presses: Vec<Press>,
    }

    fn harness() -> Harness<'static, Board> {
        Harness::builder().with_size([200.0, 200.0]).build_ui_state(
            |ui, board: &mut Board| {
                let response = ui.allocate_rect(ui.max_rect(), Sense::click());
                if let Some(press) = board.cursor.press(ui, &response, &grid()) {
                    board.presses.push(press);
                }
                board
                    .cursor
                    .paint(ui, &grid(), 8.0, |index| format!("Spot {index}"));
            },
            Board::default(),
        )
    }

    #[test]
    fn arrows_move_and_enter_or_f_press() {
        let mut harness = harness();
        harness.run();

        for key in [
            Key::ArrowDown,
            Key::ArrowRight,
            Key::ArrowRight,
            Key::Enter,
            Key::F,
        ] {
            harness.key_press(key);
            harness.run();
        }

        let presses = &harness.state().presses;
        assert_eq!(
            presses,
            &[
                Press {
                    pos: pos2(20.0, 0.0),
                    secondary: false
                },
                Press {
                    pos: pos2(20.0, 0.0),
                    secondary: true
                }
            ]
        );
        assert_eq!(harness.state().cursor.spot(&grid()), Some(pos2(20.0, 0.0)));
    }

    #[test]
    fn keys_do_nothing_before_the_cursor_appears() {
        let mut harness = harness();
        harness.run();

        harness.key_press(Key::Enter);
        harness.run();

        assert_eq!(harness.state().presses, []);
    }

    #[test]
    fn every_spot_has_a_label_and_the_highlighted_one_is_selected() {
        let selected = |harness: &Harness<'_, Board>, label: &str| {
            // egui reports a selected node to screen readers as toggled on.
            harness.get_by_label(label).accesskit_node().toggled() == Some(Toggled::True)
        };
        let mut harness = harness();
        harness.run();
        assert!(!selected(&harness, "Spot 4"));

        // The first arrow shows the highlight on the first spot; the next one moves it.
        for key in [Key::ArrowDown, Key::ArrowRight] {
            harness.key_press(key);
            harness.run();
        }

        assert!(!selected(&harness, "Spot 0"));
        assert!(selected(&harness, "Spot 1"));
    }
}
