//! Poker tables for Five-Card Draw and Texas Hold 'em: the other seats across the top (the
//! computer, or people on other computers of the local network), the board and pot in the
//! middle beside the commentary, your cards along the bottom, and the betting buttons above
//! the table.
//!
//! Both variants share one table, [`PokerGame`], which works with any type implementing
//! [`Variant`].

use std::borrow::Cow;

use eframe::egui::{Align2, DragValue, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo, vec2};
use gameforge_core::betting::{Action, Event, Forced, Options, advice};
use gameforge_core::cards::Card;
use gameforge_core::draw_poker::{self, DrawPoker, MAX_DISCARDS, Round};
use gameforge_core::holdem::{self, HoldEm, Street};
use gameforge_core::poker::{HandCategory, HandValue, evaluate};
use gameforge_core::poker_table::{PlayError, PokerAction, PokerTable};
use gameforge_core::random_seed;
use gameforge_core::table::Seated;
use serde::{Deserialize, Serialize};

use super::computer::refuse_network;
use crate::card_painter::{paint_card_face, paint_empty_slot};
use crate::game::Game;
use crate::games::{Pacer, hint_button, paint_hint};
use crate::keyboard::{KeyCursor, label_region};
use crate::lan_table::{NetTable, TableEvent, network_button};
use crate::seat_table::{
    HIGHLIGHT, Holding, SeatLayout, hand_card_at, hand_spots, player_count_picker, player_name,
};
use crate::sound::{Cue, on_ok};
use crate::stats::Outcome;

/// Seconds between computer actions, so you can follow the betting.
const COMPUTER_DELAY: f64 = 0.9;
/// Deals simulated for your chance of winning: about 0.5% error, in well under a millisecond.
const ODDS_SAMPLES: u32 = 20_000;
/// The seats people on other computers may take, in the order they join; a table of `n`
/// seats uses the first `n - 1`.
const GUEST_SEATS: &[usize] = &[1, 2, 3, 4, 5, 6, 7, 8];

/// The rules a poker table plays by.
///
/// A trait is Rust's version of an interface (like a Python `Protocol`): [`PokerGame`] works
/// with any type that provides these items, and the compiler checks it at build time.
pub trait Variant: std::fmt::Debug + Seated<Action = PokerAction, Refusal = PlayError> {
    /// Names the variant in a network greeting.
    const NET_KEY: &'static str;
    /// Fewest seats.
    const MIN_PLAYERS: usize;
    /// Most seats.
    const MAX_PLAYERS: usize;
    /// Community cards at the end of a hand (0 when there are none).
    const BOARD_CARDS: usize;

    /// Start a game for `players` seats, clamped to the allowed range.
    fn deal(seed: u64, players: usize) -> Self;
    /// Chips, the button, the showdown and the commentary.
    fn table(&self) -> &PokerTable;
    /// Bet for the seat due to act.
    ///
    /// # Errors
    ///
    /// Returns the rule the action broke.
    fn act(&mut self, action: Action) -> Result<(), PlayError>;
    /// Start the next hand.
    ///
    /// # Errors
    ///
    /// Returns why the next hand cannot start yet.
    fn next_hand(&mut self) -> Result<(), PlayError>;
    /// `seat`'s own cards.
    fn cards(&self, seat: usize) -> &[Card];
    /// Community cards dealt so far.
    fn board(&self) -> &[Card];
    /// The seat due to swap cards, if the variant has a draw and it is under way.
    fn drawer(&self) -> Option<usize>;
    /// Swap the cards at `discards` for the seat due to draw.
    ///
    /// # Errors
    ///
    /// Returns why the draw was refused.
    fn draw(&mut self, discards: &[usize]) -> Result<(), PlayError>;
    /// The cards the computer would swap for the seat due to draw, or `None` when nobody
    /// is drawing.
    fn suggested_discards(&self) -> Option<Vec<usize>>;
    /// Let the computer due to bet or draw take its turn.
    fn computer_step(&mut self);
    /// Name of the current part of the hand, such as "Flop".
    fn stage(&self) -> &'static str;
    /// Your best hand so far, once it means something.
    fn your_hand(&self) -> Option<HandCategory>;
    /// Your chance of winning, if the variant shows it and you are still in.
    fn odds(&self) -> Option<f64>;
}

impl Variant for HoldEm {
    const NET_KEY: &'static str = "holdem";
    const MIN_PLAYERS: usize = holdem::MIN_PLAYERS;
    const MAX_PLAYERS: usize = holdem::MAX_PLAYERS;
    const BOARD_CARDS: usize = 5;

    fn deal(seed: u64, players: usize) -> Self {
        let players = players.clamp(Self::MIN_PLAYERS, Self::MAX_PLAYERS);
        Self::new(seed, players).expect("player count is within range")
    }

    fn table(&self) -> &PokerTable {
        Self::table(self)
    }

    fn act(&mut self, action: Action) -> Result<(), PlayError> {
        Self::act(self, action)
    }

