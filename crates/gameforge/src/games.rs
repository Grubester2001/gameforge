//! User interfaces of the playable games, one module per game, plus controls they share.

pub mod anagram;
pub mod arcade;
pub mod backgammon;
pub mod blackjack;
pub mod block_drop;
pub mod brick_breaker;
pub mod checkers;
pub mod chess;
pub mod chess_board;
pub mod chess_lessons;
pub mod chess_puzzles;
pub mod code_breaker;
pub mod computer;
pub mod connect_four;
pub mod crazy_eights;
pub mod cribbage;
pub mod dominoes;
pub mod dots_and_boxes;
pub mod entry_board;
pub mod euchre;
pub mod five_dice;
pub mod freecell;
pub mod gin;
pub mod go;
pub mod go_board;
pub mod go_fish;
pub mod go_lessons;
pub mod go_problems;
pub mod gomoku;
pub mod hangman;
pub mod hanoi;
pub mod hearts;
pub mod hex;
pub mod kakuro;
pub mod killer;
pub mod klondike;
pub mod letter_grid;
pub mod lights_out;
pub mod mancala;
pub mod math_sudoku;
pub mod memory;
pub mod merge;
pub mod minesweeper;
pub mod morris;
pub mod nonogram;
pub mod peaks;
pub mod poker;
pub mod puzzle_bar;
pub mod pyramid;
pub mod reversi;
pub mod sea_battle;
pub mod shogi;
pub mod shogi_board;
pub mod shogi_lessons;
pub mod sliding;
pub mod slitherlink;
pub mod snake;
pub mod spades;
pub mod spider;
pub mod sudoku;
pub mod tictactoe;
pub mod tile_pairs;
pub mod tutor;
pub mod war;
pub mod word_guess;
pub mod word_list;
pub mod word_search;

use std::thread::JoinHandle;
use std::time::Duration;

use eframe::egui::{
    Button, Color32, CornerRadius, Event, Painter, Pos2, Rect, RichText, ScrollArea, Shape, Stroke,
    StrokeKind, Ui,
};
use gameforge_core::ai::Difficulty;
use serde::{Deserialize, Serialize};

use crate::stats::Outcome;

/// The on-screen keyboard of the word games, in the familiar typewriter rows.
pub const KEY_ROWS: [&str; 3] = ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"];

/// Size of one on-screen key, in points.
pub const KEY_SIZE: f32 = 38.0;

/// Space to leave on the left of an on-screen keyboard row `keys` keys wide (counting a
/// wide key as `keys` more), so the row is centred.
#[must_use]
pub fn key_row_indent(ui: &Ui, keys: f32) -> f32 {
    let width = keys * (KEY_SIZE + ui.spacing().item_spacing.x);
    ((ui.available_width() - width) / 2.0).max(0.0)
}

/// Letters typed on the real keyboard this frame, as they were typed.
#[must_use]
pub fn typed_letters(ui: &Ui) -> Vec<char> {
    ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match event {
                Event::Text(text) => Some(text.chars()),
                _ => None,
            })
            .flatten()
            .filter(char::is_ascii_alphabetic)
            .collect()
    })
}

/// How long an animation of `seconds` should run: zero when animations are turned off in
/// Settings, which sets egui's own animation time to zero.
#[must_use]
pub fn animation_seconds(ui: &Ui, seconds: f64) -> f64 {
    if ui.style().animation_time > 0.0 {
        seconds
    } else {
        0.0
    }
}

/// A short animation that started at a moment of UI time (`ui.input(|i| i.time)`).
///
/// Never saved with a game: UI time starts from zero each time the app opens, so a saved
/// start time would mean nothing in the next session.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tween {
    started: f64,
    seconds: f64,
}

impl Tween {
    /// An animation starting at `now` that lasts `seconds`, or `None` for no animation
    /// (when `seconds` is zero, such as with animations turned off).
    #[must_use]
    pub fn new(now: f64, seconds: f64) -> Option<Self> {
        (seconds > 0.0).then_some(Self {
            started: now,
            seconds,
        })
    }

    /// How far along it is at `now`, from 0.0 at the start to 1.0 once finished.
    #[must_use]
    pub fn progress(self, now: f64) -> f64 {
        ((now - self.started) / self.seconds).clamp(0.0, 1.0)
    }

