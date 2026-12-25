//! Gin Rummy for you and the computer: draw, discard, and form melds until one player
//! knocks.
//!
//! Melds are sets (three or four cards of a rank) and runs (three or more cards in a row
//! of one suit, Ace low). Cards in no meld are deadwood, counting Aces 1, number cards
//! their number and pictures 10. With deadwood of 10 or less a player may knock: both
//! hands are shown, the other player lays deadwood off on the knocker's melds, and the
//! lower deadwood wins the difference. Knocking with no deadwood is gin. Games run to
//! [`GAME_TARGET`] points.
//!
//! Hands are kept as bit masks of the 52 cards, so finding the best melds is a small
//! search over masks.

use rand::SeedableRng;
use rand::rngs::StdRng;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::cards::{Card, Deck, Rank, Suit};

/// Cards dealt to each player.
pub const HAND: usize = 10;

/// The most deadwood a player may knock with.
pub const KNOCK_LIMIT: u32 = 10;

/// Points added for going gin.
pub const GIN_BONUS: u32 = 25;

/// Points added for an undercut: the knocker's deadwood was not lower.
pub const UNDERCUT_BONUS: u32 = 25;

/// Points that win the game.
pub const GAME_TARGET: u32 = 100;

/// The hand is drawn when a discard leaves this few cards in the stock without a knock.
const STOCK_FLOOR: usize = 2;

/// The players: you and the computer.
pub const YOU: usize = 0;
/// The computer's seat.
pub const COMPUTER: usize = 1;

/// A set of cards, one bit per card (see [`bit`]).
type Mask = u64;

/// The bit for `card`: 13 bits per suit, Ace lowest.
const fn bit(card: Card) -> Mask {
    1 << (card.suit() as u32 * 13 + card.rank().value() as u32 - 1)
}

/// The card for bit number `index`.
fn card_of(index: u32) -> Card {
    let suit = Suit::ALL[(index / 13) as usize];
    let rank = Rank::ALL[(index % 13) as usize];
    Card::new(rank, suit)
}

/// The cards in `mask`, by suit and then rank.
fn cards_of(mask: Mask) -> impl Iterator<Item = Card> {
    // `trailing_zeros` finds the lowest set bit; clearing it walks the set bits in order.
    std::iter::successors((mask != 0).then_some(mask), |&rest| {
        let next = rest & (rest - 1);
        (next != 0).then_some(next)
    })
    .map(|rest| card_of(rest.trailing_zeros()))
}

fn mask_of(cards: &[Card]) -> Mask {
    cards.iter().fold(0, |mask, &card| mask | bit(card))
}

/// What `card` counts as deadwood: Aces 1, number cards their number, pictures 10.
#[must_use]
pub const fn card_points(card: Card) -> u32 {
    let value = card.rank().value() as u32;
    if value > 10 { 10 } else { value }
}

fn points_of(mask: Mask) -> u32 {
    cards_of(mask).map(card_points).sum()
}

/// Every meld that can be made from the cards in `hand`: each set of three or four of a
/// rank, and each run of three or more in a suit.
fn candidate_melds(hand: Mask) -> Vec<Mask> {
    let mut melds = Vec::new();
    for rank in 0..13 {
        let of_rank: Vec<Mask> = (0..4)
            .map(|suit| 1 << (suit * 13 + rank))
            .filter(|&card| hand & card != 0)
            .collect();
        if of_rank.len() >= 3 {
            let all = of_rank.iter().fold(0, |mask, card| mask | card);
            melds.push(all);
            if of_rank.len() == 4 {
                // Each set of three leaves one card of the rank out.
                melds.extend(of_rank.iter().map(|card| all & !card));
            }
        }
    }
    for suit in 0..4 {
        for start in 0..13 {
            let mut run = 0;
            for rank in start..13 {
                let card = 1 << (suit * 13 + rank);
                if hand & card == 0 {
                    break;
                }
                run |= card;
                if rank - start >= 2 {
                    melds.push(run);
                }
            }
        }
    }
    melds
}

