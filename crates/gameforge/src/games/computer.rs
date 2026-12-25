//! Turn management for two-player games: undo history, computer opponents that think on
//! a background thread so the window keeps drawing (and animating) while a deep search
//! runs, and opponents on another computer of the local network.

use std::borrow::Cow;
use std::time::{Duration, Instant};

use eframe::egui::{Button, Ui};
use gameforge_core::ai::{Difficulty, SearchGame};
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use super::{Background, Motion, Opponent, REPLY_SECONDS, move_list, opponent_picker};
use crate::lan::{self, Lan, Message};
use crate::sound::{self, Cue};
use crate::stats::Outcome;

/// Start choosing a move in `game` for its side to move, on its own thread; the result is
/// `None` when there is no move.
///
/// # Arguments
///
/// * `game` - The position, moved to the search thread.
/// * `(depth, random_chance)` - Search settings, as from a game's `ai_settings`.
/// * `seed` - Seeds the random choices, so tests can repeat a game.
fn think<G>(game: G, (depth, random_chance): (u32, f64), seed: u64) -> Search<G::Move>
where
    // `'static` means the position owns all its data, so it can move to another thread;
    // `SearchGame` already requires `Send + Sync`.
    G: SearchGame + 'static,
{
    Background::spawn(move || {
        let mut rng = StdRng::seed_from_u64(seed);
        game.choose_move(depth, random_chance, &mut rng)
    })
}

/// A computer move being searched on its own thread, from [`think`]. Its result is `None`
/// when there is no move.
type Search<M> = Background<Option<M>>;

/// A game between the player and the computer, a second player at the same computer, or
/// a second player on another computer of the network.
///
/// It holds the starting position and every move since (for undo, and to show earlier
/// positions), the computer's search while it runs, and the network connection. The computer, when there is one,
/// plays side 1; over the network the host plays side 0.
#[derive(Debug, Serialize, Deserialize)]
// serde cannot work out on its own that the moves need saving too.
#[serde(bound(
    serialize = "G: Serialize, G::Move: Serialize",
    deserialize = "G: Deserialize<'de>, G::Move: Deserialize<'de>"
))]
pub struct Match<G: SearchGame> {
    /// The position the game started from.
    start: G,
    /// The position now: `start` with every move in `played` made.
    position: G,
    /// Every move played since the start, in order; their count numbers the moves sent
    /// over the network.
    played: Vec<G::Move>,
    /// How many moves had been played before each of the person's moves, for undo.
    turns: Vec<usize>,
    opponent: Opponent,
    /// Not saved: a resumed game seeds a new generator.
    #[serde(skip, default = "gameforge_core::fresh_rng")]
    rng: StdRng,
    /// Not saved: a resumed game starts the search again (see [`Match::poll_computer`]).
    #[serde(skip)]
    thinking: Option<Search<G::Move>>,
    /// The earliest moment the computer's move may be played, so it never answers the
    /// instant a move lands. Not saved, like the search.
    #[serde(skip)]
    reply_due: Option<Instant>,
    /// How long the computer waits before playing: [`REPLY_SECONDS`]. Not saved.
    #[serde(skip, default = "reply_delay")]
    reply_delay: Duration,
    /// The network game, when playing over the network. A network game is never saved:
    /// writing one out fails, so the launcher keeps no copy of it.
    #[serde(serialize_with = "refuse_network", skip_deserializing)]
    lan: Option<Lan>,
    /// Names the game in a network greeting: both computers must name the same one.
    key: String,
    /// The latest move while it is animated. Not saved, like any animation.
    #[serde(skip)]
    motion: Motion<G::Move>,
    /// An earlier position being looked at, with the number of moves that led to it.
    /// Not saved: a resumed game shows the game as it stands.
    #[serde(skip)]
    review: Option<(usize, G)>,
    /// The move the computer suggests to the person to move, once found. Not saved.
    #[serde(skip)]
    hint: Option<G::Move>,
    /// The search for a hint while it runs. Not saved.
    #[serde(skip)]
    hint_search: Option<Search<G::Move>>,
}

