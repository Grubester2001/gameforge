//! Go life-and-death problems: Black plays to kill a White group or to make a Black group
//! live, inside a marked area of a 9 x 9 board.
//!
//! The problems are the basic eye shapes (three in a row, bent three, the pyramid four and
//! the bulky five), each to kill and to live. A small exhaustive search checks every move:
//! a kill succeeds when the group is captured, and life when the group is unconditionally
//! alive by Benson's test (it has two eyes the opponent can never fill).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::go::{BLACK, FULL, Go, MoveError, PASS, POINTS, SIZE, WHITE, expand, flood};

/// What Black must do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goal {
    /// Capture the White group.
    Kill,
    /// Make the Black group live.
    Live,
}

/// A problem as drawn in its top-left corner: `X` Black, `O` White, `,` an empty point
/// where moves may be played, and `.` (or a short row) the rest of the board.
struct Diagram {
    goal: Goal,
    rows: &'static [&'static str],
}

/// The problems, in order.
const DIAGRAMS: [Diagram; 8] = [
    Diagram {
        goal: Goal::Kill,
        rows: &[",,,OX", "OOOOX", "XXXXX"],
    },
    Diagram {
        goal: Goal::Live,
        rows: &[",,,XO", "XXXXO", "OOOOO"],
    },
    Diagram {
        goal: Goal::Kill,
        rows: &[",,OX", ",OOX", "OOXX", "XX"],
    },
    Diagram {
        goal: Goal::Live,
        rows: &[",,XO", ",XXO", "XXOO", "OO"],
    },
    Diagram {
        goal: Goal::Kill,
        rows: &[",,,OX", "O,OOX", "OOOXX", "XXXX"],
    },
    Diagram {
        goal: Goal::Live,
        rows: &[",,,XO", "X,XXO", "XXXOO", "OOOO"],
    },
    Diagram {
        goal: Goal::Kill,
        rows: &[",,,OX", ",,OOX", "OOOXX", "XXXX"],
    },
    Diagram {
        goal: Goal::Live,
        rows: &[",,,XO", ",,XXO", "XXXOO", "OOOO"],
    },
];

/// What a tried move did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attempt {
    /// It fails against White's best defense; the board is unchanged.
    Wrong,
    /// It keeps Black winning, and White answered with this move (or [`PASS`]).
    Answered(u8),
    /// It reached the goal: the group is captured, or alive.
    Solved,
}

/// How far the solver has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// Black is to play.
    Playing,
    /// The goal was reached by the solver.
    Solved,
    /// The solution was shown instead.
    Revealed,
}

/// Why a problem could not be opened or a move tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ProblemError {
    /// Problems are numbered from 1 to [`GoProblem::count`].
    #[error("there is no problem number {0}")]
    NoSuchProblem(usize),
    /// Moves are played inside the marked area.
    #[error("play inside the marked area")]
    OutsideArea,
    /// The move breaks a rule of Go, or the problem is over.
    #[error("{0}")]
    Move(#[from] MoveError),
}

/// The stones of `own` that are unconditionally alive by Benson's algorithm: chains that
/// keep at least two regions whose empty points are all their liberties, however the
/// opponent plays.
///
/// # Arguments
///
/// * `own` - The points of the side being tested, one bit per point.
/// * `other` - The opponent's points.
///
/// # Returns
///
/// The points of the living chains (0 if none lives).
#[must_use]
pub fn unconditionally_alive(own: u128, other: u128) -> u128 {
    let empty = !(own | other) & FULL;
    let mut chains = components(own);
    let mut regions = components(!own & FULL);
    loop {
        let before = chains.len();
        chains.retain(|&chain| {
            let liberties = expand(chain) & empty;
            let vital = regions
                .iter()
                .filter(|&&region| expand(chain) & region != 0 && region & empty & !liberties == 0)
                .count();
            vital >= 2
        });
        let living: u128 = chains.iter().fold(0, |all, chain| all | chain);
        // A region next to a chain that has died can be filled from that side.
        regions.retain(|&region| expand(region) & own & !living == 0);
        if chains.len() == before {
            return living;
        }
    }
}