/// Every way of choosing melds from `melds` that share no card, as the cards used, found
/// by a depth-first search. `visit` sees each choice's used cards and melds.
fn each_arrangement(melds: &[Mask], visit: &mut impl FnMut(Mask, &[Mask])) {
    fn search(
        melds: &[Mask],
        start: usize,
        used: Mask,
        chosen: &mut Vec<Mask>,
        visit: &mut impl FnMut(Mask, &[Mask]),
    ) {
        visit(used, chosen);
        for (index, &meld) in melds.iter().enumerate().skip(start) {
            if meld & used == 0 {
                chosen.push(meld);
                search(melds, index + 1, used | meld, chosen, visit);
                chosen.pop();
            }
        }
    }
    search(melds, 0, 0, &mut Vec::new(), visit);
}

/// A hand split into melds and deadwood.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Melding {
    /// The melds, each in suit and rank order.
    pub melds: Vec<Vec<Card>>,
    /// The cards in no meld, in suit and rank order.
    pub deadwood: Vec<Card>,
}

impl Melding {
    /// The deadwood's points.
    #[must_use]
    pub fn deadwood_points(&self) -> u32 {
        self.deadwood.iter().copied().map(card_points).sum()
    }
}

/// The melds and deadwood of `hand` (as a mask) with the least deadwood.
fn best_melding(hand: Mask) -> (u32, Vec<Mask>) {
    let melds = candidate_melds(hand);
    let mut best = (points_of(hand), Vec::new());
    each_arrangement(&melds, &mut |used, chosen| {
        let deadwood = points_of(hand & !used);
        if deadwood < best.0 {
            best = (deadwood, chosen.to_vec());
        }
    });
    best
}

/// Split `hand` into the melds that leave the least deadwood.
///
/// # Examples
///
/// ```
/// use gameforge_core::cards::{Card, Rank, Suit};
/// use gameforge_core::gin::arrange;
///
/// let hand = [
///     Card::new(Rank::Five, Suit::Hearts),
///     Card::new(Rank::Six, Suit::Hearts),
///     Card::new(Rank::Seven, Suit::Hearts),
///     Card::new(Rank::King, Suit::Clubs),
/// ];
/// let melding = arrange(&hand);
/// assert_eq!(melding.melds.len(), 1);
/// assert_eq!(melding.deadwood_points(), 10);
/// ```
#[must_use]
pub fn arrange(hand: &[Card]) -> Melding {
    let mask = mask_of(hand);
    let (_, melds) = best_melding(mask);
    let used = melds.iter().fold(0, |all, meld| all | meld);
    Melding {
        melds: melds
            .into_iter()
            .map(|meld| cards_of(meld).collect())
            .collect(),
        deadwood: cards_of(mask & !used).collect(),
    }
}

/// The least deadwood in `hand`.
fn deadwood(hand: Mask) -> u32 {
    best_melding(hand).0
}

/// Whether `card` can be laid off on `meld`: a set's missing card, or a card at either
/// end of a run.
fn extends(meld: Mask, card: Mask) -> bool {
    let first = meld.trailing_zeros();
    let last = meld.ilog2();
    // A run stays in one suit's 13 bits; a set spans suits.
    if last / 13 != first / 13 {
        // Every card of a set shares its rank: same bit within the suit.
        return card.trailing_zeros() % 13 == first % 13;
    }
    let below = !first.is_multiple_of(13) && card == 1 << (first - 1);
    let above = last % 13 < 12 && card == 1 << (last + 1);
    below || above
}

/// The defender's least deadwood after arranging their own melds and laying deadwood off
/// on the knocker's `melds`, with the cards laid off.
fn defend(hand: Mask, knocker_melds: &[Mask]) -> (u32, Mask) {
    let melds = candidate_melds(hand);
    let mut best = (u32::MAX, 0);
    each_arrangement(&melds, &mut |used, _| {
        let mut left = hand & !used;
        let mut targets = knocker_melds.to_vec();
        // Laying off one card can open the next, as down a run, so repeat until stuck.
        let mut laid = 0;
        loop {
            let found = cards_of(left).map(bit).find_map(|card| {
                let target = targets.iter().position(|&meld| extends(meld, card))?;
                Some((card, target))
            });
            let Some((card, target)) = found else {
                break;
            };
            targets[target] |= card;
            left &= !card;
            laid |= card;
        }
        let points = points_of(left);
        if points < best.0 {
            best = (points, laid);
        }
    });
    best
}