/// Serialize a game's missing network connection as nothing, and refuse to write out a
/// game that has one: the other computer could not pick up where it left off.
#[allow(clippy::ref_option)] // serde's `serialize_with` passes the field by reference
pub(super) fn refuse_network<T, S: serde::Serializer>(
    lan: &Option<T>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match lan {
        Some(_) => Err(serde::ser::Error::custom("network games are not saved")),
        None => serializer.serialize_none(),
    }
}

/// Writes the moves of a game down, given the position now and the moves played, for
/// [`Match::move_list`]. A plain function (not a closure) so the notation may borrow from
/// either argument.
// `for<'a>`: whatever the borrow, the notation may live as long as both arguments.
pub type Notation<G> = for<'a> fn(&'a G, &'a [<G as SearchGame>::Move]) -> Cow<'a, [String]>;

/// The computer's usual wait before playing, from [`REPLY_SECONDS`].
fn reply_delay() -> Duration {
    Duration::from_secs_f64(REPLY_SECONDS)
}

/// The side the computer plays; the player always has side 0 and moves first.
const COMPUTER_SIDE: u8 = 1;

impl<G> Match<G>
where
    G: SearchGame + 'static,
    G::Move: PartialEq + 'static,
{
    /// Start from `position` against `opponent`.
    ///
    /// # Arguments
    ///
    /// * `position` - The starting position; side 0 moves first.
    /// * `opponent` - The computer at a difficulty, or a second player here or on the
    ///   network.
    /// * `seed` - Seeds the computer's random choices.
    #[must_use]
    pub fn new(position: G, opponent: Opponent, seed: u64) -> Self {
        Self {
            start: position.clone(),
            position,
            played: Vec::new(),
            turns: Vec::new(),
            opponent,
            rng: StdRng::seed_from_u64(seed),
            thinking: None,
            reply_due: None,
            reply_delay: reply_delay(),
            lan: (opponent == Opponent::Lan).then(Lan::default),
            // `type_name` is the same on both computers when they run the same version.
            key: std::any::type_name::<G>().to_owned(),
            motion: Motion::default(),
            review: None,
            hint: None,
            hint_search: None,
        }
    }

    /// Add `variant`, such as a board size, to the game's name in a network greeting, so
    /// only computers playing the same variant can connect.
    #[must_use]
    pub fn with_variant(mut self, variant: &str) -> Self {
        self.key = format!("{} {variant}", self.key);
        self
    }

    /// The current position.
    #[must_use]
    pub fn position(&self) -> &G {
        &self.position
    }

    /// Who the player faces.
    #[must_use]
    pub fn opponent(&self) -> Opponent {
        self.opponent
    }

    /// Whether the computer is searching for its move.
    #[must_use]
    pub fn is_thinking(&self) -> bool {
        self.thinking.is_some()
    }

    /// The side the person at this computer plays, when only one side is theirs: side 0
    /// against the computer, the side assigned once a network game is connected, and
    /// `None` when two people share this computer (or before the network game connects).
    #[must_use]
    pub fn local_side(&self) -> Option<u8> {
        match self.opponent {
            Opponent::Computer(_) | Opponent::Tournament(_) => Some(1 - COMPUTER_SIDE),
            Opponent::Human => None,
            Opponent::Lan => self.lan.as_ref().and_then(Lan::local_side),
        }
    }

    /// Whether a person here may move now: the game goes on, and it is neither the
    /// computer's turn nor the network opponent's.
    #[must_use]
    pub fn awaiting_human(&self) -> bool {
        if self.review.is_some() {
            return false;
        }
        let side = self.position.side_to_move();
        let theirs = match self.opponent {
            Opponent::Human => true,
            Opponent::Computer(_) | Opponent::Tournament(_) | Opponent::Lan => {
                self.local_side() == Some(side)
            }
        };
        theirs && self.thinking.is_none() && !self.position.legal_moves().is_empty()
    }

    /// What the status bar says about whose turn it is, while the game goes on. `names`
    /// are the two sides' names, such as "White" and "Black".
    #[must_use]
    pub fn turn_status(&self, names: [&str; 2]) -> String {
        let side = self.position.side_to_move();
        let name = names[usize::from(side)];
        match self.opponent {
            _ if self.is_thinking() => "The computer is thinking...".to_owned(),
            Opponent::Human => format!("{name} to move"),
            Opponent::Computer(_) | Opponent::Tournament(_) | Opponent::Lan => {
                match self.local_side() {
                    None => "Host or join a network game above".to_owned(),
                    Some(local) if local == side => format!("Your turn ({name})"),
                    Some(_) => format!("Waiting for your opponent ({name})"),
                }
            }
        }
    }

    /// What the status bar says once the game is over: "You win!", "{name} wins!" (such
    /// as "The computer wins!") or, with no `winner`, "Draw".
    #[must_use]
    pub fn win_status(&self, winner: Option<u8>, names: [&str; 2]) -> String {
        match winner.map(|side| self.side_name(side, names)) {
            Some("You") => "You win!".to_owned(),
            Some(name) => format!("{name} wins!"),
            None => "Draw".to_owned(),
        }
    }

    /// The name of `side` in messages: "You" for the person here, "The computer" or
    /// "Your opponent" for the other side, or `names` when two people share the computer.
    #[must_use]
    pub fn side_name<'a>(&self, side: u8, names: [&'a str; 2]) -> &'a str {
        match (self.opponent, self.local_side()) {
            (_, Some(local)) if local == side => "You",
            (Opponent::Computer(_) | Opponent::Tournament(_), _) => "The computer",
            (Opponent::Lan, Some(_)) => "Your opponent",
            _ => names[usize::from(side)],
        }
    }

    /// Play `mv` for the person to move, then let the computer reply if it is its turn.
    ///
    /// # Returns
    ///
    /// Whether the move was played; `false` if it is not legal or not a person's turn.
    pub fn play_human(&mut self, mv: G::Move) -> bool {
        if !self.awaiting_human() {
            return false;
        }
        let Some(index) = self
            .position
            .legal_moves()
            .iter()
            .position(|legal| *legal == mv)
        else {
            return false;
        };
        match &mut self.lan {
            // A list of legal moves is far shorter than `u32::MAX`.
            Some(lan) => lan.send_move(
                u32::try_from(self.played.len()).unwrap_or(u32::MAX),
                u32::try_from(index).unwrap_or(u32::MAX),
            ),
            None => self.turns.push(self.played.len()),
        }
        self.advance(mv);
        self.start_computer();
        true
    }

    /// Make `mv`, whoever played it, and forget any hint for the position before it.
    fn advance(&mut self, mv: G::Move) {
        self.position = self.position.play(mv);
        self.played.push(mv);
        sound::cue(Cue::Piece);
        self.hint = None;
        self.hint_search = None;
    }

    fn start_computer(&mut self) {
        if let Some(difficulty) = self.opponent.computer()
            && self.position.side_to_move() == COMPUTER_SIDE
            && !self.position.legal_moves().is_empty()
        {
            let settings = G::ai_settings(difficulty);
            let seed = self.rng.random();
            self.thinking = Some(think(self.position.clone(), settings, seed));
            self.reply_due = Some(Instant::now() + self.reply_delay);
        }
    }

    /// Play the computer's move if its search has finished, or the network opponent's if
    /// it has arrived. Call it every frame: it also moves the network setup along.
    ///
    /// # Returns
    ///
    /// The move played, or `None` while it is still thinking (or not its turn).
    pub fn poll_computer(&mut self) -> Option<G::Move> {
        if let Some(search) = self.hint_search.take() {
            match search.try_finish() {
                // A search that panicked counts as having no move.
                Ok(hint) => self.hint = hint.flatten(),
                Err(still_running) => self.hint_search = Some(still_running),
            }
        }
        if self.lan.is_some() {
            return self.poll_remote();
        }
        if self.thinking.is_none() {
            // A game resumed on the computer's turn has no search running yet.
            self.start_computer();
        }
        if self.reply_due.is_some_and(|due| Instant::now() < due) {
            // The search may be done, but the move waits its turn; the game keeps
            // repainting while the computer is thinking.
            return None;
        }
        match self.thinking.take()?.try_finish().map(Option::flatten) {
            Ok(Some(mv)) => {
                self.advance(mv);
                // Games with extra turns may hand the computer another move.
                self.start_computer();
                Some(mv)
            }
            Ok(None) => None,
            Err(still_running) => {
                self.thinking = Some(still_running);
                None
            }
        }
    }

    /// Play the network opponent's move, if one has arrived and fits this game.
    fn poll_remote(&mut self) -> Option<G::Move> {
        let lan = self.lan.as_mut()?;
        let Some(Message::Move { ply, index }) = lan.poll(&self.key) else {
            return None;
        };
        let their_turn = lan
            .local_side()
            .is_some_and(|side| side != self.position.side_to_move());
        let mv = usize::try_from(index)
            .ok()
            .filter(|_| {
                their_turn && usize::try_from(ply).is_ok_and(|ply| ply == self.played.len())
            })
            .and_then(|index| self.position.legal_moves().into_iter().nth(index));
        let Some(mv) = mv else {
            lan.fail_out_of_step();
            return None;
        };
        self.advance(mv);
        Some(mv)
    }

    /// The opponent picker with a Hint button, and below them the network setup when
    /// playing over the network. Call it every frame in place of [`opponent_picker`].
    ///
    /// # Returns
    ///
    /// The newly chosen opponent when the player picks a different one, otherwise `None`.
    pub fn controls(&mut self, ui: &mut Ui) -> Option<Opponent> {
        self.motion
            .update(ui, self.played.len(), self.played.last().copied());
        let chosen = ui
            .horizontal(|ui| {
                let chosen = opponent_picker(ui, self.opponent, true);
                ui.separator();
                self.hint_button(ui);
                chosen
            })
            .inner;
        if self.hint_search.is_some() {
            // Keep drawing until the hint search finishes.
            ui.ctx().request_repaint();
        }
        if let Some(lan) = &mut self.lan {
            lan.ui(ui, ["move first", "move second"]);
            // Check for the other computer's messages even while nothing else happens.
            ui.ctx().request_repaint_after(lan::POLL_INTERVAL);
        }
        chosen
    }

    /// The Hint button: it starts the computer's strongest search for the person to move.
    /// A network game has no hints, as the other player cannot see them.
    fn hint_button(&mut self, ui: &mut Ui) {
        let can_hint = self.lan.is_none()
            && self.awaiting_human()
            && self.hint.is_none()
            && self.hint_search.is_none();
        let label = if self.hint_search.is_some() {
            "Thinking..."
        } else {
            "Hint"
        };
        if ui
            .add_enabled(can_hint, Button::new(label))
            .on_hover_text("Mark the move the computer would play here")
            .clicked()
        {
            let settings = G::ai_settings(Difficulty::Hard);
            let seed = self.rng.random();
            self.hint_search = Some(think(self.position.clone(), settings, seed));
        }
    }

    /// The suggested move to mark on the board, once the Hint search has found it; `None`
    /// while looking back at an earlier position.
    #[must_use]
    pub fn hint(&self) -> Option<G::Move> {
        self.hint.filter(|_| self.review.is_none())
    }

    /// Hand over the network connection, to carry it into a new game with
    /// [`Self::resume_lan`].
    pub fn take_lan(&mut self) -> Option<Lan> {
        self.lan.take()
    }

    /// Carry on with the network connection of the previous game, now starting this one;
    /// the other computer is told, unless it started the new game.
    pub fn resume_lan(&mut self, lan: Option<Lan>) {
        if let Some(mut lan) = lan {
            lan.restart();
            self.lan = Some(lan);
        }
    }

    /// Use `lan`, already connected, as this game's network connection (for tests).
    #[cfg(test)]
    pub fn attach_lan(&mut self, lan: Lan) {
        self.lan = Some(lan);
    }

    /// Whether the network opponent started a new game, which this side should follow.
    #[must_use]
    pub fn restart_requested(&self) -> bool {
        self.lan.as_ref().is_some_and(Lan::peer_restarted)
    }

    /// How the game ended for the player here, or `None` while it goes on or between two
    /// people at one computer.
    #[must_use]
    pub fn outcome(&self) -> Option<Outcome> {
        let local = self.local_side()?;
        let score = self.position.terminal_score()?;
        // The score is from the side to move; flip it when that is the other side.
        let for_player = if self.position.side_to_move() == local {
            score
        } else {
            -score
        };
        Some(Outcome::from_balance(for_player))
    }

    /// The latest move while it is being animated, with how far along the animation is
    /// (0.0 to 1.0, eased); `None` once it has finished. Keeps the screen repainting
    /// meanwhile.
    #[must_use]
    pub fn motion(&self, ui: &Ui) -> Option<(&G::Move, f32)> {
        self.motion.current(ui).filter(|_| self.review.is_none())
    }

    /// Whether the person is looking back at an earlier position from the move list.
    #[must_use]
    pub fn is_reviewing(&self) -> bool {
        self.review.is_some()
    }

    /// The position to draw: an earlier one while looking back, otherwise the game as it
    /// stands.
    #[must_use]
    pub fn shown(&self) -> &G {
        self.review
            .as_ref()
            .map_or(&self.position, |(_, position)| position)
    }

    /// The numbered move list, with a Back to the game button while looking back.
    /// Clicking a move shows the position after it; the person cannot move until they
    /// return to the game.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw.
    /// * `notation` - Writes each move down, from the position now and the moves played:
    ///   borrowed when the game keeps its own notation, built when it does not.
    pub fn move_list(&mut self, ui: &mut Ui, notation: Notation<G>) {
        let mut reviewing = self.review.as_ref().map(|(count, _)| *count);
        let changed = move_list(ui, &notation(&self.position, &self.played), &mut reviewing);
        if changed {
            self.review = reviewing.map(|count| (count, self.position_after(count)));
        }
    }

    /// The moves played from the start, in order, such as for saving the game in a file
    /// format.
    #[must_use]
    pub fn played(&self) -> &[G::Move] {
        &self.played
    }

    /// Whether there is a move to undo. A network game has no undo: both computers would
    /// have to agree.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.turns.is_empty()
    }

    /// Return to the position before the person's last move, dropping the computer's
    /// reply to it (or its search).
    pub fn undo(&mut self) {
        if let Some(before) = self.turns.pop() {
            self.played.truncate(before);
            self.position = self.position_after(before);
            self.thinking = None;
            self.motion = Motion::default();
            self.review = None;
            self.hint = None;
            self.hint_search = None;
        }
    }

    /// The position after the first `count` moves (all of them when `count` is larger),
    /// replayed from the start.
    #[must_use]
    pub fn position_after(&self, count: usize) -> G {
        self.played
            .iter()
            .take(count)
            .fold(self.start.clone(), |position, mv| position.play(*mv))
    }
}

