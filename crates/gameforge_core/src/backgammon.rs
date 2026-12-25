//! Backgammon: dice, hitting and the bar, bearing off, gammons and an optional doubling
//! cube, with a computer player that looks ahead over the opponent's dice.
//!
//! Points are numbered 0 to 23. White (player 0) moves from 23 toward 0 and bears off from
//! its home board, points 0 to 5; Black (player 1) moves the other way, home on 18 to 23.
//! The rules work in each player's own frame ("relative" points, 0 being the player's
//! 1-point), so every rule is written once for both colors.

use std::collections::HashSet;

use rand::seq::IndexedRandom;
use rand::{Rng, RngExt};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ai::Difficulty;

/// Points on the board.
pub const POINTS: usize = 24;
/// Checkers per player.
pub const CHECKERS: u8 = 15;
/// Largest value of the doubling cube.
pub const MAX_CUBE: u32 = 64;

/// Where a checker is: on the bar, on a point (0 to 23), or borne off.
///
/// The derived ordering (bar, points, off) only serves to sort steps.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum Spot {
    /// Hit and waiting to re-enter.
    #[default]
    Bar,
    /// On a point, numbered 0 to 23.
    Point(u8),
    /// Borne off: out of play for good.
    Off,
}

/// One checker moved by one die.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Step {
    /// Where the checker starts.
    pub from: Spot,
    /// Where it ends.
    pub to: Spot,
    /// The die it uses.
    pub die: u8,
}

/// A whole turn: up to four steps (four only with doubles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Play {
    steps: [Step; 4],
    len: u8,
}

impl Play {
    /// The steps in order.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps[..usize::from(self.len)]
    }

    fn push(&mut self, step: Step) {
        self.steps[usize::from(self.len)] = step;
        self.len += 1;
    }

    fn pop(&mut self) {
        self.len -= 1;
    }
}

/// Point index of relative point `rel` (0 is the player's 1-point) for `player`.
const fn absolute(player: u8, rel: usize) -> usize {
    if player == 0 { rel } else { POINTS - 1 - rel }
}

/// The checkers on the board, on the bar and borne off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Board {
    /// Checkers per point: positive for White, negative for Black.
    points: [i8; POINTS],
    bar: [u8; 2],
    off: [u8; 2],
}

impl Default for Board {
    /// The standard starting position.
    fn default() -> Self {
        let mut points = [0i8; POINTS];
        for (rel, count) in [(23, 2), (12, 5), (7, 3), (5, 5)] {
            points[absolute(0, rel)] = count;
            points[absolute(1, rel)] = -count;
        }
        Self {
            points,
            bar: [0; 2],
            off: [0; 2],
        }
    }
}

impl Board {
    /// Checkers `player` has on point `point` (0 to 23).
    #[must_use]
    pub fn count(&self, player: u8, point: usize) -> u8 {
        let value = self.points[point];
        if (player == 0 && value > 0) || (player == 1 && value < 0) {
            value.unsigned_abs()
        } else {
            0
        }
    }

    /// The owner and number of checkers on `point`, if any.
    #[must_use]
    pub fn checkers(&self, point: usize) -> Option<(u8, u8)> {
        let value = self.points[point];
        (value != 0).then(|| (u8::from(value < 0), value.unsigned_abs()))
    }

    /// `player`'s checkers on the bar.
    #[must_use]
    pub fn bar(&self, player: u8) -> u8 {
        self.bar[usize::from(player)]
    }

    /// `player`'s checkers borne off.
    #[must_use]
    pub fn off(&self, player: u8) -> u8 {
        self.off[usize::from(player)]
    }

    /// Pips `player` needs to bear everything off: each checker's distance from off.
    #[must_use]
    pub fn pip_count(&self, player: u8) -> u32 {
        let board: u32 = (0..POINTS)
            .map(|rel| {
                u32::from(self.count(player, absolute(player, rel)))
                    * u32::try_from(rel + 1).unwrap_or(0)
            })
            .sum();
        board + 25 * u32::from(self.bar(player))
    }

    /// `player`'s relative point farthest from home, or `None` if all are off. The bar
    /// counts as 24.
    fn rearmost(&self, player: u8) -> Option<usize> {
        if self.bar(player) > 0 {
            return Some(POINTS);
        }
        (0..POINTS)
            .rev()
            .find(|&rel| self.count(player, absolute(player, rel)) > 0)
    }

