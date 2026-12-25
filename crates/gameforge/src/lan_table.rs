//! Card tables over the local network: one computer hosts, and up to one player per other
//! seat joins it. Seats nobody takes are played by the computer.
//!
//! The host holds the real game. It sends each guest only that guest's view of the game
//! (their own cards, the cards on the table, and how many cards the others hold), and the
//! guests send back the actions they choose, which the host checks against the rules.
//! The connection is a plain TCP stream carrying one message per line:
//!
//! * `GAMEFORGE-TABLE 1 <game>` - the greeting each side sends first; both must name the
//!   same protocol version and game.
//! * `SEAT <seat> <people>` - the host seats a guest: its seat, and a bit for each seat a
//!   person plays (bit 0 for seat 0), both as the host numbers the seats.
//! * `VIEW <number> <ron>` - the host sends the guest's view of the game, written in RON (a
//!   text format like Python literals), numbering the views it sends that guest from 1.
//! * `ACT <number> <ron>` - a guest's action, in RON, with the number of the view it was
//!   chosen from. The host plays at most one action per view and ignores actions chosen
//!   from older views, so a repeated click can never act twice.
//!
//! Anything unexpected from a guest unseats it; anything unexpected from the host ends the
//! game for that guest.

use std::marker::PhantomData;
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::{io, mem};

use eframe::egui::{self, Ui};
use gameforge_core::table::{Seated, turned_seat};

use crate::lan::{
    DEFAULT_PORT, LanError, Link, POLL_INTERVAL, Wire, connect, listen, local_address,
};

/// The protocol name and version in the greeting.
const PROTOCOL: &str = "GAMEFORGE-TABLE 1";

/// Longest line accepted, in bytes, newline included: room for the largest view.
const MAX_LINE: u64 = 64 * 1024;

/// A message between the host and one guest.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TableMessage {
    /// The greeting, naming the game.
    Hello(String),
    /// The host seats the guest.
    Seat {
        /// The guest's seat, as the host numbers them.
        seat: usize,
        /// A bit for each seat a person plays, as the host numbers them.
        people: u32,
    },
    /// The guest's view of the game, in RON, with its number.
    View(u64, String),
    /// A guest's action, in RON, with the number of the view it was chosen from.
    Act(u64, String),
}

impl Wire for TableMessage {
    const MAX_LINE: u64 = MAX_LINE;

    fn encode(&self) -> String {
        match self {
            Self::Hello(game) => format!("{PROTOCOL} {game}\n"),
            Self::Seat { seat, people } => format!("SEAT {seat} {people}\n"),
            Self::View(number, view) => format!("VIEW {number} {view}\n"),
            Self::Act(number, action) => format!("ACT {number} {action}\n"),
        }
    }

    fn decode(line: &str) -> Result<Self, LanError> {
        if let Some(game) = line
            .strip_prefix(PROTOCOL)
            .and_then(|rest| rest.strip_prefix(' '))
        {
            return Ok(Self::Hello(game.to_owned()));
        }
        // `split_once` splits at the first space only, like Python's `str.split(' ', 1)`.
        let numbered = |rest: &str| -> Result<(u64, String), LanError> {
            let (number, text) = rest.split_once(' ').ok_or(LanError::BadMessage)?;
            let number = number.parse().map_err(|_| LanError::BadMessage)?;
            Ok((number, text.to_owned()))
        };
        if let Some(rest) = line.strip_prefix("VIEW ") {
            let (number, view) = numbered(rest)?;
            return Ok(Self::View(number, view));
        }
        if let Some(rest) = line.strip_prefix("ACT ") {
            let (number, action) = numbered(rest)?;
            return Ok(Self::Act(number, action));
        }
        let mut words = line.split(' ');
        match (words.next(), words.next(), words.next(), words.next()) {
            (Some("SEAT"), Some(seat), Some(people), None) => Ok(Self::Seat {
                seat: seat.parse().map_err(|_| LanError::BadMessage)?,
                people: people.parse().map_err(|_| LanError::BadMessage)?,
            }),
            _ => Err(LanError::BadMessage),
        }
    }
}

/// A guest connected to the host's lobby.
#[derive(Debug)]
struct Joined {
    link: Link<TableMessage>,
    /// Whether its greeting named the right game.
    greeted: bool,
}

/// A guest seated at the host's table.
#[derive(Debug)]
struct Guest {
    link: Link<TableMessage>,
    seat: usize,
    /// The last view sent, so an unchanged view is not sent again.
    sent: String,
    /// The number of the last view sent.
    number: u64,
    /// Whether an action chosen from that view has been played.
    answered: bool,
}