#[cfg(test)]
mod tests {
    use gameforge_core::ai::Difficulty;
    use gameforge_core::tictactoe::TicTacToe;

    use super::*;

    #[test]
    fn finishes_with_the_search_result() {
        // X has two in the top row; the computer (O) must block at square 2.
        let game = [0, 4, 1]
            .into_iter()
            .fold(TicTacToe::new(), |game, square| game.play(square));
        let mut thinking = think(game, (9, 0.0), 1);

        let reply = loop {
            match thinking.try_finish() {
                Ok(reply) => break reply.flatten(),
                Err(still_running) => {
                    thinking = still_running;
                    std::thread::yield_now();
                }
            }
        };

        assert_eq!(reply, Some(2));
    }

    /// Poll until the computer has moved.
    fn wait_for_reply<G>(game: &mut Match<G>) -> G::Move
    where
        G: SearchGame + 'static,
        G::Move: PartialEq + 'static,
    {
        loop {
            if let Some(mv) = game.poll_computer() {
                return mv;
            }
            assert!(game.is_thinking(), "the computer stopped without a move");
            std::thread::yield_now();
        }
    }

    #[test]
    fn computer_replies_to_the_player_and_undo_drops_both() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Computer(Difficulty::Hard), 1);

        assert!(game.play_human(4));
        assert!(!game.awaiting_human());
        let reply = wait_for_reply(&mut game);

        assert_ne!(reply, 4);
        assert!(game.awaiting_human());
        game.undo();
        assert_eq!(*game.position(), TicTacToe::new());
        assert!(!game.can_undo());
    }

    #[test]
    fn the_computer_waits_before_replying() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Computer(Difficulty::Easy), 1);
        let delay = Duration::from_millis(150);
        game.reply_delay = delay;
        let moved = Instant::now();

        assert!(game.play_human(4));
        wait_for_reply(&mut game);

        assert!(
            moved.elapsed() >= delay,
            "replied after {:?}",
            moved.elapsed()
        );
        assert_eq!(reply_delay(), Duration::ZERO, "tests run without the wait");
    }

    #[test]
    fn every_move_knocks_but_a_refused_one_is_silent() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Computer(Difficulty::Easy), 1);
        sound::take_cues().for_each(drop);

        assert!(!game.play_human(9), "no such square");
        assert_eq!(sound::take_cues().count(), 0);
        assert!(game.play_human(4));
        assert_eq!(sound::take_cues().collect::<Vec<_>>(), [Cue::Piece]);
        wait_for_reply(&mut game);
        assert_eq!(sound::take_cues().collect::<Vec<_>>(), [Cue::Piece]);
    }

    #[test]
    fn earlier_positions_are_replayed_from_the_start() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Human, 1);
        for square in [0, 4, 1] {
            assert!(game.play_human(square));
        }

        assert_eq!(game.position_after(0), TicTacToe::new());
        assert_eq!(game.position_after(1), TicTacToe::new().play(0));
        assert_eq!(game.position_after(99), *game.position());
    }

    #[test]
    fn looking_back_blocks_moves_until_undo_returns_to_the_game() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Human, 1);
        assert!(game.play_human(0));
        assert!(game.play_human(4));
        game.review = Some((1, game.position_after(1)));

        assert!(game.is_reviewing());
        assert_eq!(*game.shown(), TicTacToe::new().play(0));
        assert!(!game.play_human(8), "no moves from an earlier position");
        game.undo();

        assert!(!game.is_reviewing());
        assert_eq!(*game.shown(), TicTacToe::new().play(0));
        assert!(game.play_human(8));
    }

    #[test]
    fn a_hint_is_forgotten_after_undo() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Human, 1);
        assert!(game.play_human(0));
        game.hint = Some(4);

        game.undo();

        assert_eq!(game.hint(), None);
    }

    #[test]
    fn illegal_moves_and_wrong_turns_are_refused() {
        let mut game = Match::new(TicTacToe::new(), Opponent::Human, 1);

        assert!(game.play_human(0));
        assert!(!game.play_human(0), "square taken");
        assert!(game.play_human(1), "a second person plays side 1");
        assert!(!game.is_thinking());
    }

    #[test]
    fn outcomes_are_from_the_players_side_and_only_against_the_computer() {
        let finished = |moves: &[usize], opponent| {
            let position = moves
                .iter()
                .fold(TicTacToe::new(), |game, &square| game.play(square));
            Match::new(position, opponent, 1).outcome()
        };
        let computer = Opponent::Computer(Difficulty::Easy);

        assert_eq!(finished(&[0, 3, 1, 4, 2], computer), Some(Outcome::Won));
        assert_eq!(finished(&[3, 0, 4, 1, 8, 2], computer), Some(Outcome::Lost));
        assert_eq!(
            finished(&[0, 1, 2, 4, 3, 5, 7, 6, 8], computer),
            Some(Outcome::Drawn)
        );
        assert_eq!(finished(&[0, 3, 1, 4, 2], Opponent::Human), None);
        assert_eq!(finished(&[0, 3], computer), None);
    }

    /// Poll `game` until the network opponent's move arrives.
    fn wait_for_remote(game: &mut Match<TicTacToe>) -> usize {
        let start = std::time::Instant::now();
        loop {
            if let Some(mv) = game.poll_computer() {
                return mv;
            }
            assert!(start.elapsed().as_secs() < 5, "timed out");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// Two network games of Tic-Tac-Toe connected to each other.
    fn network_pair() -> (Match<TicTacToe>, Match<TicTacToe>) {
        let (host_link, guest_link) = crate::lan::testing::connected_pair();
        let start = || Match::new(TicTacToe::new(), Opponent::Lan, 1);
        let (mut host, mut guest) = (start(), start());
        host.lan = Some(host_link);
        guest.lan = Some(guest_link);
        (host, guest)
    }

    #[test]
    fn network_players_take_turns_and_see_the_same_board() {
        let (mut host, mut guest) = network_pair();
        assert_eq!((host.local_side(), guest.local_side()), (Some(0), Some(1)));
        assert!(!guest.play_human(4), "the host moves first");

        assert!(host.play_human(4));
        assert!(!host.awaiting_human());
        assert_eq!(wait_for_remote(&mut guest), 4);
        assert!(guest.play_human(0));
        assert_eq!(wait_for_remote(&mut host), 0);

        assert_eq!(host.position(), guest.position());
        assert!(!host.can_undo(), "no undo over the network");
        assert_eq!(host.turn_status(["X", "O"]), "Your turn (X)");
        assert_eq!(
            guest.turn_status(["X", "O"]),
            "Waiting for your opponent (X)"
        );
        assert_eq!(guest.side_name(0, ["X", "O"]), "Your opponent");
    }

    #[test]
    fn a_new_game_on_one_side_restarts_the_other() {
        let (mut host, mut guest) = network_pair();
        assert!(host.play_human(4));
        wait_for_remote(&mut guest);

        let lan = host.take_lan();
        let mut host = Match::new(TicTacToe::new(), Opponent::Lan, 2);
        host.resume_lan(lan);
        let start = std::time::Instant::now();
        while !guest.restart_requested() {
            assert!(start.elapsed().as_secs() < 5, "timed out");
            guest.poll_computer();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        let lan = guest.take_lan();
        let mut guest = Match::new(TicTacToe::new(), Opponent::Lan, 3);
        guest.resume_lan(lan);
        assert!(!guest.restart_requested());
        assert!(host.play_human(8));
        assert_eq!(wait_for_remote(&mut guest), 8);
    }

    #[test]
    fn a_move_out_of_step_ends_the_network_game() {
        let (mut host, mut guest) = network_pair();
        // The guest claims a second move while the host has made none.
        if let Some(lan) = &mut guest.lan {
            lan.send_move(1, 0);
        }

        let start = std::time::Instant::now();
        while host.local_side().is_some() {
            assert!(start.elapsed().as_secs() < 5, "timed out");
            assert_eq!(host.poll_computer(), None);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(host.turn_status(["X", "O"]).starts_with("Host or join"));
    }
}