    fn next_hand(&mut self) -> Result<(), PlayError> {
        Self::next_hand(self)
    }

    fn cards(&self, seat: usize) -> &[Card] {
        self.hole(seat)
    }

    fn board(&self) -> &[Card] {
        Self::board(self)
    }

    fn drawer(&self) -> Option<usize> {
        None
    }

    fn draw(&mut self, _discards: &[usize]) -> Result<(), PlayError> {
        Err(PlayError::WrongPhase)
    }

    fn suggested_discards(&self) -> Option<Vec<usize>> {
        None
    }

    fn computer_step(&mut self) {
        if let Some(action) = self.computer_action() {
            // The computer only chooses legal actions.
            let _ = Self::act(self, action);
        }
    }

    fn stage(&self) -> &'static str {
        match self.street() {
            Street::PreFlop => "Pre-flop",
            Street::Flop => "Flop",
            Street::Turn => "Turn",
            Street::River => "River",
            Street::HandOver => "Showdown",
        }
    }

    fn your_hand(&self) -> Option<HandCategory> {
        // Before the flop two cards cannot make a five-card hand, so this gives `None`.
        let [first, second] = *self.hole(0);
        let board = Self::board(self);
        let mut cards = [first; 7];
        cards[1] = second;
        cards[2..2 + board.len()].copy_from_slice(board);
        evaluate(&cards[..2 + board.len()])
            .ok()
            .map(HandValue::category)
    }

    fn odds(&self) -> Option<f64> {
        let table = Self::table(self);
        if table.is_hand_over() || table.betting().has_folded(0) {
            return None;
        }
        self.equity(0, ODDS_SAMPLES).ok()
    }
}

impl Variant for DrawPoker {
    const NET_KEY: &'static str = "draw-poker";
    const MIN_PLAYERS: usize = draw_poker::MIN_PLAYERS;
    const MAX_PLAYERS: usize = draw_poker::MAX_PLAYERS;
    const BOARD_CARDS: usize = 0;

    fn deal(seed: u64, players: usize) -> Self {
        let players = players.clamp(Self::MIN_PLAYERS, Self::MAX_PLAYERS);
        Self::new(seed, players).expect("player count is within range")
    }

    fn table(&self) -> &PokerTable {
        Self::table(self)
    }

    fn act(&mut self, action: Action) -> Result<(), PlayError> {
        Self::act(self, action)
    }

    fn next_hand(&mut self) -> Result<(), PlayError> {
        Self::next_hand(self)
    }

    fn cards(&self, seat: usize) -> &[Card] {
        self.hand(seat)
    }

    fn board(&self) -> &[Card] {
        &[]
    }

    fn drawer(&self) -> Option<usize> {
        Self::drawer(self)
    }

    fn draw(&mut self, discards: &[usize]) -> Result<(), PlayError> {
        Self::draw(self, discards)
    }

    fn suggested_discards(&self) -> Option<Vec<usize>> {
        self.computer_discards()
    }

    fn computer_step(&mut self) {
        // The computer only chooses legal discards and bets.
        if let Some(discards) = self.computer_discards() {
            let _ = Self::draw(self, &discards);
        } else if let Some(action) = self.computer_action() {
            let _ = Self::act(self, action);
        }
    }

    fn stage(&self) -> &'static str {
        match self.round() {
            Round::FirstBet => "Betting before the draw",
            Round::Draw => "Draw",
            Round::SecondBet => "Betting after the draw",
            Round::HandOver => "Showdown",
        }
    }

    fn your_hand(&self) -> Option<HandCategory> {
        self.value(0).ok().map(HandValue::category)
    }

    fn odds(&self) -> Option<f64> {
        None
    }
}

/// "You fold" or "Computer 2 folds": the sentence with the verb agreeing with the seat.
/// `people` has a bit for each seat a person plays, who is named "Player" instead.
fn says(seat: usize, people: u32, (you, they): (&str, &str)) -> String {
    if seat == 0 {
        format!("You {you}")
    } else {
        format!("{} {they}", player_name(seat, people))
    }
}