/// Where a network table stands, from choosing Host or Join to playing.
#[derive(Debug)]
enum Table {
    /// Choosing to host or join; `address` is the address typed so far.
    Choosing { address: String },
    /// The host waits for players until it starts the game.
    Lobby {
        listener: TcpListener,
        /// What joining players should type.
        shown: String,
        joined: Vec<Joined>,
    },
    /// Connecting to a host.
    Joining {
        address: String,
        pending: Receiver<Result<TcpStream, LanError>>,
    },
    /// Connected to a host, waiting to be seated.
    Waiting {
        link: Link<TableMessage>,
        greeted: bool,
    },
    /// The host, playing with its seated guests.
    Hosting { guests: Vec<Guest> },
    /// A guest, playing at the host's table.
    Seated {
        link: Link<TableMessage>,
        /// The guest's seat, as the host numbers them.
        seat: usize,
    },
    /// Something went wrong; `message` says what.
    Failed { message: String, address: String },
}

impl Default for Table {
    fn default() -> Self {
        Self::Choosing {
            address: String::new(),
        }
    }
}

/// Something that happened at the table, for the game to act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableEvent {
    /// The host started the game: deal afresh.
    Started,
    /// A guest left; the computer takes over its seat.
    Left(usize),
    /// The host is gone, or sent something unexpected: the game here cannot go on.
    Ended,
}

/// A card game shared over the network, as one side sees it.
///
/// `G` is the game. On the host, [`NetTable::update`] plays the guests' actions on the real
/// game and [`NetTable::publish`] sends each guest its view; on a guest, `update` replaces
/// the game with the latest view and [`NetTable::send`] sends the guest's actions.
#[derive(Debug)]
pub struct NetTable<G> {
    table: Table,
    /// Names the game in the greeting.
    key: &'static str,
    /// The seats guests take, in the order they joined.
    guest_seats: &'static [usize],
    /// Seats at the table.
    seats: usize,
    /// A bit for each seat a person plays, as this side numbers the seats.
    people: u32,
    /// The number of the latest view a guest has received, 0 before the first.
    viewed: u64,
    // `PhantomData` marks that the table works with games of type `G` without holding one.
    game: PhantomData<fn() -> G>,
}

impl<G: Seated> NetTable<G> {
    /// A table not yet connected, offering Host and Join.
    ///
    /// # Arguments
    ///
    /// * `key` - Names the game; both sides must name the same one.
    /// * `seats` - Seats at the table, the host at seat 0.
    /// * `guest_seats` - The seats guests take, in the order they join; at most this many
    ///   guests may join.
    #[must_use]
    pub fn new(key: &'static str, seats: usize, guest_seats: &'static [usize]) -> Self {
        Self {
            table: Table::default(),
            key,
            guest_seats,
            seats,
            people: 1,
            viewed: 0,
            game: PhantomData,
        }
    }

    /// Whether this side is a guest at someone else's table, whose game is only a view.
    #[must_use]
    pub const fn is_guest(&self) -> bool {
        matches!(self.table, Table::Waiting { .. } | Table::Seated { .. })
    }

    /// Whether a guest is waiting for its first view of the game.
    #[must_use]
    pub const fn awaiting_view(&self) -> bool {
        self.is_guest() && self.viewed == 0
    }

    /// A bit for each seat a person plays, here or on another computer (numbered from this
    /// side, bit 0 being this player).
    #[must_use]
    pub const fn people(&self) -> u32 {
        if self.is_playing() { self.people } else { 1 }
    }

    /// Whether a person, here or on another computer, plays `seat` (numbered from this
    /// side, seat 0 being this player).
    #[must_use]
    pub const fn is_person(&self, seat: usize) -> bool {
        self.people() & (1 << seat) != 0
    }