    /// [`Self::progress`] eased to start and stop gently (smoothstep), as an `f32` for
    /// drawing.
    #[must_use]
    pub fn eased(self, now: f64) -> f32 {
        // The progress is between 0 and 1, so f32 is plenty.
        #[allow(clippy::cast_possible_truncation)]
        let t = self.progress(now) as f32;
        t * t * (3.0 - 2.0 * t)
    }

    /// Whether it is still playing at `now`.
    #[must_use]
    pub fn is_running(self, now: f64) -> bool {
        now - self.started < self.seconds
    }
}

/// Seconds a moved piece takes to glide to its new square.
pub const GLIDE_SECONDS: f64 = 0.18;

/// The latest move of a board game while it is being animated: a piece gliding, or
/// captured stones fading.
///
/// Call [`Motion::update`] each frame with the number of moves played; a move one more
/// than last time starts the animation, anything else (an undo, a new game) stops it. Not
/// saved with a game (being UI time), so a resumed game shows its latest move once more.
#[derive(Debug, Clone, PartialEq)]
pub struct Motion<M> {
    /// Moves played as of the last frame.
    seen: usize,
    /// The move being animated, with its animation.
    current: Option<(M, Tween)>,
}

// Written out rather than derived: `derive(Default)` would demand `M: Default`.
impl<M> Default for Motion<M> {
    fn default() -> Self {
        Self {
            seen: 0,
            current: None,
        }
    }
}

impl<M> Motion<M> {
    /// Note that `played` moves have now been played, the latest being `latest`.
    ///
    /// # Arguments
    ///
    /// * `ui` - Supplies the clock and the animation setting.
    /// * `played` - Moves played so far.
    /// * `latest` - The latest move, animated when it is new.
    pub fn update(&mut self, ui: &Ui, played: usize, latest: Option<M>) {
        if played == self.seen {
            return;
        }
        let now = ui.input(|input| input.time);
        self.current = if played == self.seen + 1 {
            latest.zip(Tween::new(now, animation_seconds(ui, GLIDE_SECONDS)))
        } else {
            None
        };
        self.seen = played;
    }

    /// The move being animated and how far along it is, eased to start and stop gently
    /// (0.0 to 1.0), while it runs; the screen keeps repainting until it ends.
    #[must_use]
    pub fn current(&self, ui: &Ui) -> Option<(&M, f32)> {
        let now = ui.input(|input| input.time);
        let (latest, tween) = self
            .current
            .as_ref()
            .filter(|(_, tween)| tween.is_running(now))?;
        ui.ctx().request_repaint();
        Some((latest, tween.eased(now)))
    }
}

/// Spaces out automatic actions, such as auto-complete, auto-play and computer turns, so a
/// person can follow them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Pacer {
    /// When the last action ran, in seconds of UI time. Not saved: UI time starts from
    /// zero each time the app opens, so a resumed game paces from the start of the session.
    #[serde(skip)]
    last: f64,
}

impl Pacer {
    /// Whether `interval` seconds have passed since the last action. When they have, the
    /// caller should act now and the clock restarts. Either way the screen keeps repainting
    /// until the next action is due.
    ///
    /// # Arguments
    ///
    /// * `ui` - Supplies the clock and schedules the repaint.
    /// * `interval` - Seconds between actions.
    pub fn ready(&mut self, ui: &Ui, interval: f64) -> bool {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(interval));
        let now = ui.input(|input| input.time);
        if now - self.last < interval {
            return false;
        }
        self.last = now;
        true
    }

    /// Restart the clock, so the next action waits a full interval from now. Call it while
    /// no automatic action is due, such as during your own turn.
    pub fn hold(&mut self, ui: &Ui) {
        self.last = ui.input(|input| input.time);
    }
}

/// Seconds the computer waits before replying to a move in the two-player board games,
/// so the person sees their own move land before the answer comes. Tests run with no
/// wait, so they stay quick; a test of the wait sets one itself.
pub const REPLY_SECONDS: f64 = if cfg!(test) { 0.0 } else { 0.5 };

/// Who the player faces in a two-player game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Opponent {
    /// The computer, at a difficulty level.
    Computer(Difficulty),
    /// A round of a tournament: the computer at this level, Easy, then Medium, then Hard.
    /// Winning a round moves on to the next; winning on Hard wins the tournament.
    Tournament(Difficulty),
    /// A second person taking turns at the same computer.
    Human,
    /// A second person on another computer of the local network.
    Lan,
}