/// One line of commentary for `event`; `people` has a bit for each seat a person plays.
fn describe(event: &Event, people: u32) -> String {
    match *event {
        Event::Antes(amount) => format!("Everyone antes {amount}"),
        Event::Posted {
            seat,
            blind,
            amount,
        } => {
            let blind = match blind {
                Forced::SmallBlind => "small",
                Forced::BigBlind => "big",
            };
            let text = format!("the {blind} blind of {amount}");
            says(
                seat,
                people,
                (&format!("post {text}"), &format!("posts {text}")),
            )
        }
        Event::Acted {
            seat,
            action,
            amount,
            all_in,
        } => {
            let (you, they) = match action {
                Action::Fold => (Cow::Borrowed("fold"), Cow::Borrowed("folds")),
                Action::Check => (Cow::Borrowed("check"), Cow::Borrowed("checks")),
                Action::Call => (
                    Cow::Owned(format!("call {amount}")),
                    Cow::Owned(format!("calls {amount}")),
                ),
                Action::RaiseTo(total) => (
                    Cow::Owned(format!("raise to {total}")),
                    Cow::Owned(format!("raises to {total}")),
                ),
            };
            let suffix = if all_in { " and are all in" } else { "" };
            let they_suffix = if all_in { " and is all in" } else { "" };
            says(
                seat,
                people,
                (&format!("{you}{suffix}"), &format!("{they}{they_suffix}")),
            )
        }
        Event::Drew { seat, count: 0 } => says(seat, people, ("stand pat", "stands pat")),
        Event::Drew { seat, count } => {
            let cards = if count == 1 { "card" } else { "cards" };
            says(
                seat,
                people,
                (
                    &format!("draw {count} {cards}"),
                    &format!("draws {count} {cards}"),
                ),
            )
        }
        Event::Dealt(street) => format!("The {} is dealt", street.name()),
        Event::Won { seat, amount, hand } => {
            let how = hand.map_or(Cow::Borrowed(""), |category| {
                Cow::Owned(format!(" with {}", category.name().to_lowercase()))
            });
            says(
                seat,
                people,
                (
                    &format!("win {amount}{how}"),
                    &format!("wins {amount}{how}"),
                ),
            )
        }
    }
}

/// A seat's chips and state in this hand, such as "970, bet 20" or "folded".
fn seat_status(table: &PokerTable, seat: usize) -> String {
    let betting = table.betting();
    let stack = betting.stack(seat);
    if let Some(value) = table.shown(seat) {
        return format!("{stack}: {}", value.category().name());
    }
    if betting.has_folded(seat) {
        // Seats with no chips sit out folded.
        return if stack == 0 {
            String::from("out")
        } else {
            format!("{stack}, folded")
        };
    }
    match betting.bet(seat) {
        0 if betting.is_all_in(seat) => String::from("all in"),
        0 => stack.to_string(),
        bet if betting.is_all_in(seat) => format!("all in, bet {bet}"),
        bet => format!("{stack}, bet {bet}"),
    }
}

/// A seat's name with "(D)" when it holds the dealer button; `people` has a bit for each
/// seat a person plays.
fn seat_title(table: &PokerTable, seat: usize, people: u32) -> String {
    let name = player_name(seat, people);
    if table.dealer() == seat {
        format!("{name} (D)")
    } else {
        name.into_owned()
    }
}

/// Where the board, pot and commentary go, on top of the shared seat layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct PokerLayout {
    seats: SeatLayout,
    /// One slot per community card.
    board: Vec<Rect>,
    /// Where the pot is written.
    pot: Pos2,
}

impl PokerLayout {
    fn new(area: Rect, players: usize, board_cards: usize) -> Self {
        let mut seats = SeatLayout::new(area, players);
        let card = seats.card;
        // Leave a line under the seat panels for each seat's chips and bet.
        let top = seats.stock.top() + seats.font().size * 1.4;
        let board: Vec<Rect> = (0..board_cards)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)] // at most five cards
                let left = seats.stock.left() + index as f32 * card.x * 1.1;
                Rect::from_min_size(Pos2::new(left, top), card)
            })
            .collect();
        let pot = board
            .first()
            .map_or(Pos2::new(seats.stock.left(), top), |first| {
                first.left_bottom() + vec2(0.0, 4.0)
            });
        let board_right = board.last().map_or(pot.x + card.x * 1.5, Rect::right);
        seats.log.min = Pos2::new(board_right + card.x * 0.5, top);
        Self { seats, board, pot }
    }
}

/// A poker game as hosted by the launcher, for any [`Variant`].
#[derive(Debug, Serialize, Deserialize)]
// serde would otherwise ask for `V: Default` because of the skipped network table.
#[serde(bound(serialize = "V: Serialize", deserialize = "V: Deserialize<'de>"))]
pub struct PokerGame<V> {
    /// The keyboard highlight on the table.
    cursor: KeyCursor,
    game: V,
    /// The amount in the raise box.
    raise_to: u32,
    /// Positions in your hand chosen to swap in the draw.
    discards: Vec<usize>,
    /// Why your last action was refused, until the next one.
    #[serde(skip)]
    refusal: Option<PlayError>,
    /// Your chance of winning, with the hand number and event count it was worked out for.
    odds: Option<((u64, usize), Option<f64>)>,
    pacer: Pacer,
    layout: Option<PokerLayout>,
    /// The bet Hint suggested, until you act. Not saved.
    #[serde(skip)]
    hint: Option<Action>,
    /// The network table, when playing with people on other computers. A network game is
    /// never saved: writing one out fails, so the launcher keeps no copy of it.
    #[serde(serialize_with = "refuse_network", skip_deserializing)]
    net: Option<NetTable<V>>,
}

