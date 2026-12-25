//! Two-player games over the local network: one computer hosts, the other joins.
//!
//! The connection is a plain TCP stream carrying one short text message per line:
//!
//! * `GAMEFORGE-LAN 1 <game>` - the greeting each side sends first; both must name the
//!   same protocol version and game.
//! * `MOVE <ply> <index>` - a move: its number in the game (from 0) and its position in
//!   the mover's list of legal moves. Both sides hold the same position, so that index
//!   names the same move on each, whatever the game.
//! * `NEW` - the sender started a new game.
//! * `DEAL <ply> <seed>` - the host started a game of chance from `seed`, so both sides
//!   roll the same dice; `ply` numbers it among the moves.
//!
//! Nothing secret crosses the wire, and every line is checked: anything unexpected ends
//! the connection.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

use eframe::egui::{self, Ui};
use thiserror::Error;

/// The port a host listens on when it is free; otherwise the system picks one.
pub const DEFAULT_PORT: u16 = 47_474;

/// The protocol name and version in the greeting.
const PROTOCOL: &str = "GAMEFORGE-LAN 1";

/// Longest line accepted, in bytes, newline included. Real messages are far shorter.
const MAX_LINE: u64 = 256;

/// How long joining waits for the host to answer.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// How often the window checks for the other player's messages while connected.
pub const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// A kind of message that travels as one line of text, newline included.
///
/// [`Link`] works with any such kind: [`Message`] for two-player games, and the table
/// messages of card games with several players.
pub trait Wire: Sized + Send + 'static {
    /// Longest line accepted, in bytes, newline included.
    const MAX_LINE: u64;

    /// The message as one line of text, newline included.
    fn encode(&self) -> String;

    /// Read one line (without its newline).
    ///
    /// # Errors
    ///
    /// [`LanError::BadMessage`] for anything that is not a well-formed message.
    fn decode(line: &str) -> Result<Self, LanError>;
}

/// A message between the two computers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The greeting, naming the game.
    Hello {
        /// The game being played, the same on both sides.
        game: String,
    },
    /// A move.
    Move {
        /// The move's number in the game, from 0.
        ply: u32,
        /// The move's position in the mover's list of legal moves.
        index: u32,
    },
    /// The sender started a new game.
    NewGame,
    /// The host started a game of chance whose dice come from `seed`.
    Deal {
        /// The deal's number among the moves sent so far.
        ply: u32,
        /// Seeds the dice on both sides.
        seed: u64,
    },
}

impl Wire for Message {
    const MAX_LINE: u64 = MAX_LINE;

    fn encode(&self) -> String {
        match self {
            Self::Hello { game } => format!("{PROTOCOL} {game}\n"),
            Self::Move { ply, index } => format!("MOVE {ply} {index}\n"),
            Self::NewGame => "NEW\n".to_owned(),
            Self::Deal { ply, seed } => format!("DEAL {ply} {seed}\n"),
        }
    }

    fn decode(line: &str) -> Result<Self, LanError> {
        if let Some(game) = line
            .strip_prefix(PROTOCOL)
            .and_then(|rest| rest.strip_prefix(' '))
        {
            return Ok(Self::Hello {
                game: game.to_owned(),
            });
        }
        let mut words = line.split(' ');
        let message = match (words.next(), words.next(), words.next()) {
            (Some("NEW"), None, None) => Self::NewGame,
            (Some("MOVE"), Some(ply), Some(index)) => Self::Move {
                ply: ply.parse().map_err(|_| LanError::BadMessage)?,
                index: index.parse().map_err(|_| LanError::BadMessage)?,
            },
            (Some("DEAL"), Some(ply), Some(seed)) => Self::Deal {
                ply: ply.parse().map_err(|_| LanError::BadMessage)?,
                seed: seed.parse().map_err(|_| LanError::BadMessage)?,
            },
            _ => return Err(LanError::BadMessage),
        };
        // A well-formed message has nothing after its last word.
        words
            .next()
            .is_none()
            .then_some(message)
            .ok_or(LanError::BadMessage)
    }
}

