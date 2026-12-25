//! The Go course: placing stones, liberties and capture, atari, the edge, the suicide and
//! ko rules, two eyes, and territory.
//!
//! The learner always plays Black. Positions are drawn as rows from the top of the board:
//! `X` a black stone, `O` a white stone, anything else (or a short row) an empty point.

use super::{Course, Step};
use crate::go::{BLACK, Go, PASS, SIZE, WHITE, components, expand};
use crate::go_problems::unconditionally_alive;

/// What a Go step's move must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// Any legal stone.
    Anywhere,
    /// Capture at least one white stone.
    Capture,
    /// Leave a white group with one liberty.
    Atari,
    /// Leave every black group with at least two liberties.
    Escape,
    /// Make a black group alive for good: two eyes.
    Live,
    /// Play on one of these points.
    At(&'static [u8]),
}

/// The point at `row` and `column`, counted from the top left.
const fn point(row: usize, column: usize) -> u8 {
    // Points are below 81, so they fit in a byte.
    #[allow(clippy::cast_possible_truncation)]
    let point = (row * SIZE + column) as u8;
    point
}

/// The steps of the Go course.
const STEPS: &[Step<&[&str], Goal>] = &[
    Step {
        title: "Placing stones",
        text: "Go is played on the points where the lines cross, not in the squares. Black \
               plays first, then the players take turns placing one stone each. Stones never \
               move once placed.",
        task: "Place a black stone on any empty point",
        setup: &[],
        goal: Goal::Anywhere,
        done: "Right! The goal is to surround more of the board than your opponent.",
    },
    Step {
        title: "Liberties",
        text: "The empty points right beside a stone, up, down, left and right, are its \
               liberties. A stone whose last liberty is filled is captured and taken off \
               the board. This white stone has one liberty left.",
        task: "Capture the white stone",
        setup: &["", "", "", "....X", "...XO", "....X"],
        goal: Goal::Capture,
        done: "Right! A captured stone counts as a point for you.",
    },
    Step {
        title: "Capturing a group",
        text: "Stones of one color that touch along the lines form a group and share their \
               liberties. A group is captured all at once, when its last shared liberty is \
               filled.",
        task: "Capture both white stones",
        setup: &["", "", "", "...XX", "..XOO", "...XX"],
        goal: Goal::Capture,
        done: "Right! Two stones captured with one move.",
    },
    Step {
        title: "Atari",
        text: "A group with only one liberty left is in atari: it can be captured on the \
               next move. This white stone has two liberties.",
        task: "Put the white stone in atari",
        setup: &["", "", "", "....X", "...XO"],
        goal: Goal::Atari,
        done: "Right! White must run away now, or lose the stone.",
    },
    Step {
        title: "Running away",
        text: "Now your stone is in atari. Adding a stone to a group gives it the new \
               stone's liberties too, so extending can save it.",
        task: "Save your stone",
        setup: &["", "", "", "....O", "...OX", "....O"],
        goal: Goal::Escape,
        done: "Right! Your group has three liberties again.",
    },
    Step {
        title: "Edges and corners",
        text: "Stones on the edge have fewer liberties: three on a side, two in a corner. \
               That makes them easier to capture. This corner stone has one liberty left.",
        task: "Capture the stone in the corner",
        setup: &["OX"],
        goal: Goal::Capture,
        done: "Right! The edge of the board works like a wall of stones.",
    },
    Step {
        title: "No suicide",
        text: "You may not place a stone where it would have no liberties, unless it \
               captures. Capturing frees points, which become its liberties. The empty point \
               in the middle looks forbidden, but playing there takes all four white stones.",
        task: "Play inside White's shape and capture",
        setup: &["", "", "....X", "...XOX", "..XO.OX", "...XOX", "....X"],
        goal: Goal::Capture,
        done: "Right! The capture gave your stone four liberties.",
    },
    Step {
        title: "Ko",
        text: "Black can take one white stone here. Afterwards White could take back the \
               same way, and the two could repeat forever. So the rule of ko says a single \
               stone just captured like this may not be taken back at once: White must play \
               somewhere else first.",
        task: "Capture the white stone",
        setup: &["", "", "", "....XO", "...XO.O", "....XO"],
        goal: Goal::Capture,
        done: "Right! White may not recapture on the very next move.",
    },
    Step {
        title: "Two eyes",
        text: "An eye is an empty point surrounded by one group. White can never fill both \
               of two separate eyes, because each stone played there would have no \
               liberties, so a group with two eyes can never be captured. This group has a \
               space of three points: one stone in the right place splits it in two.",
        task: "Make two eyes",
        setup: &["...XO", "XXXXO", "OOOOO"],
        goal: Goal::Live,
        done: "Right! Two eyes: this group lives for good, however White plays.",
    },
    Step {
        title: "Territory",
        text: "The game ends when both players pass in a row. Each side scores its stones on \
               the board plus the empty points it surrounds alone; White adds a few points \
               for moving second. Your wall has one gap.",
        task: "Close the gap to wall in the corner",
        setup: &["...X", "...X..O", "...X", "XX.X", "..O"],
        goal: Goal::At(&[point(3, 2)]),
        done: "Right! Nine empty points are yours. That is all you need to play a full game.",
    },
];