/// Texas Hold 'em at the poker table.
pub type HoldEmGame = PokerGame<HoldEm>;

/// Five-Card Draw at the poker table.
pub type DrawPokerGame = PokerGame<DrawPoker>;

impl<V: Variant> PokerGame<V> {
    /// Start a game for `players` seats (you plus computers), clamped to the variant's range.
    #[must_use]
    pub fn new(seed: u64, players: usize) -> Self {
        Self {
            cursor: KeyCursor::default(),
            game: V::deal(seed, players),
            raise_to: 0,
            discards: Vec::with_capacity(MAX_DISCARDS),
            refusal: None,
            odds: None,
            pacer: Pacer::default(),
            layout: None,
            hint: None,
            net: None,
        }
    }

    /// Whether this computer is a guest at someone else's table, showing only a view.
    fn is_guest(&self) -> bool {
        self.net.as_ref().is_some_and(NetTable::is_guest)
    }

    /// Whether Next hand is offered: between hands, not to a guest, and while the game goes
    /// on. A host out of chips keeps dealing for the people at its table.
    fn can_deal_next(&self) -> bool {
        let table = self.game.table();
        let hosting = self.net.as_ref().is_some_and(NetTable::is_playing) && !self.is_guest();
        table.is_hand_over()
            && !self.is_guest()
            && table.can_deal()
            && (hosting || !table.is_game_over())
    }

    /// A bit for each seat a person plays, here or on another computer.
    fn people(&self) -> u32 {
        self.net.as_ref().map_or(1, NetTable::people)
    }

    /// Deal a fresh game for the same number of seats, keeping the network table.
    fn redeal(&mut self) {
        let net = self.net.take();
        *self = Self::new(random_seed(), self.game.table().players());
        self.net = net;
    }

    /// Give a hint on your turn: the computer's swap in the draw, chosen for you, or a
    /// steady bet from your chance of winning, framed (and filled into the raise box).
    fn give_hint(&mut self) {
        if self.game.drawer() == Some(0) {
            self.discards = self.game.suggested_discards().unwrap_or_default();
            return;
        }
        let Some(options) = self.your_options() else {
            return;
        };
        self.refresh_odds();
        let equity = self.odds.and_then(|(_, odds)| odds).unwrap_or(0.5);
        let betting = self.game.table().betting();
        let action = advice(equity, options, betting.pot(), betting.big_blind());
        if let Action::RaiseTo(amount) = action {
            self.raise_to = amount;
        }
        self.hint = Some(action);
    }

    /// The seat due to bet or draw, or `None` between hands.
    fn due(&self) -> Option<usize> {
        self.game.drawer().or_else(|| self.game.table().current())
    }

    /// Your betting options when it is your turn to bet.
    fn your_options(&self) -> Option<Options> {
        let table = self.game.table();
        (table.current() == Some(0))
            .then(|| table.options())
            .flatten()
    }

    /// Bet: sent to the host as a guest, played here otherwise.
    fn act(&mut self, action: Action) {
        if let Some(net) = self.net.as_mut().filter(|net| net.is_guest()) {
            net.send(&PokerAction::Bet(action));
            crate::sound::cue(Cue::Card);
        } else {
            // Both traits name a method `act`, so this one is picked by its trait's name.
            self.refusal = on_ok(Variant::act(&mut self.game, action), Cue::Card).err();
        }
        self.hint = None;
    }

