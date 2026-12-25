//! Turn management for two-player games: undo history, computer opponents that think on
//! a background thread so the window keeps drawing (and animating) while a deep search
//! runs, and opponents on another computer of the local network.

use std::thread::JoinHandle;

use eframe::egui::Ui;
use gameforge_core::ai::SearchGame;
use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};

use super::{Motion, Opponent, opponent_picker};
use crate::lan::{self, Lan, Message};
use crate::sound::{self, Cue};
use crate::stats::Outcome;

/// A computer move being searched on its own thread.
///
/// Dropping it abandons the result; the thread finishes its search and exits on its own.
#[derive(Debug)]
pub struct Thinking<M> {
    handle: JoinHandle<Option<M>>,
}

impl<M: Send + 'static> Thinking<M> {
    /// Start choosing a move in `game` for its side to move.
    ///
    /// # Arguments
    ///
    /// * `game` - The position, moved to the search thread.
    /// * `(depth, random_chance)` - Search settings, as from a game's `ai_settings`.
    /// * `seed` - Seeds the random choices, so tests can repeat a game.
    pub fn start<G>(game: G, (depth, random_chance): (u32, f64), seed: u64) -> Self
    where
        // `'static` means the position owns all its data, so it can move to another
        // thread; `SearchGame` already requires `Send + Sync`.
        G: SearchGame<Move = M> + 'static,
    {
        let handle = std::thread::spawn(move || {
            let mut rng = StdRng::seed_from_u64(seed);
            game.choose_move(depth, random_chance, &mut rng)
        });
        Self { handle }
    }

    /// The search result if the thread is done, or the still-running search back.
    ///
    /// # Errors
    ///
    /// Returns `Err(self)` while the search is still running, so the caller can keep it.
    pub fn try_finish(self) -> Result<Option<M>, Self> {
        if self.handle.is_finished() {
            // A search that panicked counts as having no move.
            Ok(self.handle.join().ok().flatten())
        } else {
            Err(self)
        }
    }
}

/// A game between the player and the computer, a second player at the same computer, or
/// a second player on another computer of the network.
///
/// It holds the position, the positions before each human move (for undo), the computer's
/// search while it runs, and the network connection. The computer, when there is one,
/// plays side 1; over the network the host plays side 0.
#[derive(Debug, Serialize, Deserialize)]
pub struct Match<G: SearchGame> {
    position: G,
    history: Vec<G>,
    opponent: Opponent,
    /// Not saved: a resumed game seeds a new generator.
    #[serde(skip, default = "gameforge_core::fresh_rng")]
    rng: StdRng,
    /// Not saved: a resumed game starts the search again (see [`Match::poll_computer`]).
    #[serde(skip)]
    thinking: Option<Thinking<G::Move>>,
    /// The network game, when playing over the network. A network game is never saved:
    /// writing one out fails, so the launcher keeps no copy of it.
    #[serde(serialize_with = "refuse_network", skip_deserializing)]
    lan: Option<Lan>,
    /// Moves played since the start, which numbers the moves sent over the network.
    plies: u32,
    /// Names the game in a network greeting: both computers must name the same one.
    key: String,
    /// The latest move, while the game animates it. Not saved, like any animation.
    #[serde(skip)]
    latest: Option<G::Move>,
    #[serde(skip)]
    motion: Motion<G::Move>,
}