    /// Whether the game here is shared with other computers, as host or guest.
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        matches!(self.table, Table::Hosting { .. } | Table::Seated { .. })
    }

    /// A guest's seat as the host numbers them (for tests).
    #[cfg(test)]
    const fn host_seat(&self) -> Option<usize> {
        match self.table {
            Table::Seated { seat, .. } => Some(seat),
            _ => None,
        }
    }

    /// Advance the connection, and play what arrived on `game`: on the host, each guest's
    /// valid actions; on a guest, the latest view.
    ///
    /// # Returns
    ///
    /// What happened that the game should act on, oldest first.
    pub fn update(&mut self, game: &mut G) -> Vec<TableEvent> {
        let mut events = Vec::new();
        self.table = match mem::take(&mut self.table) {
            state @ (Table::Choosing { .. } | Table::Failed { .. }) => state,
            Table::Lobby {
                listener,
                shown,
                joined,
            } => self.poll_lobby(listener, shown, joined),
            Table::Joining { address, pending } => match pending.try_recv() {
                Ok(Ok(stream)) => self.greet(stream),
                Ok(Err(error)) => failure(&error, address),
                Err(TryRecvError::Empty) => Table::Joining { address, pending },
                Err(TryRecvError::Disconnected) => failure(&LanError::Closed, address),
            },
            Table::Waiting { link, greeted } => self.poll_waiting(link, greeted),
            Table::Hosting { mut guests } => {
                Self::poll_guests(&mut guests, game, &mut events);
                Table::Hosting { guests }
            }
            Table::Seated { link, seat } => {
                let state = self.poll_host(link, seat, game);
                if matches!(state, Table::Failed { .. }) {
                    events.push(TableEvent::Ended);
                }
                state
            }
        };
        if let Table::Hosting { guests } = &self.table {
            self.people = guests
                .iter()
                .fold(1, |people, guest| people | 1 << guest.seat);
        }
        events
    }

    /// Send each guest its view of `game` when it has changed. Call it on the host after
    /// every frame's play; elsewhere it does nothing.
    pub fn publish(&mut self, game: &G) {
        let Table::Hosting { guests } = &mut self.table else {
            return;
        };
        guests.retain_mut(|guest| {
            let Ok(view) = ron::to_string(&game.view(guest.seat)) else {
                return true;
            };
            if view == guest.sent {
                return true;
            }
            guest.number += 1;
            guest.answered = false;
            let sent = guest
                .link
                .send(&TableMessage::View(guest.number, view.clone()))
                .is_ok();
            guest.sent = view;
            sent
        });
    }

    /// Send a guest's `action` to the host.
    pub fn send(&mut self, action: &G::Action) {
        if let Table::Seated { link, .. } = &mut self.table
            && let Ok(text) = ron::to_string(action)
            && let Err(error) = link.send(&TableMessage::Act(self.viewed, text))
        {
            self.table = failure(&error, String::new());
        }
    }

    /// The setup panel: Host and Join, then the lobby, then the connection's state.
    ///
    /// # Returns
    ///
    /// [`TableEvent::Started`] when the host starts the game this frame.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<TableEvent> {
        let mut next = None;
        let mut started = false;
        let capacity = self.guest_seats.len();
        ui.horizontal_wrapped(|ui| match &mut self.table {
            Table::Choosing { address } => {
                if ui.button("Host a table").clicked() {
                    next = Some(match listen() {
                        Ok(listener) => lobby(listener),
                        Err(error) => failure(&LanError::Io(error), String::new()),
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
                    next = Some(Table::Joining {
                        pending: connect(address),
                        address: address.clone(),
                    });
                }
            }
            Table::Lobby { shown, joined, .. } => {
                let count = joined.iter().filter(|guest| guest.greeted).count();
                ui.label(format!(
                    "{count} of {capacity} players joined. On the other computers open this \
                     game, choose Network and join {shown}. The computer plays any empty seat."
                ));
                if ui.button("Start").clicked() {
                    started = true;
                }
                if ui.button("Cancel").clicked() {
                    next = Some(Table::default());
                }
            }
            Table::Joining { address, .. } => {
                ui.label(format!("Connecting to {address}..."));
                if ui.button("Cancel").clicked() {
                    next = Some(Table::Choosing {
                        address: address.clone(),
                    });
                }
            }
            Table::Waiting { .. } => {
                ui.label("Connected; waiting for the host to start the game...");
            }
            Table::Hosting { guests } => {
                ui.label(match guests.len() {
                    0 => "Hosting: every other player has left; the computer plays for them."
                        .to_owned(),
                    1 => "Hosting 1 player over the network.".to_owned(),
                    count => format!("Hosting {count} players over the network."),
                });
            }
            Table::Seated { link, .. } => {
                ui.label(format!("Playing at {}'s table.", link.peer()));
            }
            Table::Failed { message, address } => {
                ui.label(message.as_str());
                if ui.button("Try again").clicked() {
                    next = Some(Table::Choosing {
                        address: address.clone(),
                    });
                }
            }
        });
        if let Some(next) = next {
            self.table = next;
        }
        // Check for the other computers' messages even while nothing else happens.
        ui.ctx().request_repaint_after(POLL_INTERVAL);
        (started && self.start()).then_some(TableEvent::Started)
    }

    /// Seat the greeted guests and start playing, returning whether the lobby was open.
    fn start(&mut self) -> bool {
        let Table::Lobby { joined, .. } = mem::take(&mut self.table) else {
            return false;
        };
        let mut guests: Vec<Guest> = joined
            .into_iter()
            .filter(|guest| guest.greeted)
            .zip(self.guest_seats)
            .map(|(joined, &seat)| Guest {
                link: joined.link,
                seat,
                sent: String::new(),
                number: 0,
                answered: false,
            })
            .collect();
        let people = guests
            .iter()
            .fold(1, |people, guest| people | 1 << guest.seat);
        guests.retain_mut(|guest| {
            guest
                .link
                .send(&TableMessage::Seat {
                    seat: guest.seat,
                    people,
                })
                .is_ok()
        });
        self.people = people;
        self.table = Table::Hosting { guests };
        true
    }

    /// Accept joining players while there is room, and read their greetings.
    fn poll_lobby(&self, listener: TcpListener, shown: String, mut joined: Vec<Joined>) -> Table {
        match listener.accept() {
            Ok((stream, _)) if joined.len() < self.guest_seats.len() => {
                if let Ok(mut link) = Link::new(stream)
                    && link.send(&TableMessage::Hello(self.key.to_owned())).is_ok()
                {
                    joined.push(Joined {
                        link,
                        greeted: false,
                    });
                }
            }
            // A full table turns the player away: dropping the stream closes it.
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return failure(&LanError::Io(error), String::new()),
        }
        joined.retain_mut(|guest| {
            loop {
                match guest.link.receive() {
                    None => return true,
                    Some(Ok(TableMessage::Hello(game))) if !guest.greeted && game == self.key => {
                        guest.greeted = true;
                    }
                    Some(_) => return false,
                }
            }
        });
        Table::Lobby {
            listener,
            shown,
            joined,
        }
    }

    /// Read the guests' actions and play them; unseat any guest that leaves or misbehaves.
    fn poll_guests(guests: &mut Vec<Guest>, game: &mut G, events: &mut Vec<TableEvent>) {
        guests.retain_mut(|guest| {
            loop {
                match guest.link.receive() {
                    None => return true,
                    Some(Ok(TableMessage::Act(number, text))) => {
                        let Ok(action) = ron::from_str::<G::Action>(&text) else {
                            events.push(TableEvent::Left(guest.seat));
                            return false;
                        };
                        // One action per view, chosen from the latest one. A refused action
                        // changes nothing, and the guest may choose again.
                        if number == guest.number && !guest.answered {
                            guest.answered = game.act(guest.seat, action).is_ok();
                        }
                    }
                    Some(_) => {
                        events.push(TableEvent::Left(guest.seat));
                        return false;
                    }
                }
            }
        });
    }

    /// Set up a fresh connection to the host and send the greeting.
    fn greet(&self, stream: TcpStream) -> Table {
        let greeted = Link::new(stream)
            .map_err(LanError::from)
            .and_then(|mut link| {
                link.send(&TableMessage::Hello(self.key.to_owned()))?;
                Ok(link)
            });
        match greeted {
            Ok(link) => Table::Waiting {
                link,
                greeted: false,
            },
            Err(error) => failure(&error, String::new()),
        }
    }

    /// Read the host's greeting, then wait to be seated.
    fn poll_waiting(&mut self, link: Link<TableMessage>, mut greeted: bool) -> Table {
        loop {
            match link.receive() {
                None => return Table::Waiting { link, greeted },
                Some(Ok(TableMessage::Hello(game))) if !greeted && game == self.key => {
                    greeted = true;
                }
                Some(Ok(TableMessage::Hello(_))) => {
                    return failure(&LanError::WrongGame, String::new());
                }
                Some(Ok(TableMessage::Seat { seat, people })) if greeted && seat < self.seats => {
                    // Turn the host's numbering so this guest's seat is seat 0.
                    self.people = (0..self.seats)
                        .filter(|&other| people & (1 << other) != 0)
                        .fold(0, |mask, other| {
                            mask | 1 << turned_seat(other, seat, self.seats)
                        });
                    self.viewed = 0;
                    return Table::Seated { link, seat };
                }
                Some(Ok(_)) => return failure(&LanError::BadMessage, String::new()),
                Some(Err(error)) => return failure(&error, String::new()),
            }
        }
    }

    /// Read the host's views; only the latest one matters.
    fn poll_host(&mut self, link: Link<TableMessage>, seat: usize, game: &mut G) -> Table {
        loop {
            match link.receive() {
                None => return Table::Seated { link, seat },
                Some(Ok(TableMessage::View(number, text))) => match ron::from_str::<G>(&text) {
                    Ok(view) => {
                        *game = view;
                        self.viewed = number;
                    }
                    Err(_) => return failure(&LanError::BadMessage, String::new()),
                },
                Some(Ok(_)) => return failure(&LanError::BadMessage, String::new()),
                Some(Err(error)) => return failure(&error, String::new()),
            }
        }
    }
}