/// The connected groups of points in `set`.
fn components(mut set: u128) -> Vec<u128> {
    let mut groups = Vec::new();
    while set != 0 {
        // `set & set.wrapping_neg()` keeps only the lowest set bit: one seed point.
        let group = flood(set & set.wrapping_neg(), set);
        set &= !group;
        groups.push(group);
    }
    groups
}

/// The point at `row`, `column` of a diagram after `rotation` quarter turns clockwise.
const fn rotate(row: usize, column: usize, rotation: usize) -> usize {
    let last = SIZE - 1;
    let (row, column) = match rotation % 4 {
        0 => (row, column),
        1 => (column, last - row),
        2 => (last - row, last - column),
        _ => (last - column, row),
    };
    row * SIZE + column
}

/// Exhaustive search of a problem: whether Black reaches the goal against any defense.
struct Solver {
    goal: Goal,
    region: u128,
    /// Positions already searched, with the plies left, and whether Black wins.
    memo: HashMap<(Go, u8), bool>,
}

impl Solver {
    fn new(goal: Goal, region: u128) -> Self {
        Self {
            goal,
            region,
            memo: HashMap::new(),
        }
    }

    /// Whether the problem is decided: `Some(true)` once Black has reached the goal,
    /// `Some(false)` once it no longer can.
    fn outcome(&self, go: &Go) -> Option<bool> {
        let (black, white) = (go.stones_of(BLACK), go.stones_of(WHITE));
        match self.goal {
            Goal::Kill if white == 0 => Some(true),
            Goal::Kill if unconditionally_alive(white, black) != 0 => Some(false),
            Goal::Live if unconditionally_alive(black, white) != 0 => Some(true),
            Goal::Live if black == 0 => Some(false),
            Goal::Kill | Goal::Live => None,
        }
    }

    /// The moves the side to move may make: legal points in the area, and for White a pass.
    fn options(&self, go: &Go) -> Vec<u8> {
        let mut moves: Vec<u8> = (0..POINTS)
            .filter(|&point| self.region & (1 << point) != 0)
            .filter_map(|point| u8::try_from(point).ok())
            .filter(|&point| go.is_legal(point))
            .collect();
        if go.to_move() == WHITE {
            moves.push(PASS);
        }
        moves
    }

    /// Whether Black reaches the goal from `go` within `depth` plies, whoever is to move.
    fn black_wins(&mut self, go: Go, depth: u8) -> bool {
        if let Some(decided) = self.outcome(&go) {
            return decided;
        }
        if depth == 0 || go.is_over() {
            return false;
        }
        if let Some(&known) = self.memo.get(&(go, depth)) {
            return known;
        }
        let black_to_move = go.to_move() == BLACK;
        let mut wins = !black_to_move;
        for mv in self.options(&go) {
            let mut next = go;
            if next.place(mv).is_err() {
                continue;
            }
            if self.black_wins(next, depth - 1) == black_to_move {
                wins = black_to_move;
                break;
            }
        }
        self.memo.insert((go, depth), wins);
        wins
    }
}

/// One life-and-death problem being solved. Black is always to play.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoProblem {
    /// The problem's number, from 1.
    number: usize,
    goal: Goal,
    /// Points where moves may be played, one bit per point.
    region: u128,
    go: Go,
    stage: Stage,
    /// Moves tried that were not correct.
    wrong_tries: u32,
    /// The moves played, Black's and White's in turn ([`PASS`] for a pass).
    moves: Vec<u8>,
}

impl GoProblem {
    /// How many problems there are.
    #[must_use]
    pub const fn count() -> usize {
        DIAGRAMS.len()
    }