impl Default for Opponent {
    fn default() -> Self {
        Self::Computer(Difficulty::default())
    }
}

impl Opponent {
    /// The computer's level, when the computer plays: alone or in a tournament round.
    #[must_use]
    pub const fn computer(self) -> Option<Difficulty> {
        match self {
            Self::Computer(level) | Self::Tournament(level) => Some(level),
            Self::Human | Self::Lan => None,
        }
    }

    /// Who to face in the next game after one that ended with `outcome` (`None` if it was
    /// abandoned). A tournament moves to the next round after a win, starts again after a
    /// loss, and replays the round after a draw or an abandoned game. Others stay the same.
    #[must_use]
    pub fn after(self, outcome: Option<Outcome>) -> Self {
        let Self::Tournament(level) = self else {
            return self;
        };
        let next = match outcome {
            Some(Outcome::Won) => Difficulty::ALL.get(round(level)).copied(),
            Some(Outcome::Lost) => None,
            Some(Outcome::Drawn) | None => Some(level),
        };
        Self::Tournament(next.unwrap_or(Difficulty::Easy))
    }

    /// Whether a game that ended with `outcome` won a whole tournament.
    #[must_use]
    pub fn wins_tournament(self, outcome: Option<Outcome>) -> bool {
        self == Self::Tournament(Difficulty::Hard) && outcome == Some(Outcome::Won)
    }

    /// The tournament's part of the status bar: the round being played, or once the game
    /// is over, what New game does next. `None` outside a tournament.
    #[must_use]
    pub fn tournament_note(self, outcome: Option<Outcome>) -> Option<String> {
        let Self::Tournament(level) = self else {
            return None;
        };
        let round = round(level);
        let rounds = Difficulty::ALL.len();
        Some(match outcome {
            None => format!("Tournament round {round} of {rounds} ({})", level.name()),
            Some(Outcome::Won) if round == rounds => {
                "You win the tournament! New game starts another".to_owned()
            }
            Some(Outcome::Won) => format!("Round {round} won! New game plays round {}", round + 1),
            Some(Outcome::Lost) => {
                format!("Out in round {round}. New game starts a new tournament")
            }
            Some(Outcome::Drawn) => format!("Round {round} drawn. New game plays it again"),
        })
    }
}

/// The tournament round played at `level`: 1 for Easy up to 3 for Hard.
fn round(level: Difficulty) -> usize {
    Difficulty::ALL
        .iter()
        .position(|&each| each == level)
        .map_or(1, |index| index + 1)
}

/// A row of buttons for choosing the opponent: three computer levels, two players at this
/// computer and, when `with_lan` is set, two players over the local network.
///
/// # Returns
///
/// The newly chosen opponent when the player picks a different one, otherwise `None`.
pub fn opponent_picker(ui: &mut Ui, current: Opponent, with_lan: bool) -> Option<Opponent> {
    let options = Difficulty::ALL
        .map(|difficulty| (Opponent::Computer(difficulty), difficulty.name()))
        .into_iter()
        .chain([(Opponent::Tournament(Difficulty::Easy), "Tournament")])
        .chain([(Opponent::Human, "2 players")])
        .chain(with_lan.then_some((Opponent::Lan, "LAN")));
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.weak("Opponent:");
        for (option, label) in options {
            // Every round of a tournament shows the one Tournament button as chosen.
            let selected = match (current, option) {
                (Opponent::Tournament(_), Opponent::Tournament(_)) => true,
                _ => current == option,
            };
            let mut button = ui.selectable_label(selected, label);
            if matches!(option, Opponent::Tournament(_)) {
                button =
                    button.on_hover_text("Beat the computer on Easy, Medium and Hard in a row");
            }
            if button.clicked() && !selected {
                chosen = Some(option);
            }
        }
    });
    chosen
}

/// Work running on its own thread, such as a computer's search, so the window keeps
/// drawing (and animating) meanwhile.
///
/// Dropping it abandons the result; the thread finishes its work and exits on its own.
#[derive(Debug)]
pub struct Background<T> {
    handle: JoinHandle<T>,
}