/// Whose turn it is to do what.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// The player to move draws from the stock or takes the discard.
    Draw,
    /// The player to move, holding 11 cards, discards or knocks.
    Discard,
    /// The hand is over; see [`GinRummy::result`].
    HandOver,
}

/// One action of the player to move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Draw the top card of the stock.
    DrawStock,
    /// Take the top card of the discard pile.
    TakeDiscard,
    /// Discard this card, ending the turn.
    Discard(Card),
    /// Discard this card face down and knock.
    Knock(Card),
}

/// How a hand ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HandResult {
    /// A player knocked or went gin.
    Knocked {
        /// The player who knocked.
        knocker: usize,
        /// The player who scored.
        winner: usize,
        /// The points scored.
        points: u32,
        /// Whether the knocker went gin.
        gin: bool,
        /// Whether the defender undercut the knocker.
        undercut: bool,
        /// Each player's deadwood, after the defender's lay-offs.
        deadwood: [u32; 2],
        /// The cards the defender laid off on the knocker's melds.
        laid_off: Vec<Card>,
    },
    /// The stock ran low with no knock; nobody scores.
    Drawn,
}

impl HandResult {
    /// The player who scored, if anyone did.
    #[must_use]
    pub const fn winner(&self) -> Option<usize> {
        match self {
            Self::Knocked { winner, .. } => Some(*winner),
            Self::Drawn => None,
        }
    }
}

/// Something that happened, for the commentary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// `player` drew from the stock; `card` is known only to them.
    DrewStock {
        /// Who drew.
        player: usize,
        /// The card drawn.
        card: Card,
    },
    /// `player` took `card` from the discard pile.
    TookDiscard {
        /// Who took it.
        player: usize,
        /// The card taken.
        card: Card,
    },
    /// `player` discarded `card`.
    Discarded {
        /// Who discarded.
        player: usize,
        /// The card discarded.
        card: Card,
    },
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MoveError {
    /// The action does not fit the phase or the turn.
    #[error("that is not possible now")]
    WrongPhase,
    /// The card is not in the hand.
    #[error("that card is not in your hand")]
    NotInHand,
    /// The card was just taken from the discard pile.
    #[error("a card taken from the discard pile cannot be discarded in the same turn")]
    JustTaken,
    /// The deadwood is too high to knock.
    #[error("you can knock only with 10 or less deadwood")]
    TooMuchDeadwood,
}

/// A game of Gin Rummy between you (player 0) and the computer (player 1).
#[derive(Debug, Serialize, Deserialize)]
pub struct GinRummy {
    hands: [Vec<Card>; 2],
    stock: Vec<Card>,
    discard: Vec<Card>,
    current: usize,
    phase: Phase,
    /// The card taken from the discard pile this turn, which may not go straight back.
    taken: Option<Card>,
    /// Cards each player was seen to take from the discard pile and still holds.
    known: [Mask; 2],
    scores: [u32; 2],
    hand_number: u32,
    result: Option<HandResult>,
    events: Vec<Event>,
    /// Not saved: a resumed game shuffles later hands from fresh random numbers.
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl GinRummy {
    /// Start a game whose shuffles come from `seed`.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::gin::{GinRummy, HAND, YOU};
    ///
    /// let game = GinRummy::new(3);
    /// assert_eq!(game.hand(YOU).len(), HAND);
    /// assert_eq!(game.stock_len(), 52 - 2 * HAND - 1);
    /// ```
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut game = Self {
            hands: [Vec::new(), Vec::new()],
            stock: Vec::new(),
            discard: Vec::new(),
            current: YOU,
            phase: Phase::Draw,
            taken: None,
            known: [0; 2],
            scores: [0; 2],
            hand_number: 0,
            result: None,
            events: Vec::new(),
            rng: StdRng::seed_from_u64(seed),
        };
        game.deal();
        game
    }