    /// Open problem `number`, counting from 1. Each is turned to a different corner.
    ///
    /// # Errors
    ///
    /// Returns [`ProblemError::NoSuchProblem`] outside 1 to [`Self::count`].
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::go_problems::{Goal, GoProblem};
    ///
    /// let problem = GoProblem::new(1)?;
    /// assert_eq!(problem.goal(), Goal::Kill);
    /// # Ok::<(), gameforge_core::go_problems::ProblemError>(())
    /// ```
    pub fn new(number: usize) -> Result<Self, ProblemError> {
        let index = number
            .checked_sub(1)
            .filter(|&index| index < DIAGRAMS.len())
            .ok_or(ProblemError::NoSuchProblem(number))?;
        let diagram = &DIAGRAMS[index];
        let (mut black, mut white, mut region) = (0u128, 0u128, 0u128);
        for (row, line) in diagram.rows.iter().enumerate() {
            for (column, symbol) in line.chars().enumerate() {
                let point = 1u128 << rotate(row, column, index);
                match symbol {
                    'X' => black |= point,
                    'O' => white |= point,
                    ',' => region |= point,
                    _ => {}
                }
            }
        }
        Ok(Self {
            number,
            goal: diagram.goal,
            region,
            go: Go::from_stones(black, white),
            stage: Stage::Playing,
            wrong_tries: 0,
            moves: Vec::new(),
        })
    }

    /// The problem's number, from 1.
    #[must_use]
    pub const fn number(&self) -> usize {
        self.number
    }

    /// What Black must do.
    #[must_use]
    pub const fn goal(&self) -> Goal {
        self.goal
    }

    /// The board.
    #[must_use]
    pub const fn go(&self) -> &Go {
        &self.go
    }

    /// Whether `point` is inside the area where moves may be played.
    #[must_use]
    pub const fn in_area(&self, point: usize) -> bool {
        point < POINTS && self.region & (1 << point) != 0
    }

    /// How far the solver has got.
    #[must_use]
    pub const fn stage(&self) -> Stage {
        self.stage
    }

    /// Moves tried that were not correct.
    #[must_use]
    pub const fn wrong_tries(&self) -> u32 {
        self.wrong_tries
    }

    /// The moves played, Black's and White's in turn.
    #[must_use]
    pub fn moves(&self) -> &[u8] {
        &self.moves
    }