impl<T: Send + 'static> Background<T> {
    /// Start `work` on a new thread.
    ///
    /// `Send + 'static` means the closure owns everything it uses and may move to
    /// another thread.
    pub fn spawn(work: impl FnOnce() -> T + Send + 'static) -> Self {
        Self {
            handle: std::thread::spawn(work),
        }
    }

    /// The result once the work is done (`None` if it panicked), or the still-running
    /// work back.
    ///
    /// # Errors
    ///
    /// Returns `Err(self)` while the work is still running, so the caller can keep it.
    pub fn try_finish(self) -> Result<Option<T>, Self> {
        if self.handle.is_finished() {
            Ok(self.handle.join().ok())
        } else {
            Err(self)
        }
    }
}

/// Color of the mark on a suggested move: Okabe-Ito bluish green, apart from the blue
/// keyboard highlight and the red or yellow last-move marks.
pub const HINT_COLOR: Color32 = crate::look::okabe_ito::BLUISH_GREEN;

/// Frame `rect`, a square, point or pit of a board, as part of a suggested move.
pub fn paint_hint(painter: &Painter, rect: Rect) {
    let width = rect.width().min(rect.height()) * 0.08;
    painter.rect_stroke(
        rect.shrink(width),
        CornerRadius::same(4),
        Stroke::new(width, HINT_COLOR),
        StrokeKind::Middle,
    );
}

/// Draw a Hint button.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `enabled` - Whether a hint can be asked for now.
/// * `tip` - What the hint shows, for the hover text.
///
/// # Returns
///
/// Whether it was pressed this frame.
pub fn hint_button(ui: &mut Ui, enabled: bool, tip: &str) -> bool {
    ui.add_enabled(enabled, Button::new("Hint"))
        .on_hover_text(tip)
        .clicked()
}

/// How many hints were used, for a status line: nothing for none, else ", 1 hint" or
/// ", 3 hints".
#[must_use]
pub fn hints_used(count: u32) -> String {
    match count {
        0 => String::new(),
        1 => ", 1 hint".to_owned(),
        count => format!(", {count} hints"),
    }
}

/// The Hint button of a one-player game, and whether its hint is showing: from the press
/// until the next move. Not saved, like anything on screen only for a moment.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct HintRequest {
    /// The game's move count when Hint was pressed.
    at: Option<u32>,
}

impl HintRequest {
    /// Draw the Hint button.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `enabled` - Whether there is a hint to give (the puzzle is not solved yet).
    /// * `moves` - The game's move count now.
    ///
    /// # Returns
    ///
    /// Whether it was pressed this frame.
    pub fn button(&mut self, ui: &mut Ui, enabled: bool, moves: u32) -> bool {
        let pressed = hint_button(ui, enabled, "Show the next move of a short way to finish");
        if pressed {
            self.at = Some(moves);
        }
        pressed
    }

    /// Whether the hint shows: no move has been made, or undone, since Hint was pressed.
    #[must_use]
    pub fn showing(self, moves: u32) -> bool {
        self.at == Some(moves)
    }
}

/// The moves of a game as a numbered list, two to a line (the first player's move, then
/// the reply), scrolled to the latest. Each move can be clicked to look at the position
/// after it.
///
/// # Arguments
///
/// * `ui` - Where to draw.
/// * `moves` - Each move's notation, in order.
/// * `reviewing` - How many moves lead to the position being looked at, or `None` for the
///   game as it stands. Clicking a move, or Back to the game, changes it.
///
/// # Returns
///
/// Whether `reviewing` changed.
pub fn move_list(ui: &mut Ui, moves: &[String], reviewing: &mut Option<usize>) -> bool {
    let before = *reviewing;
    if reviewing.is_some() && ui.button("Back to the game").clicked() {
        *reviewing = None;
    }
    let shown = reviewing.unwrap_or(moves.len());
    ScrollArea::vertical()
        .stick_to_bottom(reviewing.is_none())
        .show(ui, |ui| {
            for (row, pair) in moves.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    ui.monospace(format!("{:>3}.", row + 1));
                    for (offset, notation) in pair.iter().enumerate() {
                        let count = row * 2 + offset + 1;
                        let label = RichText::new(format!("{notation:<7}")).monospace();
                        if ui.selectable_label(count == shown, label).clicked() {
                            // The latest move is the game as it stands.
                            *reviewing = (count < moves.len()).then_some(count);
                        }
                    }
                });
            }
        });
    *reviewing != before
}