    /// Deal a hand: ten cards each, one card face up to start the discard pile. The
    /// players take turns to go first, hand by hand.
    fn deal(&mut self) {
        let mut deck = Deck::standard();
        deck.shuffle(&mut self.rng);
        for hand in &mut self.hands {
            *hand = deck.deal(HAND);
        }
        self.discard = deck.deal(1);
        self.stock = deck.deal(deck.len());
        self.current = usize::from(self.hand_number % 2 == 1);
        self.phase = Phase::Draw;
        self.taken = None;
        self.known = [0; 2];
        self.result = None;
        self.events.clear();
    }

    /// Deal the next hand, unless the game is over.
    pub fn next_hand(&mut self) {
        if self.phase == Phase::HandOver && self.winner().is_none() {
            self.hand_number += 1;
            self.deal();
        }
    }

    /// The cards held by `player`.
    #[must_use]
    pub fn hand(&self, player: usize) -> &[Card] {
        &self.hands[player]
    }

    /// The top card of the discard pile.
    #[must_use]
    pub fn discard_top(&self) -> Option<Card> {
        self.discard.last().copied()
    }

    /// Cards left in the stock.
    #[must_use]
    pub fn stock_len(&self) -> usize {
        self.stock.len()
    }

    /// The player to move.
    #[must_use]
    pub const fn current(&self) -> usize {
        self.current
    }

    /// What the player to move must do.
    #[must_use]
    pub const fn phase(&self) -> Phase {
        self.phase
    }

    /// Each player's points in the game.
    #[must_use]
    pub const fn scores(&self) -> [u32; 2] {
        self.scores
    }

    /// How the last hand ended, once it has.
    #[must_use]
    pub const fn result(&self) -> Option<&HandResult> {
        self.result.as_ref()
    }

    /// The player who reached [`GAME_TARGET`], once one has.
    #[must_use]
    pub fn winner(&self) -> Option<usize> {
        (0..2).find(|&player| self.scores[player] >= GAME_TARGET)
    }

    /// What happened this hand, oldest first.
    #[must_use]
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The card just taken from the discard pile, which may not be discarded this turn.
    #[must_use]
    pub const fn just_taken(&self) -> Option<Card> {
        self.taken
    }

    /// Whether discarding `card` now would leave little enough deadwood to knock.
    #[must_use]
    pub fn can_knock_with(&self, card: Card) -> bool {
        self.phase == Phase::Discard
            && self.taken != Some(card)
            && self.hands[self.current].contains(&card)
            && deadwood(mask_of(&self.hands[self.current]) & !bit(card)) <= KNOCK_LIMIT
    }

    /// Carry out `action` for the player to move.
    ///
    /// # Errors
    ///
    /// [`MoveError::WrongPhase`] for an action that does not fit the phase,
    /// [`MoveError::NotInHand`] and [`MoveError::JustTaken`] for a discard that is not
    /// allowed, and [`MoveError::TooMuchDeadwood`] for a knock with too much deadwood.
    pub fn act(&mut self, action: Action) -> Result<(), MoveError> {
        let player = self.current;
        match (self.phase, action) {
            (Phase::Draw, Action::DrawStock) => {
                let card = self.stock.pop().ok_or(MoveError::WrongPhase)?;
                self.hands[player].push(card);
                self.events.push(Event::DrewStock { player, card });
                self.phase = Phase::Discard;
            }
            (Phase::Draw, Action::TakeDiscard) => {
                let card = self.discard.pop().ok_or(MoveError::WrongPhase)?;
                self.hands[player].push(card);
                self.known[player] |= bit(card);
                self.taken = Some(card);
                self.events.push(Event::TookDiscard { player, card });
                self.phase = Phase::Discard;
            }
            (Phase::Discard, Action::Discard(card) | Action::Knock(card)) => {
                let index = self.hands[player]
                    .iter()
                    .position(|&held| held == card)
                    .ok_or(MoveError::NotInHand)?;
                if self.taken == Some(card) {
                    return Err(MoveError::JustTaken);
                }
                let knocking = matches!(action, Action::Knock(_));
                if knocking && !self.can_knock_with(card) {
                    return Err(MoveError::TooMuchDeadwood);
                }
                self.hands[player].swap_remove(index);
                self.known[player] &= !bit(card);
                self.discard.push(card);
                self.taken = None;
                self.events.push(Event::Discarded { player, card });
                if knocking {
                    self.knock(player);
                } else if self.stock.len() <= STOCK_FLOOR {
                    self.end_hand(HandResult::Drawn);
                } else {
                    self.current = 1 - player;
                    self.phase = Phase::Draw;
                }
            }
            (Phase::Draw, Action::Discard(_) | Action::Knock(_))
            | (Phase::Discard, Action::DrawStock | Action::TakeDiscard)
            | (Phase::HandOver, _) => return Err(MoveError::WrongPhase),
        }
        Ok(())
    }