    /// Single steps `player` can make with `die`, appended to `out`.
    fn steps_for_die(&self, player: u8, die: u8, out: &mut Vec<Step>) {
        let distance = usize::from(die);
        let open = |point: usize| self.count(1 - player, point) <= 1;
        let to_point = |point: usize| Spot::Point(u8::try_from(point).unwrap_or(0));
        if self.bar(player) > 0 {
            let target = absolute(player, POINTS - distance);
            if open(target) {
                out.push(Step {
                    from: Spot::Bar,
                    to: to_point(target),
                    die,
                });
            }
            return;
        }
        let rearmost = self.rearmost(player);
        let home = rearmost.is_none_or(|rel| rel < 6);
        for rel in 0..POINTS {
            let point = absolute(player, rel);
            if self.count(player, point) == 0 {
                continue;
            }
            let from = to_point(point);
            if rel >= distance {
                let target = absolute(player, rel - distance);
                if open(target) {
                    out.push(Step {
                        from,
                        to: to_point(target),
                        die,
                    });
                }
            } else if home && (rel + 1 == distance || rearmost == Some(rel)) {
                // Exactly off, or a larger die from the rearmost checker.
                out.push(Step {
                    from,
                    to: Spot::Off,
                    die,
                });
            }
        }
    }

    fn add(&mut self, player: u8, point: usize) {
        self.points[point] += if player == 0 { 1 } else { -1 };
    }

    /// Move a checker for `player`, hitting a lone opposing checker on the target point.
    /// The step must be legal.
    fn apply(&mut self, player: u8, step: Step) {
        match step.from {
            Spot::Bar => self.bar[usize::from(player)] -= 1,
            Spot::Point(point) => {
                self.points[usize::from(point)] -= if player == 0 { 1 } else { -1 }
            }
            Spot::Off => {}
        }
        match step.to {
            Spot::Off => self.off[usize::from(player)] += 1,
            Spot::Point(point) => {
                let point = usize::from(point);
                if self.count(1 - player, point) == 1 {
                    self.points[point] = 0;
                    self.bar[usize::from(1 - player)] += 1;
                }
                self.add(player, point);
            }
            Spot::Bar => {}
        }
    }

    /// Depth-first search of every order of `dice`, collecting the plays where no further
    /// die can be used.
    fn extend(&self, player: u8, dice: &[u8], current: &mut Play, out: &mut Vec<Play>) {
        let mut moved = false;
        if let Some((&die, rest)) = dice.split_first() {
            let mut steps = Vec::with_capacity(16);
            self.steps_for_die(player, die, &mut steps);
            for step in steps {
                moved = true;
                let mut next = *self;
                next.apply(player, step);
                current.push(step);
                next.extend(player, rest, current, out);
                current.pop();
            }
        }
        if !moved {
            out.push(*current);
        }
    }

    /// Every legal play for `player` with `dice`: as many dice as possible must be used,
    /// and if only one of two different dice can be, the larger one when possible.
    ///
    /// The list holds every order of the steps, so a play being entered one step at a
    /// time can be matched against it. It is empty when no die can be used.
    #[must_use]
    pub fn plays(&self, player: u8, dice: [u8; 2]) -> Vec<Play> {
        let mut plays = Vec::new();
        let mut current = Play::default();
        if dice[0] == dice[1] {
            self.extend(player, &[dice[0]; 4], &mut current, &mut plays);
        } else {
            self.extend(player, &dice, &mut current, &mut plays);
            self.extend(player, &[dice[1], dice[0]], &mut current, &mut plays);
        }
        let longest = plays.iter().map(|play| play.len).max().unwrap_or(0);
        plays.retain(|play| play.len == longest);
        if longest == 1 && dice[0] != dice[1] {
            let larger = dice[0].max(dice[1]);
            if plays.iter().any(|play| play.steps[0].die == larger) {
                plays.retain(|play| play.steps[0].die == larger);
            }
        }
        if longest == 0 {
            plays.clear();
        }
        plays
    }

    /// The distinct positions `player` can reach with `dice`, each with one play reaching
    /// it. A single "no move" entry when nothing can be played.
    fn outcomes(&self, player: u8, dice: [u8; 2]) -> Vec<(Play, Self)> {
        let plays = self.plays(player, dice);
        if plays.is_empty() {
            return vec![(Play::default(), *self)];
        }
        let mut seen = HashSet::with_capacity(plays.len());
        plays
            .into_iter()
            .filter_map(|play| {
                let mut board = *self;
                for &step in play.steps() {
                    board.apply(player, step);
                }
                seen.insert(board).then_some((play, board))
            })
            .collect()
    }