/// A filled convex polygon from points in either winding order. egui fills convex
/// polygons whose points run clockwise on screen (y grows downward), which is a positive
/// signed area, so points running the other way are reversed.
pub fn convex_shape(mut points: Vec<Pos2>, fill: Color32, stroke: Stroke) -> Shape {
    let doubled_area: f32 = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    if doubled_area < 0.0 {
        points.reverse();
    }
    Shape::convex_polygon(points, fill, stroke)
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;

    use super::*;

    #[test]
    fn a_tournament_climbs_on_wins_and_restarts_on_a_loss() {
        let easy = Opponent::Tournament(Difficulty::Easy);
        let medium = Opponent::Tournament(Difficulty::Medium);
        let hard = Opponent::Tournament(Difficulty::Hard);

        assert_eq!(easy.after(Some(Outcome::Won)), medium);
        assert_eq!(medium.after(Some(Outcome::Won)), hard);
        assert_eq!(hard.after(Some(Outcome::Won)), easy);
        assert_eq!(hard.after(Some(Outcome::Lost)), easy);
        assert_eq!(medium.after(Some(Outcome::Drawn)), medium);
        assert_eq!(medium.after(None), medium);
        let alone = Opponent::Computer(Difficulty::Hard);
        assert_eq!(alone.after(Some(Outcome::Won)), alone);
        assert_eq!(medium.computer(), Some(Difficulty::Medium));
        assert_eq!(Opponent::Lan.computer(), None);
    }

    #[test]
    fn only_the_hard_round_wins_the_tournament_and_notes_say_what_is_next() {
        let medium = Opponent::Tournament(Difficulty::Medium);
        let hard = Opponent::Tournament(Difficulty::Hard);

        assert!(hard.wins_tournament(Some(Outcome::Won)));
        assert!(!medium.wins_tournament(Some(Outcome::Won)));
        assert!(!Opponent::Computer(Difficulty::Hard).wins_tournament(Some(Outcome::Won)));
        assert_eq!(
            medium.tournament_note(None).as_deref(),
            Some("Tournament round 2 of 3 (Medium)")
        );
        assert_eq!(
            medium.tournament_note(Some(Outcome::Won)).as_deref(),
            Some("Round 2 won! New game plays round 3")
        );
        assert_eq!(
            hard.tournament_note(Some(Outcome::Won)).as_deref(),
            Some("You win the tournament! New game starts another")
        );
        assert_eq!(Opponent::Human.tournament_note(None), None);
    }

    /// A motion, with the moves played and the latest move to tell it each frame.
    type MotionState = (Motion<u8>, usize, Option<u8>);

    /// A harness drawing a motion, with animations at `animation_time` seconds (the test
    /// harness turns them off unless told otherwise).
    fn motion_harness(animation_time: f32) -> Harness<'static, MotionState> {
        let harness = Harness::new_ui_state(
            |ui, (motion, played, latest): &mut MotionState| motion.update(ui, *played, *latest),
            (Motion::default(), 0, None),
        );
        harness
            .ctx
            .all_styles_mut(|style| style.animation_time = animation_time);
        harness
    }

    #[test]
    fn a_new_move_animates_and_an_undo_stops_it() {
        let mut harness = motion_harness(0.1);

        *harness.state_mut() = (Motion::default(), 1, Some(7));
        harness.step();
        assert_eq!(harness.state().0.current.map(|(latest, _)| latest), Some(7));

        harness.state_mut().1 = 0;
        harness.step();
        assert_eq!(harness.state().0.current, None, "an undo animates nothing");
    }

    #[test]
    fn with_animations_off_nothing_moves() {
        let mut harness = motion_harness(0.0);

        *harness.state_mut() = (Motion::default(), 1, Some(7));
        harness.step();

        assert_eq!(harness.state().0.current, None);
    }

    #[test]
    fn a_saved_pacer_forgets_the_old_sessions_clock() {
        let pacer = Pacer { last: 900.0 };

        let saved = ron::to_string(&pacer).expect("a pacer saves");
        let resumed: Pacer = ron::from_str(&saved).expect("and loads back");

        // Kept, 900 s would hold off the next action until the new session reached it.
        assert_eq!(resumed, Pacer::default());
    }
}