    /// Score a knock by `knocker`, whose hand now holds ten cards.
    fn knock(&mut self, knocker: usize) {
        let defender = 1 - knocker;
        let (knocker_deadwood, melds) = best_melding(mask_of(&self.hands[knocker]));
        let gin = knocker_deadwood == 0;
        let defender_hand = mask_of(&self.hands[defender]);
        // No lay-offs against gin.
        let (defender_deadwood, laid) = if gin {
            (deadwood(defender_hand), 0)
        } else {
            defend(defender_hand, &melds)
        };
        let undercut = !gin && defender_deadwood <= knocker_deadwood;
        let (winner, points) = if gin {
            (knocker, defender_deadwood + GIN_BONUS)
        } else if undercut {
            (
                defender,
                knocker_deadwood - defender_deadwood + UNDERCUT_BONUS,
            )
        } else {
            (knocker, defender_deadwood - knocker_deadwood)
        };
        let mut deadwood = [0; 2];
        deadwood[knocker] = knocker_deadwood;
        deadwood[defender] = defender_deadwood;
        self.scores[winner] += points;
        self.end_hand(HandResult::Knocked {
            knocker,
            winner,
            points,
            gin,
            undercut,
            deadwood,
            laid_off: cards_of(laid).collect(),
        });
    }

    fn end_hand(&mut self, result: HandResult) {
        self.result = Some(result);
        self.phase = Phase::HandOver;
    }

    /// What the computer would do as the player to move, judging only from that player's
    /// hand, the discard pile and the cards the other player was seen to take.
    #[must_use]
    pub fn computer_action(&self) -> Action {
        let player = self.current;
        let hand = mask_of(&self.hands[player]);
        match self.phase {
            Phase::Draw => {
                let worth_taking = self.discard_top().is_some_and(|top| {
                    // Taking it must lower the deadwood after the best other discard.
                    let with = hand | bit(top);
                    let after = cards_of(hand).map(|card| deadwood(with & !bit(card))).min();
                    after.is_some_and(|after| after < deadwood(hand))
                });
                if worth_taking || self.stock.is_empty() {
                    Action::TakeDiscard
                } else {
                    Action::DrawStock
                }
            }
            Phase::Discard | Phase::HandOver => match self.best_discard(player) {
                Some(card) if self.can_knock_with(card) => Action::Knock(card),
                Some(card) => Action::Discard(card),
                // Only an empty hand has no discard, and no hand is ever empty.
                None => Action::DrawStock,
            },
        }
    }