    /// Swap the chosen cards: sent to the host as a guest, played here otherwise.
    fn draw(&mut self) {
        if let Some(net) = self.net.as_mut().filter(|net| net.is_guest()) {
            net.send(&PokerAction::Draw(self.discards.clone()));
            crate::sound::cue(Cue::Card);
        } else {
            self.refusal = on_ok(self.game.draw(&self.discards), Cue::Card).err();
        }
        self.discards.clear();
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let players = self.game.table().players();
            // The seats are fixed once a network table is open.
            let picked = ui
                .add_enabled_ui(self.net.is_none(), |ui| {
                    player_count_picker(ui, players, V::MIN_PLAYERS..=V::MAX_PLAYERS)
                })
                .inner;
            if let Some(players) = picked {
                *self = Self::new(random_seed(), players);
            }
            ui.separator();
            let open = || NetTable::new(V::NET_KEY, players, &GUEST_SEATS[..players - 1]);
            if network_button(ui, &mut self.net, open) {
                // A guest's game is only a view, which cannot go on without the host.
                self.redeal();
            }
        });
        if let Some(net) = &mut self.net
            && net.ui(ui) == Some(TableEvent::Started)
        {
            self.redeal();
        }
        ui.horizontal(|ui| {
            let tip = "Suggest a steady bet from your chance of winning, or the cards to swap";
            if hint_button(ui, self.due() == Some(0) && self.hint.is_none(), tip) {
                self.give_hint();
            }
            if self.can_deal_next() && ui.button("Next hand").clicked() {
                self.refusal = self.game.next_hand().err();
            }
            if let Some(options) = self.your_options() {
                self.bet_buttons(ui, options);
            }
            if self.game.drawer() == Some(0) {
                let label = match self.discards.len() {
                    0 => Cow::Borrowed("Stand pat"),
                    count => Cow::Owned(format!("Draw {count}")),
                };
                if ui.button(label).clicked() {
                    self.draw();
                }
            }
        });
        ui.separator();
    }

    fn bet_buttons(&mut self, ui: &mut Ui, options: Options) {
        let hint = self.hint;
        let frame_if = |ui: &Ui, button: &Response, hinted: bool| {
            if hinted {
                paint_hint(ui.painter(), button.rect.expand(3.0));
            }
        };
        let fold = ui.button("Fold");
        frame_if(ui, &fold, hint == Some(Action::Fold));
        if fold.clicked() {
            self.act(Action::Fold);
        }
        let call = match options.to_call {
            0 => Cow::Borrowed("Check"),
            chips => Cow::Owned(format!("Call {chips}")),
        };
        let call = ui.button(call);
        frame_if(
            ui,
            &call,
            matches!(hint, Some(Action::Check | Action::Call)),
        );
        if call.clicked() {
            self.act(if options.to_call == 0 {
                Action::Check
            } else {
                Action::Call
            });
        }
        let Some(min) = options.min_raise_to else {
            return;
        };
        let max = options.max_raise_to;
        self.raise_to = self.raise_to.clamp(min, max);
        let word = if self.game.table().betting().bet(0) + options.to_call == 0 {
            "Bet"
        } else {
            "Raise"
        };
        ui.separator();
        // The label names the box for screen readers and tests.
        let label = ui.label("Amount").id;
        ui.add(
            DragValue::new(&mut self.raise_to)
                .range(min..=max)
                .speed(f64::from(self.game.table().betting().big_blind())),
        )
        .labelled_by(label);
        let raise = ui.button(word);
        frame_if(
            ui,
            &raise,
            matches!(hint, Some(Action::RaiseTo(amount)) if amount < max),
        );
        if raise.clicked() {
            self.act(Action::RaiseTo(self.raise_to));
        }
        let all_in = ui.button(format!("All in ({max})"));
        frame_if(ui, &all_in, hint == Some(Action::RaiseTo(max)));
        if all_in.clicked() {
            self.act(Action::RaiseTo(max));
        }
    }

    fn handle_click(&mut self, layout: &PokerLayout, pos: Pos2) {
        if self.game.drawer() != Some(0) {
            return;
        }
        let seats = &layout.seats;
        let count = self.game.cards(0).len();
        let Some(index) = hand_card_at(seats.hand, seats.card, count, pos) else {
            return;
        };
        if let Some(position) = self.discards.iter().position(|&chosen| chosen == index) {
            self.discards.remove(position);
        } else if self.discards.len() < MAX_DISCARDS {
            self.discards.push(index);
        }
    }

    /// Let the computer take the turn of a seat nobody plays. A guest runs nothing: the
    /// host's computer plays those seats.
    fn run_computers(&mut self, ui: &Ui) {
        let people = self.people();
        match self.due() {
            Some(seat) if !self.is_guest() && people & (1 << seat) == 0 => {
                if self.pacer.ready(ui, COMPUTER_DELAY) {
                    self.game.computer_step();
                }
            }
            _ => self.pacer.hold(ui),
        }
    }

    /// Work out your chance of winning again only when something has happened.
    fn refresh_odds(&mut self) {
        let table = self.game.table();
        let key = (table.hand_number(), table.events().len());
        if self.odds.is_none_or(|(cached, _)| cached != key) {
            self.odds = Some((key, self.game.odds()));
        }
    }

    fn paint(&self, ui: &Ui, layout: &PokerLayout) {
        let table = self.game.table();
        let seats = &layout.seats;
        let painter = ui.painter();
        let due = self.due();
        let hand_over = table.is_hand_over();
        for seat in 1..table.players() {
            let cards = self.game.cards(seat);
            let holding = if table.shown(seat).is_some() {
                Holding::FaceUp(cards)
            } else if table.betting().has_folded(seat) {
                Holding::FaceDown(0)
            } else {
                Holding::FaceDown(cards.len())
            };
            let title = seat_title(table, seat, self.people());
            seats.paint_seat(ui, seat, &title, holding, due == Some(seat));
            if let Some(rect) = seats.seats.get(seat - 1) {
                let color = if due == Some(seat) {
                    HIGHLIGHT
                } else {
                    ui.visuals().text_color()
                };
                painter.text(
                    rect.center_bottom() + vec2(0.0, 2.0),
                    Align2::CENTER_TOP,
                    seat_status(table, seat),
                    seats.font(),
                    color,
                );
            }
        }

        let board = self.game.board();
        for (index, &slot) in layout.board.iter().enumerate() {
            match board.get(index) {
                Some(&card) => paint_card_face(painter, slot, card),
                None => paint_empty_slot(painter, slot, ui.visuals().weak_text_color()),
            }
        }
        let pots = table.betting().pots().len();
        let pot = match (hand_over, pots) {
            (true, _) => format!("Hand {}", table.hand_number()),
            (false, 0 | 1) => format!("Pot: {}", table.pot()),
            (false, count) => format!("Pot: {} ({} side pots)", table.pot(), count - 1),
        };
        painter.text(
            layout.pot,
            Align2::LEFT_TOP,
            pot,
            seats.font(),
            ui.visuals().text_color(),
        );
        let people = self.people();
        seats.paint_log(
            ui,
            table
                .events()
                .iter()
                .rev()
                .map(|event| describe(event, people)),
        );

        seats.paint_hand(
            ui,
            self.game.cards(0),
            |card| {
                self.game
                    .cards(0)
                    .iter()
                    .position(|&held| held == card)
                    .is_some_and(|index| self.discards.contains(&index))
            },
            &self.hand_caption(),
        );
    }

    /// The line under your cards: chips, bet, hand and chance of winning.
    fn hand_caption(&self) -> String {
        let table = self.game.table();
        // Once the hand is shown down, the status already names it.
        let hand = (table.shown(0).is_none() && !table.betting().has_folded(0))
            .then(|| self.game.your_hand())
            .flatten()
            .map(|hand| format!("    Hand: {}", hand.name()))
            .unwrap_or_default();
        let odds = match self.odds {
            Some((_, Some(odds))) => format!("    Chance to win: {:.0}%", odds * 100.0),
            _ => String::new(),
        };
        format!(
            "{}    {}{hand}{odds}",
            seat_title(table, 0, self.people()),
            seat_status(table, 0)
        )
    }

    /// Nodes for screen readers: your cards (through the keyboard cursor) and the board.
    /// The seat panels label themselves.
    fn label_table(&self, ui: &Ui, layout: &PokerLayout, targets: &[Pos2]) {
        let cards = self.game.cards(0);
        self.cursor
            .paint(ui, targets, layout.seats.card.x * 0.5, |index| {
                let swap = if self.discards.contains(&index) {
                    ", chosen to swap"
                } else {
                    ""
                };
                // The spots were laid out before this frame's draw, so one may be gone.
                cards
                    .get(index)
                    .map_or_else(String::new, |card| format!("Your {card}{swap}"))
            });
        if let Some(&first) = layout.board.first() {
            let board = self.game.board();
            let text = if board.is_empty() {
                Cow::Borrowed("Board: no cards yet")
            } else {
                let names: Vec<String> = board.iter().map(ToString::to_string).collect();
                Cow::Owned(format!("Board: {}", names.join(", ")))
            };
            let rect = layout
                .board
                .iter()
                .fold(first, |all, card| all.union(*card));
            label_region(ui, rect, "board", || {
                WidgetInfo::labeled(Role::Label, true, text.as_ref())
            });
        }
    }

    /// The winners of the hand just played, for the status bar.
    fn results(&self) -> String {
        let winners: Vec<String> = self
            .game
            .table()
            .events()
            .iter()
            .filter(|event| matches!(event, Event::Won { .. }))
            .map(|event| describe(event, self.people()))
            .collect();
        winners.join("; ")
    }
}