/// What went wrong with a network game.
#[derive(Debug, Error)]
pub enum LanError {
    /// The network refused, for example no host at that address.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// The address typed to join could not be understood.
    #[error("that address was not found; type it as shown on the host, like 192.168.1.20")]
    BadAddress,
    /// The other side sent something that is not a message.
    #[error("the other computer sent something unexpected")]
    BadMessage,
    /// The other side is running a different version or a different game.
    #[error("the other computer is playing a different game or GameForge version")]
    WrongGame,
    /// The other side's game no longer matches this one.
    #[error("the two games got out of step")]
    OutOfStep,
    /// The other side left.
    #[error("the other player left")]
    Closed,
}

/// An open connection to the other computer.
///
/// A background thread reads its messages into a channel, so checking for one never
/// blocks the window. Dropping the link closes the connection, which also ends that thread.
#[derive(Debug)]
pub struct Link<M = Message> {
    stream: TcpStream,
    incoming: Receiver<Result<M, LanError>>,
    peer: SocketAddr,
}

impl<M: Wire> Link<M> {
    /// Start reading messages from `stream`.
    ///
    /// # Errors
    ///
    /// Any error setting up the stream.
    pub(crate) fn new(stream: TcpStream) -> io::Result<Self> {
        stream.set_nonblocking(false)?;
        // Send each short message at once instead of waiting to batch them.
        stream.set_nodelay(true)?;
        let peer = stream.peer_addr()?;
        let reader = stream.try_clone()?;
        let (sender, incoming) = mpsc::channel();
        thread::spawn(move || {
            let mut reader = BufReader::new(reader);
            let mut line = String::new();
            loop {
                line.clear();
                // `take` caps how much one line may hold, so a stream without newlines
                // cannot use up memory.
                let result = match reader.by_ref().take(M::MAX_LINE).read_line(&mut line) {
                    Ok(0) => Err(LanError::Closed),
                    Ok(_) => line
                        .strip_suffix('\n')
                        .ok_or(LanError::BadMessage)
                        .and_then(|text| M::decode(text.trim_end_matches('\r'))),
                    Err(error) => Err(LanError::Io(error)),
                };
                let failed = result.is_err();
                // A send fails once the link is dropped: nobody is listening, so stop.
                if sender.send(result).is_err() || failed {
                    return;
                }
            }
        });
        Ok(Self {
            stream,
            incoming,
            peer,
        })
    }

    /// Send `message`.
    ///
    /// # Errors
    ///
    /// [`LanError::Io`] if the connection has failed.
    pub fn send(&mut self, message: &M) -> Result<(), LanError> {
        self.stream.write_all(message.encode().as_bytes())?;
        Ok(())
    }

    /// The next message received, if one has arrived.
    #[must_use]
    pub fn receive(&self) -> Option<Result<M, LanError>> {
        match self.incoming.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(LanError::Closed)),
        }
    }

    /// The other computer's address.
    #[must_use]
    pub const fn peer(&self) -> SocketAddr {
        self.peer
    }
}

impl<M> Drop for Link<M> {
    fn drop(&mut self) {
        // Ending the connection tells the other side, and stops the reading thread.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// The address other computers on the network can reach this one at, if it can be found.
pub(crate) fn local_address() -> Option<std::net::IpAddr> {
    // "Connecting" a UDP socket sends nothing; it only makes the system choose the
    // network interface it would use, whose address is then this computer's address on
    // the local network. The target is a private-range address, never contacted.
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(10, 255, 255, 255), 1)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// Listen for one player to join, on [`DEFAULT_PORT`] if it is free.
pub(crate) fn listen() -> io::Result<TcpListener> {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, DEFAULT_PORT))
        .or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)))?;
    // Accepting is checked once a frame, so it must never wait.
    listener.set_nonblocking(true)?;
    Ok(listener)
}

/// Connect to `address` on a background thread, so the window keeps drawing meanwhile.
pub(crate) fn connect(address: &str) -> Receiver<Result<TcpStream, LanError>> {
    let address = address.trim().to_owned();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let result = resolve(&address).and_then(|target| {
            TcpStream::connect_timeout(&target, CONNECT_TIMEOUT).map_err(LanError::from)
        });
        // The window may have moved on; then nobody wants the result.
        let _ = sender.send(result);
    });
    receiver
}