/// The stones a diagram shows: black, then white, one bit per point.
fn stones(rows: &[&str]) -> (u128, u128) {
    let (mut black, mut white) = (0, 0);
    for (row, line) in rows.iter().enumerate() {
        for (column, symbol) in line.chars().enumerate() {
            let bit = 1u128 << (row * SIZE + column);
            match symbol {
                'X' => black |= bit,
                'O' => white |= bit,
                _ => {}
            }
        }
    }
    (black, white)
}

/// The fewest liberties among the groups of `side` (`u32::MAX` if it has none).
fn fewest_liberties(go: &Go, side: usize) -> u32 {
    let empty = !(go.stones_of(BLACK) | go.stones_of(WHITE));
    components(go.stones_of(side))
        .into_iter()
        .map(|group| (expand(group) & empty).count_ones())
        .min()
        .unwrap_or(u32::MAX)
}

impl Course for Go {
    type Move = u8;
    type Setup = &'static [&'static str];
    type Goal = Goal;

    const STEPS: &'static [Step<&'static [&'static str], Goal>] = STEPS;

    fn set_up(setup: &&'static [&'static str]) -> Self {
        let (black, white) = stones(setup);
        Self::from_stones(black, white)
    }

    fn legal_moves(&self) -> Vec<u8> {
        // The points are numbered 0 to 80, and `PASS` is 81.
        (0..PASS).filter(|&point| self.is_legal(point)).collect()
    }

    fn meets(&self, goal: Goal, mv: u8) -> bool {
        let mut after = *self;
        if after.place(mv).is_err() {
            return false;
        }
        match goal {
            Goal::Anywhere => true,
            Goal::Capture => after.captures(BLACK) > self.captures(BLACK),
            Goal::Atari => fewest_liberties(&after, WHITE) == 1,
            Goal::Escape => fewest_liberties(&after, BLACK) >= 2,
            Goal::Live => {
                unconditionally_alive(after.stones_of(BLACK), after.stones_of(WHITE)) != 0
            }
            Goal::At(points) => points.contains(&mv),
        }
    }

    fn play(&mut self, mv: u8) {
        // `legal_moves` offered the move, so the board accepts it.
        let played = self.place(mv);
        debug_assert!(played.is_ok(), "a legal lesson move was refused");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::go::MoveError;
    use crate::lessons::{Lesson, LessonError, Stage};

    type GoLesson = Lesson<Go>;

    #[test]
    fn every_step_can_be_done_and_its_move_meets_the_goal() -> Result<(), LessonError> {
        for number in 1..=GoLesson::count() {
            let mut lesson = GoLesson::new(number)?;
            let mv = lesson.solution_move().expect("every step has a right move");

            assert!(lesson.try_move(mv)?, "step {number}");
            assert_eq!(lesson.stage(), Stage::Done);
        }
        Ok(())
    }

    #[test]
    fn every_step_but_the_first_has_wrong_moves() -> Result<(), LessonError> {
        let mut free = Vec::new();
        for number in 1..=GoLesson::count() {
            let lesson = GoLesson::new(number)?;
            let goal = lesson.step().goal;
            if lesson
                .legal_moves()
                .iter()
                .all(|&mv| lesson.board().meets(goal, mv))
            {
                free.push(lesson.step().title);
            }
        }

        assert_eq!(free, ["Placing stones"]);
        Ok(())
    }

    #[test]
    fn the_answers_are_the_expected_points() -> Result<(), LessonError> {
        let answers = |number| -> Result<Vec<u8>, LessonError> {
            let lesson = GoLesson::new(number)?;
            let goal = lesson.step().goal;
            Ok(lesson
                .legal_moves()
                .into_iter()
                .filter(|&mv| lesson.board().meets(goal, mv))
                .collect())
        };

        assert_eq!(answers(2)?, [point(4, 5)]);
        assert_eq!(answers(4)?, [point(4, 5), point(5, 4)]);
        assert_eq!(answers(5)?, [point(4, 5)]);
        assert_eq!(answers(6)?, [point(1, 0)]);
        assert_eq!(answers(7)?, [point(4, 4)]);
        assert_eq!(answers(9)?, [point(0, 1)]);
        Ok(())
    }

    #[test]
    fn the_ko_step_leaves_white_unable_to_retake() -> Result<(), LessonError> {
        let mut lesson = GoLesson::new(8)?;

        assert!(lesson.try_move(point(4, 5))?);

        let mut board = *lesson.board();
        assert_eq!(board.place(point(4, 4)), Err(MoveError::Ko));
        Ok(())
    }
}