impl<V: Variant> Game for PokerGame<V> {
    fn outcome(&self) -> Option<Outcome> {
        let table = self.game.table();
        table.is_game_over().then(|| {
            if table.betting().stack(0) > 0 {
                Outcome::Won
            } else {
                Outcome::Lost
            }
        })
    }

    fn new_game(&mut self) {
        // A host deals everyone a new game; a guest leaves the table for a game of its own.
        if self.is_guest() {
            self.net = None;
        }
        self.redeal();
    }

    fn status(&self) -> Cow<'_, str> {
        if let Some(refusal) = self.refusal {
            return Cow::Owned(format!("Not allowed: {refusal}"));
        }
        if self.net.as_ref().is_some_and(NetTable::awaiting_view) {
            return Cow::Borrowed("Waiting for the host to deal");
        }
        let table = self.game.table();
        if table.is_game_over() {
            return Cow::Borrowed(match (table.betting().stack(0), self.can_deal_next()) {
                (0, true) => "You are out of chips. Press Next hand to deal for the others",
                (0, false) => "You are out of chips. Press New game to play again",
                _ => "You won every chip!",
            });
        }
        if table.is_hand_over() {
            let next = if self.is_guest() {
                "The host deals next"
            } else {
                "Press Next hand"
            };
            return Cow::Owned(format!("{}. {next}", self.results()));
        }
        let stage = self.game.stage();
        match (self.due(), self.your_options()) {
            (Some(0), Some(options)) if options.to_call > 0 => Cow::Owned(format!(
                "{stage}: {} to call. Call, raise or fold",
                options.to_call
            )),
            (Some(0), Some(_)) => Cow::Owned(format!("{stage}: check or bet")),
            (Some(0), None) => Cow::Owned(format!(
                "Click up to {MAX_DISCARDS} cards to swap, then press Draw (or Stand pat)"
            )),
            (Some(seat), _) => Cow::Owned(format!(
                "{stage}: {} is thinking...",
                player_name(seat, self.people())
            )),
            (None, _) => Cow::Borrowed(stage),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        if let Some(net) = &mut self.net
            && net.update(&mut self.game).contains(&TableEvent::Ended)
        {
            // The host is gone and this view cannot go on: deal a game against computers.
            self.redeal();
        }
        self.controls(ui);
        let area = ui.available_rect_before_wrap();
        let layout = PokerLayout::new(area, self.game.table().players(), V::BOARD_CARDS);
        let response = ui.allocate_rect(area, Sense::click());
        let targets = hand_spots(
            layout.seats.hand,
            layout.seats.card,
            self.game.cards(0).len(),
        );
        if let Some(press) = self.cursor.press(ui, &response, &targets) {
            self.handle_click(&layout, press.pos);
        }
        self.run_computers(ui);
        self.refresh_odds();
        self.paint(ui, &layout);
        self.label_table(ui, &layout, &targets);
        self.layout = Some(layout);
        if let Some(net) = &mut self.net {
            net.publish(&self.game);
        }
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::seat_table::hand_cards;

    fn harness<V: Variant + 'static>(game: PokerGame<V>) -> Harness<'static, PokerGame<V>> {
        Harness::builder()
            .with_size([1000.0, 700.0])
            .build_ui_state(|ui, game: &mut PokerGame<V>| game.ui(ui), game)
    }

    fn click<V: Variant>(harness: &mut Harness<'_, PokerGame<V>>, pos: Pos2) {
        harness.hover_at(pos);
        harness.drag_at(pos);
        harness.step();
        harness.drop_at(pos);
        harness.step();
    }

    /// Let computers act until it is your turn to bet or draw.
    fn until_your_turn<V: Variant>(game: &mut PokerGame<V>) {
        while game.due().is_some_and(|seat| seat != 0) {
            game.game.computer_step();
        }
    }

    #[test]
    fn layout_keeps_board_pot_log_and_hand_apart() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 650.0));
        for players in [2, 9] {
            let layout = PokerLayout::new(area, players, 5);
            let seats = &layout.seats;

            assert_eq!(seats.seats.len(), players - 1);
            assert!(layout.board[0].top() > seats.seats[0].bottom() + seats.font().size);
            assert!(seats.log.left() > layout.board[4].right());
            assert!(layout.pot.y + seats.font().size < seats.hand.top());
            assert!(layout.board[0].bottom() < seats.hand.top());
        }
        let draw = PokerLayout::new(area, 6, 0);
        assert_eq!(draw.board, []);
        assert!(draw.seats.log.left() > draw.pot.x);
    }

    #[test]
    fn calling_passes_the_action_on() {
        // Three seats: you deal and act first before the flop.
        let mut harness = harness(HoldEmGame::new(4, 3));
        harness.step();
        assert_eq!(harness.state().due(), Some(0));
        assert!(harness.state().status().contains("10 to call"));

        harness.get_by_label("Call 10").click();
        harness.step();

        assert_eq!(harness.state().game.table().betting().bet(0), 10);
        assert_eq!(harness.state().due(), Some(1));
    }

    #[test]
    fn hint_frames_a_steady_bet_until_you_act() {
        let mut harness = harness(HoldEmGame::new(4, 3));
        harness.step();

        harness.get_by_label("Hint").click();
        harness.step();
        let hint = harness.state().hint.expect("your turn to bet");
        if let Action::RaiseTo(amount) = hint {
            assert_eq!(harness.state().raise_to, amount, "the box holds the raise");
        }
        harness.get_by_label("Fold").click();
        harness.step();

        assert_eq!(harness.state().hint, None);
    }

    #[test]
    fn hint_in_the_draw_chooses_the_computers_swap() {
        let mut game = DrawPokerGame::new(2, 2);
        until_your_turn(&mut game);
        let check = game
            .your_options()
            .map_or(Action::Check, |options| match options.to_call {
                0 => Action::Check,
                _ => Action::Call,
            });
        game.act(check);
        until_your_turn(&mut game);
        let mut harness = harness(game);
        harness.step();

        harness.get_by_label("Hint").click();
        harness.step();

        let state = harness.state();
        assert_eq!(Some(state.discards.clone()), state.game.computer_discards());
    }

    #[test]
    fn raising_uses_the_amount_in_the_box() {
        let mut harness = harness(HoldEmGame::new(4, 3));
        harness.step();
        harness.state_mut().raise_to = 50;
        harness.step();

        harness.get_by_label("Raise").click();
        harness.step();

        assert_eq!(harness.state().game.table().betting().bet(0), 50);
    }

    #[test]
    fn folding_lets_the_computers_finish_the_hand() {
        let mut game = HoldEmGame::new(6, 3);
        game.act(Action::Fold);

        until_your_turn(&mut game);

        assert!(game.game.table().is_hand_over());
        assert!(game.status().ends_with("Press Next hand"));
        let mut harness = harness(game);
        harness.step();
        harness.get_by_label("Next hand").click();
        harness.step();
        assert_eq!(harness.state().game.table().hand_number(), 2);
    }

    #[test]
    fn your_chance_to_win_shows_while_you_are_in() {
        let mut harness = harness(HoldEmGame::new(7, 2));
        harness.step();

        let caption = harness.state().hand_caption();

        assert!(caption.contains("Chance to win: "), "{caption}");
        assert!(caption.starts_with("You (D)"), "{caption}");
    }

    #[test]
    fn choosing_cards_to_swap_and_drawing() {
        let mut game = DrawPokerGame::new(2, 2);
        until_your_turn(&mut game);
        let check = game
            .your_options()
            .map_or(Action::Check, |options| match options.to_call {
                0 => Action::Check,
                _ => Action::Call,
            });
        game.act(check);
        until_your_turn(&mut game);
        assert_eq!(game.game.drawer(), Some(0));
        let mut harness = harness(game);
        harness.step();
        let layout = harness.state().layout.clone().expect("laid out");
        let cards = hand_cards(layout.seats.hand, layout.seats.card, 5);

        for index in [0, 1, 2, 3] {
            click(&mut harness, cards[index].center());
        }
        assert_eq!(harness.state().discards, [0, 1, 2], "at most three");
        click(&mut harness, cards[1].center());
        assert_eq!(harness.state().discards, [0, 2]);
        let before = *harness.state().game.hand(0);
        harness.get_by_label("Draw 2").click();
        harness.step();

        let state = harness.state();
        assert_eq!(state.game.hand(0)[1], before[1]);
        assert!(
            state
                .game
                .table()
                .events()
                .contains(&Event::Drew { seat: 0, count: 2 })
        );
        assert_eq!(state.discards, [0_usize; 0]);
    }

    #[test]
    fn picking_a_player_count_reseats_the_table() {
        let mut harness = harness(DrawPokerGame::new(1, 2));
        harness.step();

        harness.get_by_label("5 players").click();
        harness.step();

        assert_eq!(harness.state().game.table().players(), 5);
    }

    #[test]
    fn commentary_reads_naturally() {
        let raise = Event::Acted {
            seat: 2,
            action: Action::RaiseTo(40),
            amount: 40,
            all_in: false,
        };
        let shove = Event::Acted {
            seat: 0,
            action: Action::Call,
            amount: 30,
            all_in: true,
        };
        let won = Event::Won {
            seat: 1,
            amount: 90,
            hand: Some(HandCategory::TwoPair),
        };

        assert_eq!(describe(&raise, 1), "Computer 2 raises to 40");
        assert_eq!(describe(&shove, 1), "You call 30 and are all in");
        assert_eq!(describe(&won, 1), "Computer 1 wins 90 with two pair");
        assert_eq!(
            describe(&Event::Drew { seat: 0, count: 0 }, 1),
            "You stand pat"
        );
    }

    #[test]
    fn a_guest_plays_a_hand_of_hold_em_through_the_host() {
        let (host_table, tables, host_game) = crate::lan_table::testing::seated_table(
            HoldEm::NET_KEY,
            3,
            &GUEST_SEATS[..2],
            1,
            || HoldEm::deal(4, 3),
        );
        let mut host = HoldEmGame::new(0, 3);
        host.game = host_game;
        host.net = Some(host_table);
        let mut guest = HoldEmGame::new(0, 3);
        let (guest_table, view) = tables.into_iter().next().expect("one guest");
        guest.game = view;
        guest.net = Some(guest_table);
        let mut host = harness(host);
        let mut guest = harness(guest);

        let start = std::time::Instant::now();
        while !guest.state().game.table().is_hand_over()
            || guest
                .state()
                .net
                .as_ref()
                .is_some_and(NetTable::awaiting_view)
        {
            assert!(
                start.elapsed() < std::time::Duration::from_secs(20),
                "timed out"
            );
            for side in [&mut host, &mut guest] {
                if let Some(options) = side.state().your_options() {
                    let action = if options.to_call == 0 {
                        Action::Check
                    } else {
                        Action::Call
                    };
                    side.state_mut().act(action);
                }
                side.step();
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        let host_table = host.state().game.table();
        assert!(host_table.is_hand_over());
        // The guest took seat 1, so its seat 0 is the host's seat 1.
        assert_eq!(guest.state().game.hole(0), host.state().game.hole(1));
        assert_eq!(
            guest.state().game.table().betting().stack(0),
            host_table.betting().stack(1)
        );
        assert_eq!(guest.state().people(), 0b101);
        assert!(guest.state().status().ends_with("The host deals next"));
    }
}