/// The socket address for `address`, adding [`DEFAULT_PORT`] when no port is given.
pub(crate) fn resolve(address: &str) -> Result<SocketAddr, LanError> {
    let with_port = if address.parse::<SocketAddr>().is_ok() || address.contains(':') {
        address.to_owned()
    } else {
        format!("{address}:{DEFAULT_PORT}")
    };
    with_port
        .to_socket_addrs()
        .ok()
        .and_then(|mut found| found.next())
        .ok_or(LanError::BadAddress)
}

/// Where a network game stands, from choosing Host or Join to playing.
#[derive(Debug)]
pub enum Lan {
    /// Choosing to host or join; `address` is the address typed so far.
    Choosing {
        /// The host's address, as typed.
        address: String,
    },
    /// Waiting for a player to join.
    Hosting {
        /// Accepts the joining player.
        listener: TcpListener,
        /// What the joining player should type.
        shown: String,
    },
    /// Connecting to a host.
    Joining {
        /// The host's address, as typed.
        address: String,
        /// Delivers the connection, or why it failed.
        pending: Receiver<Result<TcpStream, LanError>>,
    },
    /// Connected; waiting for the other side's greeting.
    Greeting {
        /// The connection.
        link: Link,
        /// Whether this computer is the host, who moves first.
        host: bool,
    },
    /// Playing.
    Connected {
        /// The connection.
        link: Link,
        /// Whether this computer is the host, who moves first.
        host: bool,
        /// Whether the other player just started a new game, which this side must follow
        /// without announcing it back.
        peer_restarted: bool,
    },
    /// Something went wrong; `message` says what.
    Failed {
        /// What went wrong, for the player.
        message: String,
        /// The address typed before, kept for another try.
        address: String,
    },
}

impl Default for Lan {
    fn default() -> Self {
        Self::Choosing {
            address: String::new(),
        }
    }
}

impl Lan {
    /// The side this computer plays once connected: 0 for the host, 1 for the guest.
    #[must_use]
    pub fn local_side(&self) -> Option<u8> {
        match self {
            Self::Connected { host, .. } => Some(u8::from(!*host)),
            _ => None,
        }
    }