    /// Heuristic value of the position for `player`, who has just moved, in roughly pips:
    /// the race, plus each side's made points, primes and anchors, minus blots that can be
    /// hit. Mostly antisymmetric, so the opponent's view is close to the negative.
    fn evaluate(&self, player: u8) -> f32 {
        let opponent = 1 - player;
        #[allow(clippy::cast_precision_loss)] // pip counts are at most a few hundred
        let race = self.pip_count(opponent) as f32 - self.pip_count(player) as f32;
        let off_bonus = 2.0 * (f32::from(self.off(player)) - f32::from(self.off(opponent)));
        if !self.in_contact(player) {
            return race + off_bonus;
        }
        // The player who just moved leaves blots for the opponent's next roll; the
        // opponent's own blots are less of a risk, since it moves first and can cover them.
        race + off_bonus + self.side_score(player, 1.0) - self.side_score(opponent, 0.5)
    }

    /// Whether the two sides can still hit each other. In `player`'s frame its own
    /// checkers move down and the opponent's up, so they are in contact while its
    /// rearmost checker is above the opponent's rearmost.
    fn in_contact(&self, player: u8) -> bool {
        let opponent_lowest = self
            .rearmost(1 - player)
            .map(|rel| POINTS - 1 - rel.min(POINTS - 1));
        match (self.rearmost(player), opponent_lowest) {
            (Some(own), Some(theirs)) => own > theirs || self.bar(1 - player) > 0,
            _ => false,
        }
    }

    /// `player`'s position apart from the race: made points, primes and pressure on
    /// checkers on the bar, minus `blot_weight` times the expected loss from blots the
    /// opponent can hit.
    fn side_score(&self, player: u8, blot_weight: f32) -> f32 {
        let opponent = 1 - player;
        // Opponent checkers by relative point in this player's frame; the bar is -1.
        let attackers: Vec<i32> = (0..POINTS)
            .filter(|&rel| self.count(opponent, absolute(player, rel)) > 0)
            .map(|rel| i32::try_from(rel).unwrap_or(0))
            .chain((self.bar(opponent) > 0).then_some(-1))
            .collect();
        let mut score = 0.0;
        let mut prime = 0u8;
        for rel in 0..POINTS {
            let count = self.count(player, absolute(player, rel));
            if count >= 2 {
                prime += 1;
                score += match rel {
                    0..=5 => 4.0,
                    6..=8 => 2.5,
                    18.. => 2.0,
                    _ => 1.0,
                };
                if prime >= 3 {
                    score += f32::from(prime);
                }
            } else {
                prime = 0;
            }
            if count == 1 {
                let target = i32::try_from(rel).unwrap_or(0);
                let shots = attackers
                    .iter()
                    .map(|&from| target - from)
                    .filter(|&distance| (1..=12).contains(&distance));
                let direct = shots.clone().any(|distance| distance <= 6);
                let chance = if direct {
                    0.35
                } else if shots.count() > 0 {
                    0.15
                } else {
                    0.0
                };
                #[allow(clippy::cast_precision_loss)] // small point numbers
                let loss = (POINTS - rel) as f32 + 8.0;
                score -= blot_weight * chance * loss;
            }
        }
        let home_points = (0..6)
            .filter(|&rel| self.count(player, absolute(player, rel)) >= 2)
            .count();
        #[allow(clippy::cast_precision_loss)] // at most 6
        let bar_pressure = f32::from(self.bar(opponent)) * (2.0 + home_points as f32);
        score + bar_pressure
    }

    /// Rough chance (0 to 1) that `player` wins from here, for doubling decisions.
    ///
    /// Tuned for races, where pips predict well (a 10% lead is about 78%); while the sides
    /// can still hit each other the estimate is damped, as positions swing more.
    fn win_chance(&self, player: u8) -> f32 {
        let me = self.evaluate(player);
        let them = self.evaluate(1 - player);
        #[allow(clippy::cast_precision_loss)] // pip counts are at most a few hundred
        let scale = (self
            .pip_count(player)
            .max(self.pip_count(1 - player))
            .max(30) as f32)
            * if self.in_contact(player) { 0.2 } else { 0.08 };
        1.0 / (1.0 + (-(me - them) / 2.0 / scale).exp())
    }
}

/// How a game was won.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WinKind {
    /// The loser had borne off at least one checker: the cube's value.
    Single,
    /// The loser had borne off none: twice the cube.
    Gammon,
    /// A gammon with a losing checker still on the bar or in the winner's home board:
    /// three times the cube.
    Backgammon,
}