/// The Network button of a card game: it opens the table setup, and once open becomes
/// Leave network, which closes it.
///
/// # Arguments
///
/// * `ui` - Where the button goes.
/// * `net` - The game's network table, if open.
/// * `open` - Makes a new table for this game.
///
/// # Returns
///
/// Whether a guest just left its host's table: its game was only a view, so the caller
/// should deal a fresh game.
pub fn network_button<G: Seated>(
    ui: &mut Ui,
    net: &mut Option<NetTable<G>>,
    open: impl FnOnce() -> NetTable<G>,
) -> bool {
    match net {
        None => {
            if ui
                .button("Network")
                .on_hover_text("Play with people on other computers of the local network")
                .clicked()
            {
                *net = Some(open());
            }
            false
        }
        Some(table) => {
            let left = ui.button("Leave network").clicked();
            let was_guest = table.is_guest();
            if left {
                *net = None;
            }
            left && was_guest
        }
    }
}

/// The lobby of a new host, showing the address joining players should type.
fn lobby(listener: TcpListener) -> Table {
    let port = listener
        .local_addr()
        .map_or(DEFAULT_PORT, |address| address.port());
    let host =
        local_address().map_or_else(|| "this computer's address".to_owned(), |ip| ip.to_string());
    let shown = if port == DEFAULT_PORT {
        host
    } else {
        format!("{host}:{port}")
    };
    Table::Lobby {
        listener,
        shown,
        joined: Vec::new(),
    }
}