    /// Advance the setup, and return the next message from the other player while
    /// connected. `game` names the game in the greeting.
    pub fn poll(&mut self, game: &str) -> Option<Message> {
        // `take` moves the state out (leaving the default behind) so each arm can move its
        // parts, such as the link, into the next state.
        let (next, message) = match std::mem::take(self) {
            state @ (Self::Choosing { .. } | Self::Failed { .. }) => (state, None),
            Self::Hosting { listener, shown } => match listener.accept() {
                Ok((stream, _)) => (Self::greet(stream, true, game), None),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    (Self::Hosting { listener, shown }, None)
                }
                Err(error) => (Self::failure(&LanError::Io(error), String::new()), None),
            },
            Self::Joining { address, pending } => match pending.try_recv() {
                Ok(Ok(stream)) => (Self::greet(stream, false, game), None),
                Ok(Err(error)) => (Self::failure(&error, address), None),
                Err(TryRecvError::Empty) => (Self::Joining { address, pending }, None),
                Err(TryRecvError::Disconnected) => {
                    (Self::failure(&LanError::Closed, address), None)
                }
            },
            Self::Greeting { link, host } => match link.receive() {
                Some(Ok(Message::Hello { game: theirs })) if theirs == game => (
                    Self::Connected {
                        link,
                        host,
                        peer_restarted: false,
                    },
                    None,
                ),
                Some(Ok(_)) => (Self::failure(&LanError::WrongGame, String::new()), None),
                Some(Err(error)) => (Self::failure(&error, String::new()), None),
                None => (Self::Greeting { link, host }, None),
            },
            Self::Connected {
                link,
                host,
                peer_restarted,
            } => match link.receive() {
                Some(Ok(Message::NewGame)) => (
                    Self::Connected {
                        link,
                        host,
                        peer_restarted: true,
                    },
                    Some(Message::NewGame),
                ),
                Some(Ok(message @ (Message::Move { .. } | Message::Deal { .. }))) => (
                    Self::Connected {
                        link,
                        host,
                        peer_restarted,
                    },
                    Some(message),
                ),
                Some(Ok(Message::Hello { .. })) => {
                    (Self::failure(&LanError::BadMessage, String::new()), None)
                }
                Some(Err(error)) => (Self::failure(&error, String::new()), None),
                None => (
                    Self::Connected {
                        link,
                        host,
                        peer_restarted,
                    },
                    None,
                ),
            },
        };
        *self = next;
        message
    }

    /// Send a move while connected; a failure ends the connection.
    pub fn send_move(&mut self, ply: u32, index: u32) {
        self.send(&Message::Move { ply, index });
    }

    /// Follow a new game: tell the other player, unless they started it.
    pub fn restart(&mut self) {
        if let Self::Connected { peer_restarted, .. } = self {
            if *peer_restarted {
                *peer_restarted = false;
            } else {
                self.send(&Message::NewGame);
            }
        }
    }

    /// Whether the other player started a new game that this side has not followed yet.
    #[must_use]
    pub fn peer_restarted(&self) -> bool {
        matches!(
            self,
            Self::Connected {
                peer_restarted: true,
                ..
            }
        )
    }

    /// End the connection because the two games disagree.
    pub fn fail_out_of_step(&mut self) {
        *self = Self::failure(&LanError::OutOfStep, String::new());
    }

    /// Send `message` while connected; a failure ends the connection.
    pub fn send(&mut self, message: &Message) {
        if let Self::Connected { link, .. } = self
            && let Err(error) = link.send(message)
        {
            *self = Self::failure(&error, String::new());
        }
    }

    /// Set up a fresh connection and send the greeting.
    fn greet(stream: TcpStream, host: bool, game: &str) -> Self {
        let greeted = Link::new(stream)
            .map_err(LanError::from)
            .and_then(|mut link| {
                link.send(&Message::Hello {
                    game: game.to_owned(),
                })?;
                Ok(link)
            });
        match greeted {
            Ok(link) => Self::Greeting { link, host },
            Err(error) => Self::failure(&error, String::new()),
        }
    }

    fn failure(error: &LanError, address: String) -> Self {
        Self::Failed {
            message: format!("Network game ended: {error}."),
            address,
        }
    }

    /// The setup panel: Host and Join, then the connection's state.
    ///
    /// # Arguments
    ///
    /// * `ui` - Where to draw the panel.
    /// * `roles` - What the host and the guest do, finishing "you ...", such as
    ///   `["move first", "move second"]`.
    pub fn ui(&mut self, ui: &mut Ui, roles: [&str; 2]) {
        let mut next = None;
        ui.horizontal(|ui| match self {
            Self::Choosing { address } => {
                if ui.button("Host").clicked() {
                    next = Some(match listen() {
                        Ok(listener) => Self::hosting(listener),
                        Err(error) => Self::failure(&LanError::Io(error), String::new()),
                    });
                }
                ui.weak("or join at");
                ui.add(
                    egui::TextEdit::singleline(address)
                        .hint_text("host address")
                        .desired_width(160.0),
                );
                if ui
                    .add_enabled(!address.trim().is_empty(), egui::Button::new("Join"))
                    .clicked()
                {
                    next = Some(Self::Joining {
                        pending: connect(address),
                        address: address.clone(),
                    });
                }
            }
            Self::Hosting { shown, .. } => {
                ui.label(format!(
                    "Waiting for a player. On the other computer choose LAN and join {shown}"
                ));
                if ui.button("Cancel").clicked() {
                    next = Some(Self::default());
                }
            }
            Self::Joining { address, .. } => {
                ui.label(format!("Connecting to {address}..."));
                if ui.button("Cancel").clicked() {
                    next = Some(Self::Choosing {
                        address: address.clone(),
                    });
                }
            }
            Self::Greeting { .. } => {
                ui.label("Connected; checking the other computer's game...");
            }
            Self::Connected { link, host, .. } => {
                let role = roles[usize::from(!*host)];
                ui.label(format!(
                    "Playing {} over the network; you {role}.",
                    link.peer
                ));
            }
            Self::Failed { message, address } => {
                ui.label(message.as_str());
                if ui.button("Try again").clicked() {
                    next = Some(Self::Choosing {
                        address: address.clone(),
                    });
                }
            }
        });
        if let Some(next) = next {
            *self = next;
        }
    }

    fn hosting(listener: TcpListener) -> Self {
        let port = listener
            .local_addr()
            .map_or(DEFAULT_PORT, |address| address.port());
        let host = local_address()
            .map_or_else(|| "this computer's address".to_owned(), |ip| ip.to_string());
        let shown = if port == DEFAULT_PORT {
            host
        } else {
            format!("{host}:{port}")
        };
        Self::Hosting { listener, shown }
    }
}