/// Serialize a game's missing network connection as nothing, and refuse to write out a
/// game that has one: the other computer could not pick up where it left off.
#[allow(clippy::ref_option)] // serde's `serialize_with` passes the field by reference
fn refuse_network<S: serde::Serializer>(
    lan: &Option<Lan>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match lan {
        Some(_) => Err(serde::ser::Error::custom("network games are not saved")),
        None => serializer.serialize_none(),
    }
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
            position,
            history: Vec::new(),
            opponent,
            rng: StdRng::seed_from_u64(seed),
            thinking: None,
            lan: (opponent == Opponent::Lan).then(Lan::default),
            plies: 0,
            // `type_name` is the same on both computers when they run the same version.
            key: std::any::type_name::<G>().to_owned(),
            latest: None,
            motion: Motion::default(),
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
            Opponent::Computer(_) => Some(1 - COMPUTER_SIDE),
            Opponent::Human => None,
            Opponent::Lan => self.lan.as_ref().and_then(Lan::local_side),
        }
    }

    /// Whether a person here may move now: the game goes on, and it is neither the
    /// computer's turn nor the network opponent's.
    #[must_use]
    pub fn awaiting_human(&self) -> bool {
        let side = self.position.side_to_move();
        let theirs = match self.opponent {
            Opponent::Human => true,
            Opponent::Computer(_) | Opponent::Lan => self.local_side() == Some(side),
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
            Opponent::Computer(_) | Opponent::Lan => match self.local_side() {
                None => "Host or join a network game above".to_owned(),
                Some(local) if local == side => format!("Your turn ({name})"),
                Some(_) => format!("Waiting for your opponent ({name})"),
            },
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
            (Opponent::Computer(_), _) => "The computer",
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
            Some(lan) => lan.send_move(self.plies, u32::try_from(index).unwrap_or(u32::MAX)),
            None => self.history.push(self.position.clone()),
        }
        self.position = self.position.play(mv);
        self.plies += 1;
        self.latest = Some(mv);
        sound::cue(Cue::Piece);
        self.start_computer();
        true
    }

    fn start_computer(&mut self) {
        if let Opponent::Computer(difficulty) = self.opponent
            && self.position.side_to_move() == COMPUTER_SIDE
            && !self.position.legal_moves().is_empty()
        {
            let settings = G::ai_settings(difficulty);
            let seed = self.rng.random();
            self.thinking = Some(Thinking::start(self.position.clone(), settings, seed));
        }
    }

    /// Play the computer's move if its search has finished, or the network opponent's if
    /// it has arrived. Call it every frame: it also moves the network setup along.
    ///
    /// # Returns
    ///
    /// The move played, or `None` while it is still thinking (or not its turn).
    pub fn poll_computer(&mut self) -> Option<G::Move> {
        if self.lan.is_some() {
            return self.poll_remote();
        }
        if self.thinking.is_none() {
            // A game resumed on the computer's turn has no search running yet.
            self.start_computer();
        }
        match self.thinking.take()?.try_finish() {
            Ok(Some(mv)) => {
                self.position = self.position.play(mv);
                self.plies += 1;
                self.latest = Some(mv);
                sound::cue(Cue::Piece);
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
            .filter(|_| their_turn && ply == self.plies)
            .and_then(|index| self.position.legal_moves().into_iter().nth(index));
        let Some(mv) = mv else {
            lan.fail_out_of_step();
            return None;
        };
        self.position = self.position.play(mv);
        self.plies += 1;
        self.latest = Some(mv);
        sound::cue(Cue::Piece);
        Some(mv)
    }

    /// The opponent picker, and below it the network setup when playing over the network.
    /// Call it every frame in place of [`opponent_picker`].
    ///
    /// # Returns
    ///
    /// The newly chosen opponent when the player picks a different one, otherwise `None`.
    pub fn controls(&mut self, ui: &mut Ui) -> Option<Opponent> {
        // Moves numbered from 0 fit a usize on every platform this builds for.
        let played = usize::try_from(self.plies).unwrap_or(usize::MAX);
        self.motion.update(ui, played, self.latest);
        let chosen = opponent_picker(ui, self.opponent, true);
        if let Some(lan) = &mut self.lan {
            lan.ui(ui);
            // Check for the other computer's messages even while nothing else happens.
            ui.ctx().request_repaint_after(lan::POLL_INTERVAL);
        }
        chosen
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
        self.motion.current(ui)
    }

    /// Whether there is a move to undo. A network game has no undo: both computers would
    /// have to agree.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.history.is_empty()
    }

    /// Return to the position before the person's last move, dropping the computer's
    /// reply to it (or its search).
    pub fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            self.position = previous;
            self.thinking = None;
            self.latest = None;
            self.motion = Motion::default();
        }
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
        let mut thinking = Thinking::start(game, (9, 0.0), 1);

        let reply = loop {
            match thinking.try_finish() {
                Ok(reply) => break reply,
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