fn failure(error: &LanError, address: String) -> Table {
    Table::Failed {
        message: format!("Network game ended: {error}."),
        address,
    }
}

/// Test helpers that seat guests at a host inside one process.
#[cfg(test)]
pub mod testing {
    use std::net::Ipv4Addr;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    /// Each guest's table with its view of the game.
    pub type Guests<G> = Vec<(NetTable<G>, G)>;

    /// A host with `guests` players seated over the loopback address, for tests. Each side
    /// gets its own copy of the game from `game`.
    pub fn seated_table<G: Seated>(
        key: &'static str,
        seats: usize,
        guest_seats: &'static [usize],
        guests: usize,
        game: impl Fn() -> G,
    ) -> (NetTable<G>, Guests<G>, G) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
        listener.set_nonblocking(true).expect("nonblocking");
        let port = listener.local_addr().expect("address").port();
        let mut host = NetTable::new(key, seats, guest_seats);
        host.table = Table::Lobby {
            listener,
            shown: String::new(),
            joined: Vec::new(),
        };
        let mut host_game = game();
        let mut tables: Guests<G> = (0..guests)
            .map(|_| {
                let mut table = NetTable::new(key, seats, guest_seats);
                table.table = Table::Joining {
                    address: String::new(),
                    pending: connect(&format!("127.0.0.1:{port}")),
                };
                (table, game())
            })
            .collect();
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            host.update(&mut host_game);
            for (table, view) in &mut tables {
                table.update(view);
            }
            let greeted = match &host.table {
                Table::Lobby { joined, .. } => joined.iter().filter(|guest| guest.greeted).count(),
                _ => 0,
            };
            if greeted == guests {
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
        assert!(host.start());
        (host, tables, host_game)
    }