/// The result of a finished game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// The winning player.
    pub winner: u8,
    /// How the game was won.
    pub kind: WinKind,
    /// Points won: the cube's value times 1, 2 or 3.
    pub points: u32,
}

/// Where the game stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// The player to move may double (when allowed) and then rolls.
    Rolling,
    /// The player to move has offered a double; the opponent must accept or decline.
    DoubleOffered,
    /// The dice are rolled and the player to move is making steps.
    Moving,
    /// The game is over.
    Over(Outcome),
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The action does not fit the current phase, such as rolling twice.
    #[error("that is not possible now")]
    WrongPhase,
    /// The step is not part of any legal play with these dice.
    #[error("that move is not allowed with this roll")]
    IllegalStep,
    /// The play is not finished: more dice can still be used.
    #[error("you still have dice to play")]
    DiceLeft,
    /// The cube is off, owned by the other player or at its maximum.
    #[error("you cannot double now")]
    CannotDouble,
}

/// A game of backgammon: the board, the dice, the cube and whose turn it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backgammon {
    board: Board,
    to_move: u8,
    phase: Phase,
    dice: [u8; 2],
    /// The board when the dice were rolled, so steps can be taken back.
    turn_start: Board,
    taken: Play,
    /// Every legal play for this roll, in every order.
    plays: Vec<Play>,
    cube_enabled: bool,
    cube: u32,
    cube_owner: Option<u8>,
    opening: [u8; 2],
}

/// Roll one die.
fn die<R: Rng + ?Sized>(rng: &mut R) -> u8 {
    rng.random_range(1..=6)
}

impl Backgammon {
    /// Start a game: each player rolls one die and the higher starts, playing both.
    ///
    /// # Arguments
    ///
    /// * `cube_enabled` - Whether the doubling cube is in play.
    /// * `rng` - The dice.
    pub fn new<R: Rng + ?Sized>(cube_enabled: bool, rng: &mut R) -> Self {
        let opening = loop {
            let pair = [die(rng), die(rng)];
            if pair[0] != pair[1] {
                break pair;
            }
        };
        let board = Board::default();
        let starter = u8::from(opening[1] > opening[0]);
        let mut game = Self {
            board,
            to_move: starter,
            phase: Phase::Moving,
            dice: opening,
            turn_start: board,
            taken: Play::default(),
            plays: Vec::new(),
            cube_enabled,
            cube: 1,
            cube_owner: None,
            opening,
        };
        game.plays = game.board.plays(starter, opening);
        game
    }

    /// The board.
    #[must_use]
    pub const fn board(&self) -> &Board {
        &self.board
    }

    /// The player whose turn it is.
    #[must_use]
    pub const fn to_move(&self) -> u8 {
        self.to_move
    }

    /// Where the game stands.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// The dice of the current turn.
    #[must_use]
    pub const fn dice(&self) -> [u8; 2] {
        self.dice
    }

    /// The opening roll: White's die and Black's die.
    #[must_use]
    pub const fn opening(&self) -> [u8; 2] {
        self.opening
    }

    /// The steps made so far this turn.
    #[must_use]
    pub fn taken(&self) -> &[Step] {
        self.taken.steps()
    }

    /// The cube's value (1 until someone doubles).
    #[must_use]
    pub const fn cube(&self) -> u32 {
        self.cube
    }

    /// Who owns the cube; `None` while it is in the middle.
    #[must_use]
    pub const fn cube_owner(&self) -> Option<u8> {
        self.cube_owner
    }

    /// Whether the doubling cube is in play.
    #[must_use]
    pub const fn cube_enabled(&self) -> bool {
        self.cube_enabled
    }

    /// Whether the player to move may offer a double now.
    #[must_use]
    pub fn can_double(&self) -> bool {
        self.cube_enabled
            && self.phase == Phase::Rolling
            && self.cube < MAX_CUBE
            && self.cube_owner.is_none_or(|owner| owner == self.to_move)
    }

    /// Roll the dice for the player to move.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] unless the player is about to roll.
    pub fn roll<R: Rng + ?Sized>(&mut self, rng: &mut R) -> Result<[u8; 2], MoveError> {
        if self.phase != Phase::Rolling {
            return Err(MoveError::WrongPhase);
        }
        self.dice = [die(rng), die(rng)];
        self.phase = Phase::Moving;
        self.turn_start = self.board;
        self.taken = Play::default();
        self.plays = self.board.plays(self.to_move, self.dice);
        Ok(self.dice)
    }