/// Test helpers that connect two network games inside one process.
#[cfg(test)]
pub mod testing {
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    /// Poll both sides until `done` holds, or panic after a few seconds.
    fn poll_until(host: &mut Lan, guest: &mut Lan, mut done: impl FnMut(&Lan, &Lan) -> bool) {
        let start = Instant::now();
        while !done(host, guest) {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            host.poll("test");
            guest.poll("test");
            thread::sleep(Duration::from_millis(2));
        }
    }

    /// A host and a guest connected over the loopback address, for tests.
    pub fn connected_pair() -> (Lan, Lan) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("address").port();
        let mut host = Lan::Hosting {
            listener,
            shown: String::new(),
        };
        let mut guest = Lan::Joining {
            address: format!("127.0.0.1:{port}"),
            pending: connect(&format!("127.0.0.1:{port}")),
        };
        poll_until(&mut host, &mut guest, |host, guest| {
            host.local_side().is_some() && guest.local_side().is_some()
        });
        (host, guest)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::testing::connected_pair;
    use super::*;

    #[test]
    fn messages_round_trip_and_junk_is_refused() {
        for message in [
            Message::Hello {
                game: "chess".to_owned(),
            },
            Message::Move { ply: 12, index: 3 },
            Message::NewGame,
            Message::Deal {
                ply: 4,
                seed: u64::MAX,
            },
        ] {
            let line = message.encode();
            assert_eq!(Message::decode(line.trim_end()).ok(), Some(message));
        }
        for junk in [
            "",
            "MOVE",
            "MOVE 1",
            "MOVE a 2",
            "MOVE 1 2 3",
            "NEW now",
            "DEAL 1",
            "DEAL 1 -2",
            "HELLO",
        ] {
            assert!(Message::decode(junk).is_err(), "{junk:?}");
        }
    }

    #[test]
    fn addresses_get_the_default_port() {
        assert_eq!(
            resolve("127.0.0.1").ok(),
            Some(SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT)))
        );
        assert_eq!(
            resolve("127.0.0.1:9000").ok(),
            Some(SocketAddr::from(([127, 0, 0, 1], 9000)))
        );
        assert!(matches!(
            resolve("not an address"),
            Err(LanError::BadAddress)
        ));
    }

    #[test]
    fn host_and_guest_connect_exchange_moves_and_restart() {
        let (mut host, mut guest) = connected_pair();
        assert_eq!((host.local_side(), guest.local_side()), (Some(0), Some(1)));

        host.send_move(0, 7);
        let start = Instant::now();
        let received = loop {
            if let Some(message) = guest.poll("test") {
                break message;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(received, Message::Move { ply: 0, index: 7 });

        guest.restart();
        let start = Instant::now();
        while host.poll("test") != Some(Message::NewGame) {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            thread::sleep(Duration::from_millis(2));
        }
        assert!(host.peer_restarted());
        // Following the guest's new game does not announce one back.
        host.restart();
        assert!(!host.peer_restarted());
    }

    #[test]
    fn a_player_leaving_ends_the_game_for_the_other() {
        let (host, mut guest) = connected_pair();

        drop(host);
        let start = Instant::now();
        while guest.local_side().is_some() {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            guest.poll("test");
            thread::sleep(Duration::from_millis(2));
        }

        assert!(matches!(guest, Lan::Failed { ref message, .. } if message.contains("left")));
    }

    #[test]
    fn different_games_refuse_each_other() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("address").port();
        let mut host = Lan::Hosting {
            listener,
            shown: String::new(),
        };
        let mut guest = Lan::Joining {
            address: String::new(),
            pending: connect(&format!("127.0.0.1:{port}")),
        };
        let start = Instant::now();
        while !matches!(host, Lan::Failed { .. }) {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            host.poll("chess");
            guest.poll("checkers");
            thread::sleep(Duration::from_millis(2));
        }

        assert!(matches!(host, Lan::Failed { ref message, .. } if message.contains("different")));
    }
}