    /// Whether the problem is over, solved or revealed.
    #[must_use]
    pub const fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Solved | Stage::Revealed)
    }

    /// Plies the search looks ahead: enough to fill the area twice over, with passes.
    fn depth(&self) -> u8 {
        let empty = self.region & !(self.go.stones_of(BLACK) | self.go.stones_of(WHITE));
        u8::try_from(empty.count_ones() * 2 + 4).unwrap_or(u8::MAX)
    }

    fn solver(&self) -> Solver {
        Solver::new(self.goal, self.region)
    }

    /// Black's moves that keep the goal within reach, best first: an immediate success,
    /// then the others.
    fn winning_moves(&self, solver: &mut Solver) -> Vec<u8> {
        let depth = self.depth();
        let mut moves: Vec<(bool, u8)> = solver
            .options(&self.go)
            .into_iter()
            .filter_map(|mv| {
                let mut next = self.go;
                next.place(mv).ok()?;
                let done = solver.outcome(&next) == Some(true);
                (done || solver.black_wins(next, depth)).then_some((!done, mv))
            })
            .collect();
        moves.sort_unstable();
        moves.into_iter().map(|(_, mv)| mv).collect()
    }

    /// Try `point` for Black. A correct move is answered at once with White's toughest
    /// defense: the reply leaving Black the fewest correct moves.
    ///
    /// # Errors
    ///
    /// Returns [`ProblemError::OutsideArea`] for a point outside the area, or
    /// [`ProblemError::Move`] for an illegal move or once the problem is over.
    pub fn try_move(&mut self, point: u8) -> Result<Attempt, ProblemError> {
        if self.is_over() {
            return Err(MoveError::GameOver.into());
        }
        if !self.in_area(usize::from(point)) {
            return Err(ProblemError::OutsideArea);
        }
        let mut next = self.go;
        next.place(point)?;
        let mut solver = self.solver();
        if solver.outcome(&next) == Some(true) {
            self.go = next;
            self.moves.push(point);
            self.stage = Stage::Solved;
            return Ok(Attempt::Solved);
        }
        if !solver.black_wins(next, self.depth()) {
            self.wrong_tries += 1;
            return Ok(Attempt::Wrong);
        }
        self.go = next;
        self.moves.push(point);
        let reply = self.toughest_reply(&mut solver);
        // The reply comes from the legal options, so placing it succeeds.
        self.go.place(reply)?;
        self.moves.push(reply);
        if solver.outcome(&self.go) == Some(true) {
            self.stage = Stage::Solved;
        }
        Ok(Attempt::Answered(reply))
    }

    /// White's reply that leaves Black the fewest correct moves; a pass when nothing better.
    fn toughest_reply(&self, solver: &mut Solver) -> u8 {
        let mut best = (usize::MAX, PASS);
        for reply in solver.options(&self.go) {
            let mut after = self.clone();
            if after.go.place(reply).is_err() {
                continue;
            }
            let answers = after.winning_moves(solver).len();
            // Prefer a real move to a pass when they resist equally.
            if answers < best.0 || (answers == best.0 && best.1 == PASS) {
                best = (answers, reply);
            }
        }
        best.1
    }

    /// The next correct move for Black, or `None` once the problem is over.
    #[must_use]
    pub fn solution_move(&self) -> Option<u8> {
        if self.is_over() {
            return None;
        }
        self.winning_moves(&mut self.solver()).first().copied()
    }

    /// Give up: play out the rest of the solution and mark the problem revealed.
    pub fn reveal(&mut self) {
        // Each correct move fills a point, so the area bounds the number of moves.
        for _ in 0..POINTS {
            let Some(mv) = self.solution_move() else {
                break;
            };
            if self.try_move(mv).is_err() {
                break;
            }
        }
        if self.stage == Stage::Solved {
            self.stage = Stage::Revealed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_problem_is_open_at_the_start_and_has_a_correct_move() {
        for number in 1..=GoProblem::count() {
            let problem = GoProblem::new(number).expect("valid problem");
            let mut solver = problem.solver();

            assert_eq!(solver.outcome(problem.go()), None, "problem {number}");
            let winning = problem.winning_moves(&mut solver);
            assert!(!winning.is_empty(), "problem {number} has no solution");
            assert!(
                winning.len() < solver.options(problem.go()).len(),
                "problem {number}: every move wins"
            );
        }
    }

    #[test]
    fn two_eyes_live_unconditionally_and_one_eye_does_not() {
        // A black group on the top edge with eyes at A9 and C9, walled in by White.
        let two_eyes = GoProblem::new(2).expect("problem 2");
        let mut alive = two_eyes.clone();
        let middle = alive.solution_move().expect("the vital point");

        assert_eq!(alive.try_move(middle), Ok(Attempt::Solved));
        let (black, white) = (alive.go().stones_of(BLACK), alive.go().stones_of(WHITE));
        assert_ne!(unconditionally_alive(black, white), 0);
        assert_eq!(
            unconditionally_alive(white, black),
            0,
            "the wall has no eyes"
        );
    }

    #[test]
    fn killing_plays_through_to_the_capture() {
        let mut problem = GoProblem::new(1).expect("problem 1");

        problem.reveal();

        assert_eq!(problem.stage(), Stage::Revealed);
        assert_eq!(problem.go().stones_of(WHITE), 0);
    }

    #[test]
    fn wrong_moves_are_counted_and_outside_moves_refused() {
        let mut problem = GoProblem::new(1).expect("problem 1");
        let correct = problem.solution_move().expect("a solution");
        let wrong = (0..POINTS)
            .filter(|&point| problem.in_area(point))
            .filter_map(|point| u8::try_from(point).ok())
            .find(|&point| point != correct)
            .expect("another point");

        assert_eq!(problem.try_move(wrong), Ok(Attempt::Wrong));
        assert_eq!(problem.wrong_tries(), 1);
        assert_eq!(problem.moves(), []);
        let outside = (0..POINTS)
            .find(|&point| !problem.in_area(point) && problem.go().stone(point).is_none())
            .and_then(|point| u8::try_from(point).ok())
            .expect("an empty point outside");
        assert_eq!(problem.try_move(outside), Err(ProblemError::OutsideArea));
    }

    #[test]
    fn problems_turn_to_each_corner() {
        let corners: Vec<usize> = (1..=4)
            .map(|number| {
                let problem = GoProblem::new(number).expect("problem");
                (0..POINTS)
                    .find(|&point| problem.in_area(point))
                    .expect("an area")
            })
            .collect();

        assert_eq!(corners[0], 0, "top left");
        assert!(corners[1] % SIZE >= SIZE - 3, "top right");
        assert!(corners[2] / SIZE >= SIZE - 3, "bottom");
    }
}