    /// The steps the player to move can make next.
    #[must_use]
    pub fn legal_steps(&self) -> Vec<Step> {
        if self.phase != Phase::Moving {
            return Vec::new();
        }
        let done = self.taken.steps();
        let mut next: Vec<Step> = self
            .plays
            .iter()
            .filter(|play| play.len > self.taken.len && play.steps().starts_with(done))
            .map(|play| play.steps[done.len()])
            .collect();
        next.sort_unstable();
        next.dedup();
        next
    }

    /// Make one step of the current play.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] before rolling, [`MoveError::IllegalStep`] if the step is
    /// not part of a legal play.
    pub fn step(&mut self, step: Step) -> Result<(), MoveError> {
        if self.phase != Phase::Moving {
            return Err(MoveError::WrongPhase);
        }
        if !self.legal_steps().contains(&step) {
            return Err(MoveError::IllegalStep);
        }
        self.board.apply(self.to_move, step);
        self.taken.push(step);
        if self.board.off(self.to_move) == CHECKERS {
            self.phase = Phase::Over(self.outcome(self.to_move, self.cube));
        }
        Ok(())
    }

    /// Whether every usable die has been played (or none can be).
    #[must_use]
    pub fn turn_complete(&self) -> bool {
        self.phase == Phase::Moving && self.legal_steps().is_empty()
    }

    /// Whether a step of this turn can be taken back.
    #[must_use]
    pub fn can_undo_step(&self) -> bool {
        self.phase == Phase::Moving && self.taken.len > 0
    }

    /// Take back the last step of this turn.
    pub fn undo_step(&mut self) {
        if !self.can_undo_step() {
            return;
        }
        self.taken.pop();
        self.board = self.turn_start;
        for &step in self.taken.steps() {
            self.board.apply(self.to_move, step);
        }
    }

    /// Finish the turn and pass the dice.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] unless moving, [`MoveError::DiceLeft`] if a die can still
    /// be used.
    pub fn end_turn(&mut self) -> Result<(), MoveError> {
        if self.phase != Phase::Moving {
            return Err(MoveError::WrongPhase);
        }
        if !self.turn_complete() {
            return Err(MoveError::DiceLeft);
        }
        self.to_move = 1 - self.to_move;
        self.phase = Phase::Rolling;
        Ok(())
    }

    /// Offer to double the stakes; the opponent then accepts or declines.
    ///
    /// # Errors
    ///
    /// [`MoveError::CannotDouble`] unless [`Self::can_double`].
    pub fn offer_double(&mut self) -> Result<(), MoveError> {
        if !self.can_double() {
            return Err(MoveError::CannotDouble);
        }
        self.phase = Phase::DoubleOffered;
        Ok(())
    }

    /// Answer a double: accepting doubles the cube and hands it to the accepting player;
    /// declining concedes the game at the cube's current value.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] unless a double is on offer.
    pub fn answer_double(&mut self, accept: bool) -> Result<(), MoveError> {
        if self.phase != Phase::DoubleOffered {
            return Err(MoveError::WrongPhase);
        }
        if accept {
            self.cube *= 2;
            self.cube_owner = Some(1 - self.to_move);
            self.phase = Phase::Rolling;
        } else {
            self.phase = Phase::Over(Outcome {
                winner: self.to_move,
                kind: WinKind::Single,
                points: self.cube,
            });
        }
        Ok(())
    }

    /// How `winner` won with all checkers off, at cube value `cube`.
    fn outcome(&self, winner: u8, cube: u32) -> Outcome {
        let loser = 1 - winner;
        let in_winners_home = (0..6).any(|rel| self.board.count(loser, absolute(winner, rel)) > 0);
        let kind = if self.board.off(loser) > 0 {
            WinKind::Single
        } else if self.board.bar(loser) > 0 || in_winners_home {
            WinKind::Backgammon
        } else {
            WinKind::Gammon
        };
        let multiplier = match kind {
            WinKind::Single => 1,
            WinKind::Gammon => 2,
            WinKind::Backgammon => 3,
        };
        Outcome {
            winner,
            kind,
            points: cube * multiplier,
        }
    }