    /// Run both sides, publishing the host's game, until `done` holds or a few seconds pass.
    pub fn run_until<G: Seated>(
        host: &mut NetTable<G>,
        host_game: &mut G,
        tables: &mut [(NetTable<G>, G)],
        mut done: impl FnMut(&G, &[(NetTable<G>, G)]) -> bool,
    ) -> Vec<TableEvent> {
        let start = Instant::now();
        let mut events = Vec::new();
        while !done(host_game, tables) {
            assert!(start.elapsed() < Duration::from_secs(5), "timed out");
            events.extend(host.update(host_game));
            host.publish(host_game);
            for (table, view) in tables.iter_mut() {
                events.extend(table.update(view));
            }
            thread::sleep(Duration::from_millis(2));
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use gameforge_core::cards::Card;
    use gameforge_core::hearts::{Action, Hearts, Phase};

    use super::testing::{run_until, seated_table};
    use super::*;

    const GUEST_SEATS: &[usize] = &[2, 1, 3];

    #[test]
    fn messages_round_trip_and_junk_is_refused() {
        for message in [
            TableMessage::Hello("hearts".to_owned()),
            TableMessage::Seat { seat: 2, people: 5 },
            TableMessage::View(3, "(a: 1)".to_owned()),
            TableMessage::Act(3, "Play(x)".to_owned()),
        ] {
            let line = message.encode();
            assert_eq!(TableMessage::decode(line.trim_end()).ok(), Some(message));
        }
        for junk in [
            "",
            "SEAT",
            "SEAT 1",
            "SEAT a 2",
            "SEAT 1 2 3",
            "VIEW",
            "VIEW (a: 1)",
            "ACT x Play(y)",
            "MOVE 1 2",
        ] {
            assert!(TableMessage::decode(junk).is_err(), "{junk:?}");
        }
    }

    #[test]
    fn guests_are_seated_and_see_only_their_own_cards() {
        let (mut host, mut tables, mut game) =
            seated_table("hearts", 4, GUEST_SEATS, 2, || Hearts::new(5));
        assert_eq!(host.people, 0b111);

        run_until(&mut host, &mut game, &mut tables, |_, tables| {
            tables.iter().all(|(table, _)| !table.awaiting_view())
        });

        // Guests take seats 2 then 1 in the order the host accepted them.
        let mut seats: Vec<usize> = tables
            .iter()
            .filter_map(|(table, _)| table.host_seat())
            .collect();
        seats.sort_unstable();
        assert_eq!(seats, [1, 2]);
        let (across, view) = tables
            .iter()
            .find(|(table, _)| table.host_seat() == Some(2))
            .expect("a guest across");
        assert_eq!(view.hand(0), game.hand(2));
        assert_ne!(view.hand(2), game.hand(0));
        assert_eq!(view.hand(2).len(), game.hand(0).len());
        // Seen from across the table, the host is across and the other guest to the right.
        assert!(across.is_person(2) && across.is_person(3) && !across.is_person(1));
        assert!(across.is_guest());
    }

    #[test]
    fn a_guest_action_is_checked_and_played_by_the_host() {
        let (mut host, mut tables, mut game) =
            seated_table("hearts", 4, GUEST_SEATS, 1, || Hearts::new(5));
        run_until(&mut host, &mut game, &mut tables, |_, tables| {
            !tables[0].0.awaiting_view()
        });

        let (table, view) = &mut tables[0];
        let pass = view.suggested_pass(0).expect("passing");
        let stolen: [Card; 3] = game.suggested_pass(0).expect("passing");
        table.send(&Action::Pass(stolen));
        table.send(&Action::Pass(pass));
        run_until(&mut host, &mut game, &mut tables, |game, tables| {
            game.has_passed(2) && tables[0].1.has_passed(0)
        });

        // The cards seat 2 does not hold were refused; its own pass went through.
        assert!(!game.has_passed(0));
        assert_eq!(game.phase(), Phase::Passing);
    }

    #[test]
    fn a_guest_leaving_frees_its_seat_and_the_host_leaving_ends_the_game() {
        let (mut host, mut tables, mut game) =
            seated_table("hearts", 4, GUEST_SEATS, 2, || Hearts::new(5));
        run_until(&mut host, &mut game, &mut tables, |_, tables| {
            tables.iter().all(|(table, _)| table.host_seat().is_some())
        });

        let left = tables
            .iter()
            .position(|(table, _)| table.host_seat() == Some(1))
            .expect("a guest on the left");
        drop(tables.remove(left));
        let start = std::time::Instant::now();
        let mut events = Vec::new();
        while !events.contains(&TableEvent::Left(1)) {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(5),
                "timed out"
            );
            events.extend(host.update(&mut game));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!host.is_person(1));

        drop(host);
        let (table, view) = &mut tables[0];
        let start = std::time::Instant::now();
        let ended = loop {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(5),
                "timed out"
            );
            let events = table.update(view);
            if !events.is_empty() {
                break events;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!(ended, [TableEvent::Ended]);
        assert!(!table.is_guest());
    }
}