    /// The discard leaving the least deadwood; among equals, the card least useful to the
    /// other player, then the highest.
    fn best_discard(&self, player: usize) -> Option<Card> {
        let hand = mask_of(&self.hands[player]);
        let theirs = self.known[1 - player];
        let helps_them = |card: Card| {
            candidate_melds(theirs | bit(card))
                .iter()
                .any(|&meld| meld & bit(card) != 0)
        };
        cards_of(hand)
            .filter(|&card| self.taken != Some(card))
            .min_by_key(|&card| {
                (
                    deadwood(hand & !bit(card)),
                    helps_them(card),
                    std::cmp::Reverse(card_points(card)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    #[test]
    fn masks_and_cards_convert_both_ways() {
        let cards = [card(Rank::Ace, Suit::Clubs), card(Rank::King, Suit::Spades)];
        let mask = mask_of(&cards);
        assert_eq!(mask.count_ones(), 2);
        assert_eq!(cards_of(mask).collect::<Vec<_>>(), cards);
        assert_eq!(card_points(card(Rank::Queen, Suit::Hearts)), 10);
    }

    #[test]
    fn arranging_prefers_the_melds_with_least_deadwood() {
        // 7-8-9 of hearts and three 9s: the 9 of hearts can serve only one of them.
        let hand = [
            card(Rank::Seven, Suit::Hearts),
            card(Rank::Eight, Suit::Hearts),
            card(Rank::Nine, Suit::Hearts),
            card(Rank::Nine, Suit::Clubs),
            card(Rank::Nine, Suit::Spades),
            card(Rank::Nine, Suit::Diamonds),
            card(Rank::Two, Suit::Clubs),
        ];
        let melding = arrange(&hand);
        // Run 7-8-9 of hearts plus the other three 9s as a set leaves only the 2.
        assert_eq!(melding.melds.len(), 2);
        assert_eq!(melding.deadwood, [card(Rank::Two, Suit::Clubs)]);
        assert_eq!(melding.deadwood_points(), 2);
    }

    #[test]
    fn cards_extend_sets_and_both_ends_of_runs() {
        let run = mask_of(&[
            card(Rank::Four, Suit::Spades),
            card(Rank::Five, Suit::Spades),
            card(Rank::Six, Suit::Spades),
        ]);
        assert!(extends(run, bit(card(Rank::Three, Suit::Spades))));
        assert!(extends(run, bit(card(Rank::Seven, Suit::Spades))));
        assert!(!extends(run, bit(card(Rank::Seven, Suit::Hearts))));
        let set = mask_of(&[
            card(Rank::Jack, Suit::Clubs),
            card(Rank::Jack, Suit::Hearts),
            card(Rank::Jack, Suit::Spades),
        ]);
        assert!(extends(set, bit(card(Rank::Jack, Suit::Diamonds))));
        assert!(!extends(set, bit(card(Rank::Queen, Suit::Diamonds))));
        // A run ending in a King takes nothing above it.
        let high = mask_of(&[
            card(Rank::Jack, Suit::Clubs),
            card(Rank::Queen, Suit::Clubs),
            card(Rank::King, Suit::Clubs),
        ]);
        assert!(!extends(high, bit(card(Rank::Ace, Suit::Diamonds))));
    }

    /// A game in its discard phase with `you` (eleven cards) to move and `them` defending.
    fn knocking_game(you: &[Card], them: &[Card]) -> GinRummy {
        let mut game = GinRummy::new(1);
        game.hands = [you.to_vec(), them.to_vec()];
        game.current = YOU;
        game.phase = Phase::Discard;
        game.taken = None;
        game
    }

    fn run(suit: Suit, ranks: &[Rank]) -> Vec<Card> {
        ranks.iter().map(|&rank| card(rank, suit)).collect()
    }

    #[test]
    fn a_knock_scores_the_difference_after_lay_offs() {
        // You: 2-3-4 and 7-8-9 of hearts, three Kings, the 5 of clubs, and a Queen to
        // discard: 5 deadwood.
        let mut you = run(Suit::Hearts, &[Rank::Two, Rank::Three, Rank::Four]);
        you.extend(run(Suit::Hearts, &[Rank::Seven, Rank::Eight, Rank::Nine]));
        you.extend([
            card(Rank::King, Suit::Clubs),
            card(Rank::King, Suit::Spades),
            card(Rank::King, Suit::Diamonds),
            card(Rank::Five, Suit::Clubs),
        ]);
        let discard = card(Rank::Queen, Suit::Diamonds);
        you.push(discard);
        // Them: the 10 of hearts and the King of hearts lay off, leaving 6 + 4.
        let mut them = run(Suit::Spades, &[Rank::Four, Rank::Five, Rank::Six]);
        them.extend(run(Suit::Clubs, &[Rank::Eight, Rank::Nine, Rank::Ten]));
        them.extend([
            card(Rank::Ten, Suit::Hearts),
            card(Rank::King, Suit::Hearts),
            card(Rank::Six, Suit::Diamonds),
            card(Rank::Four, Suit::Diamonds),
        ]);
        let mut game = knocking_game(&you, &them);

        assert!(game.can_knock_with(discard));
        game.act(Action::Knock(discard)).expect("5 deadwood");

        let Some(HandResult::Knocked {
            winner,
            points,
            deadwood,
            laid_off,
            undercut,
            gin,
            ..
        }) = game.result().cloned()
        else {
            panic!("the hand ended in a knock");
        };
        assert_eq!(laid_off.len(), 2);
        assert_eq!(deadwood, [5, 10]);
        assert_eq!((winner, points, undercut, gin), (YOU, 5, false, false));
        assert_eq!(game.scores(), [5, 0]);
        assert_eq!(game.phase(), Phase::HandOver);
    }

    #[test]
    fn a_lower_defence_undercuts_and_gin_earns_the_bonus() {
        let mut you = run(Suit::Hearts, &[Rank::Two, Rank::Three, Rank::Four]);
        you.extend(run(Suit::Hearts, &[Rank::Seven, Rank::Eight, Rank::Nine]));
        you.extend(run(Suit::Clubs, &[Rank::Jack, Rank::Queen, Rank::King]));
        you.extend([
            card(Rank::Six, Suit::Spades),
            card(Rank::King, Suit::Diamonds),
        ]);
        let mut them = run(Suit::Spades, &[Rank::Ace, Rank::Two, Rank::Three]);
        them.extend(run(Suit::Diamonds, &[Rank::Four, Rank::Five, Rank::Six]));
        them.extend(run(Suit::Clubs, &[Rank::Four, Rank::Five, Rank::Six]));
        them.push(card(Rank::Two, Suit::Diamonds));

        let mut undercut = knocking_game(&you, &them);
        undercut
            .act(Action::Knock(card(Rank::King, Suit::Diamonds)))
            .expect("6 deadwood");
        assert_eq!(
            undercut.result().and_then(HandResult::winner),
            Some(COMPUTER)
        );
        assert_eq!(undercut.scores(), [0, 6 - 2 + UNDERCUT_BONUS]);

        // Swap the 6 for a 10 of hearts: gin.
        let mut gin_hand = you.clone();
        gin_hand[9] = card(Rank::Ten, Suit::Hearts);
        let mut gin = knocking_game(&gin_hand, &them);
        gin.act(Action::Knock(card(Rank::King, Suit::Diamonds)))
            .expect("no deadwood");
        assert_eq!(gin.scores(), [2 + GIN_BONUS, 0]);
    }

    #[test]
    fn turns_follow_draw_then_discard_and_refuse_the_rest() {
        let mut game = GinRummy::new(4);
        let first = game.current();
        let top = game.discard_top().expect("an upcard");

        assert_eq!(
            game.act(Action::Discard(game.hand(first)[0])),
            Err(MoveError::WrongPhase)
        );
        game.act(Action::TakeDiscard).expect("the upcard");
        assert_eq!(game.act(Action::Discard(top)), Err(MoveError::JustTaken));
        assert_eq!(game.act(Action::DrawStock), Err(MoveError::WrongPhase));
        let other = game.hand(first)[0];
        game.act(Action::Discard(other)).expect("another card");
        assert_eq!(game.current(), 1 - first);
        assert_eq!(game.phase(), Phase::Draw);
        assert_eq!(game.discard_top(), Some(other));
    }

    #[test]
    fn computer_games_finish_and_scores_reach_the_target() {
        for seed in 0..5 {
            let mut game = GinRummy::new(seed);
            for _ in 0..200 {
                if game.winner().is_some() {
                    break;
                }
                if game.phase() == Phase::HandOver {
                    game.next_hand();
                    continue;
                }
                game.act(game.computer_action())
                    .expect("the computer acts legally");
                let total: usize = game.hands.iter().map(Vec::len).sum::<usize>()
                    + game.stock_len()
                    + game.discard.len();
                assert_eq!(total, 52);
            }
            assert!(game.scores().iter().any(|&score| score > 0));
        }
    }
}