    /// Search strength and random-play chance for a computer at `difficulty`.
    #[must_use]
    pub const fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (1, 0.35),
            Difficulty::Medium => (1, 0.0),
            Difficulty::Hard => (2, 0.0),
        }
    }

    /// Choose a play for the player to move with the rolled dice.
    ///
    /// `depth` 1 picks the position that evaluates best; 2 also averages the opponent's
    /// best reply over all 21 rolls. `random_chance` is the chance of a random play.
    #[must_use]
    pub fn choose_play<R: Rng + ?Sized>(
        &self,
        depth: u32,
        random_chance: f64,
        rng: &mut R,
    ) -> Play {
        let player = self.to_move;
        let outcomes = self.turn_start.outcomes(player, self.dice);
        if random_chance > 0.0 && rng.random_bool(random_chance.clamp(0.0, 1.0)) {
            return outcomes
                .choose(rng)
                .map(|&(play, _)| play)
                .unwrap_or_default();
        }
        let score = |board: &Board| {
            if depth >= 2 {
                expected_after_reply(board, player)
            } else {
                board.evaluate(player)
            }
        };
        // `par_iter` scores the candidate positions on every core.
        outcomes
            .par_iter()
            .map(|(play, board)| (*play, score(board)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(play, _)| play)
            .unwrap_or_default()
    }

    /// The next step of the best play for the player to move, judged as the computer does
    /// on Hard, or `None` when not moving or no step is left. Only plays that begin with
    /// the steps already taken count, so the hint carries on from them.
    #[must_use]
    pub fn hint(&self) -> Option<Step> {
        if self.phase != Phase::Moving {
            return None;
        }
        let taken = self.taken.steps();
        let player = self.to_move;
        let mut seen = HashSet::new();
        // Each play's next step, with the board the whole play leaves; plays ending on the
        // same board count once.
        let candidates: Vec<(Step, Board)> = self
            .plays
            .iter()
            .map(Play::steps)
            .filter(|steps| steps.len() > taken.len() && steps.starts_with(taken))
            .filter_map(|steps| {
                let mut board = self.turn_start;
                for &step in steps {
                    board.apply(player, step);
                }
                seen.insert(board).then_some((steps[taken.len()], board))
            })
            .collect();
        candidates
            .par_iter()
            .map(|(step, board)| (*step, expected_after_reply(board, player)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(step, _)| step)
    }

    /// Make every step of `play` and end the turn, as the computer does.
    ///
    /// # Errors
    ///
    /// [`MoveError`] if a step is illegal or the play leaves dice unused.
    pub fn play(&mut self, play: &Play) -> Result<(), MoveError> {
        for &step in play.steps() {
            self.step(step)?;
        }
        if matches!(self.phase, Phase::Over(_)) {
            return Ok(());
        }
        self.end_turn()
    }

    /// Whether the player to move, as the computer, should double now.
    #[must_use]
    pub fn computer_wants_to_double(&self) -> bool {
        let chance = self.board.win_chance(self.to_move);
        self.can_double() && (0.68..0.9).contains(&chance)
    }

    /// Whether the computer, offered a double by the player to move, should accept.
    #[must_use]
    pub fn computer_accepts_double(&self) -> bool {
        self.board.win_chance(1 - self.to_move) >= 0.24
    }
}

/// `player`'s expected evaluation after the opponent's best reply, averaged over the
/// opponent's 21 distinct rolls (doubles count once, the others twice, out of 36).
fn expected_after_reply(board: &Board, player: u8) -> f32 {
    if board.off(player) == CHECKERS {
        return 1000.0;
    }
    let opponent = 1 - player;
    let mut total = 0.0;
    for first in 1..=6u8 {
        for second in first..=6u8 {
            let weight = if first == second { 1.0 } else { 2.0 };
            let best_reply = board
                .outcomes(opponent, [first, second])
                .iter()
                .map(|(_, reply)| reply.evaluate(opponent))
                .fold(f32::MIN, f32::max);
            total += weight * -best_reply;
        }
    }
    total / 36.0
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    #[test]
    fn following_hints_completes_turns_with_legal_steps() {
        let mut rng = StdRng::seed_from_u64(9);
        let mut game = Backgammon::new(false, &mut rng);
        for _ in 0..6 {
            while let Some(step) = game.hint() {
                assert!(game.legal_steps().contains(&step), "{step:?} is not legal");
                game.step(step).expect("a legal step");
            }
            assert!(game.turn_complete());
            game.end_turn().expect("the turn is complete");
            game.roll(&mut rng).expect("the next player rolls");
        }
    }

    /// A board from (point, count) pairs: positive counts for White, negative for Black.
    fn board(checkers: &[(usize, i8)], bar: [u8; 2], off: [u8; 2]) -> Board {
        let mut points = [0i8; POINTS];
        for &(point, count) in checkers {
            points[point] = count;
        }
        Board { points, bar, off }
    }

    fn step(from: Spot, to: Spot, die: u8) -> Step {
        Step { from, to, die }
    }

    /// A game in the moving phase with `dice` on `board`, White to move.
    fn moving(board: Board, dice: [u8; 2]) -> Backgammon {
        let mut game = Backgammon::new(true, &mut StdRng::seed_from_u64(1));
        game.board = board;
        game.turn_start = board;
        game.to_move = 0;
        game.dice = dice;
        game.taken = Play::default();
        game.plays = board.plays(0, dice);
        game.phase = Phase::Moving;
        game
    }

    #[test]
    fn starting_position_is_symmetric() {
        let board = Board::default();
        assert_eq!(board.pip_count(0), 167);
        assert_eq!(board.pip_count(1), 167);
        assert_eq!(board.checkers(23), Some((0, 2)));
        assert_eq!(board.checkers(0), Some((1, 2)));
        let total: u32 = (0..POINTS)
            .map(|point| u32::from(board.count(0, point)))
            .sum();
        assert_eq!(total, 15);
    }

    #[test]
    fn opening_roll_starts_the_higher_die() {
        for seed in 0..20 {
            let game = Backgammon::new(false, &mut StdRng::seed_from_u64(seed));
            let [white, black] = game.opening();
            assert_ne!(white, black);
            assert_eq!(game.to_move(), u8::from(black > white));
            assert_eq!(game.phase(), Phase::Moving);
            assert_ne!(game.legal_steps(), Vec::new());
        }
    }

    #[test]
    fn a_checker_on_the_bar_must_enter_first() {
        // White on the bar; Black holds White's entry points for 6 (point 18) only.
        let position = board(&[(18, -2), (5, 3)], [1, 0], [0, 0]);

        let plays = position.plays(0, [6, 1]);

        // The 6 cannot enter, so the 1 enters on point 23, then the 6 moves on.
        assert_ne!(plays, Vec::new());
        assert!(
            plays
                .iter()
                .all(|play| play.steps()[0] == step(Spot::Bar, Spot::Point(23), 1))
        );
        assert!(
            position.plays(0, [6, 6]).is_empty(),
            "fully blocked: no move"
        );
    }

    #[test]
    fn landing_on_a_blot_hits_it() {
        let mut position = board(&[(10, 1), (7, -1)], [0, 0], [0, 0]);

        position.apply(0, step(Spot::Point(10), Spot::Point(7), 3));

        assert_eq!(position.checkers(7), Some((0, 1)));
        assert_eq!(position.bar(1), 1);
    }

    #[test]
    fn both_dice_must_be_used_when_possible() {
        // White on 10 alone. A 6 then a 1, or a 1 then a 6.
        let position = board(&[(10, 1)], [0, 0], [0, 0]);
        let plays = position.plays(0, [6, 1]);
        assert!(plays.iter().all(|play| play.steps().len() == 2));
        assert!(
            plays
                .iter()
                .all(|play| play.steps()[1].to == Spot::Point(3))
        );
    }

    #[test]
    fn the_larger_die_is_used_when_only_one_can_be() {
        // From 10 a 5 lands on 5 (open) but then the 2 would land on 3 (blocked); a 2
        // lands on 8 (blocked). Points 3 and 8 are Black's.
        let position = board(&[(10, 1), (3, -2), (8, -2)], [0, 0], [0, 0]);

        let plays = position.plays(0, [2, 5]);

        assert_eq!(plays.len(), 1);
        assert_eq!(plays[0].steps(), [step(Spot::Point(10), Spot::Point(5), 5)]);
    }

    #[test]
    fn bearing_off_rules() {
        // All home: checkers on 4 (the 5-point) and 1 (the 2-point).
        let home = board(&[(4, 2), (1, 1)], [0, 0], [12, 0]);
        let sixes = home.plays(0, [6, 6]);
        assert!(
            sixes
                .iter()
                .all(|play| play.steps().iter().all(|s| s.to == Spot::Off))
        );
        // A 1 cannot bear off from the 5-point; the larger die only works from the rearmost.
        let mut steps = Vec::new();
        home.steps_for_die(0, 1, &mut steps);
        assert!(steps.iter().all(|s| s.to != Spot::Off));
        steps.clear();
        home.steps_for_die(0, 3, &mut steps);
        assert!(
            !steps
                .iter()
                .any(|s| s.from == Spot::Point(1) && s.to == Spot::Off)
        );
        // Not all home: no bearing off.
        let away = board(&[(4, 2), (12, 1)], [0, 0], [0, 0]);
        steps.clear();
        away.steps_for_die(0, 5, &mut steps);
        assert!(steps.iter().all(|s| s.to != Spot::Off));
    }

    #[test]
    fn steps_are_entered_one_at_a_time_and_undone() {
        let mut game = moving(board(&[(10, 1), (12, 1)], [0, 0], [0, 0]), [3, 2]);
        let first = step(Spot::Point(10), Spot::Point(7), 3);

        assert!(game.legal_steps().contains(&first));
        assert_eq!(game.end_turn(), Err(MoveError::DiceLeft));
        game.step(first).expect("legal");
        assert!(game.legal_steps().iter().all(|s| s.die == 2));
        game.undo_step();
        assert_eq!(*game.board(), game.turn_start);
        assert_eq!(
            game.step(step(Spot::Point(10), Spot::Point(4), 6)),
            Err(MoveError::IllegalStep)
        );
    }

    #[test]
    fn bearing_off_the_last_checker_scores_a_gammon() {
        let position = board(&[(0, 1), (20, -15)], [0, 0], [14, 0]);
        let mut game = moving(position, [1, 2]);

        // Only one die can be used, so it must be the larger.
        game.step(step(Spot::Point(0), Spot::Off, 2))
            .expect("legal");

        // Black has borne nothing off but none are in White's home: a gammon.
        assert_eq!(
            game.phase(),
            Phase::Over(Outcome {
                winner: 0,
                kind: WinKind::Gammon,
                points: 2
            })
        );
    }

    #[test]
    fn a_checker_in_the_winners_home_makes_a_backgammon() {
        let position = board(&[(0, 1), (3, -1), (20, -14)], [0, 0], [14, 0]);
        let mut game = moving(position, [1, 2]);
        game.cube = 2;

        // Only one die can be used, so it must be the larger.
        game.step(step(Spot::Point(0), Spot::Off, 2))
            .expect("legal");

        assert!(matches!(
            game.phase(),
            Phase::Over(Outcome {
                kind: WinKind::Backgammon,
                points: 6,
                ..
            })
        ));
    }

    #[test]
    fn doubling_passes_the_cube_and_declining_concedes() {
        let mut rng = StdRng::seed_from_u64(2);
        let mut game = Backgammon::new(true, &mut rng);
        game.phase = Phase::Rolling;
        let doubler = game.to_move();

        game.offer_double().expect("cube is centered");
        game.answer_double(true).expect("on offer");
        assert_eq!((game.cube(), game.cube_owner()), (2, Some(1 - doubler)));
        assert!(!game.can_double(), "only the owner may redouble");

        game.to_move = 1 - doubler;
        game.offer_double().expect("owner redoubles");
        game.answer_double(false).expect("on offer");
        assert!(matches!(
            game.phase(),
            Phase::Over(Outcome { winner, points: 2, .. }) if winner == 1 - doubler
        ));
        let mut no_cube = Backgammon::new(false, &mut rng);
        no_cube.phase = Phase::Rolling;
        assert_eq!(no_cube.offer_double(), Err(MoveError::CannotDouble));
    }

    #[test]
    fn computers_finish_a_whole_game() {
        let mut rng = StdRng::seed_from_u64(9);
        let mut game = Backgammon::new(false, &mut rng);
        for _ in 0..400 {
            if let Phase::Over(outcome) = game.phase() {
                assert_eq!(game.board().off(outcome.winner), CHECKERS);
                return;
            }
            if game.phase() == Phase::Rolling {
                game.roll(&mut rng).expect("rolling phase");
            }
            let play = game.choose_play(1, 0.0, &mut rng);
            game.play(&play).expect("chosen plays are legal");
        }
        panic!("the game did not finish");
    }

    #[test]
    fn hard_computer_hits_and_covers() {
        // White to play 6-1 from the start: 13/7 8/7 makes the 7-point (the bar point).
        let game = moving(Board::default(), [6, 1]);
        let play = game.choose_play(2, 0.0, &mut StdRng::seed_from_u64(1));
        let mut steps = play.steps().to_vec();
        steps.sort_unstable();
        assert_eq!(
            steps,
            [
                step(Spot::Point(7), Spot::Point(6), 1),
                step(Spot::Point(12), Spot::Point(6), 6),
            ]
        );
    }
}
