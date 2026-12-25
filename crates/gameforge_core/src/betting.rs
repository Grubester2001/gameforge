//! Betting rules shared by Five-Card Draw and Texas Hold 'em: stacks, forced bets, betting
//! rounds, all-ins, side pots, and the computer's betting decision.
//!
//! A [`Betting`] holds every seat's chips across hands. Each hand a game calls
//! [`Betting::start_hand`], posts antes or blinds, and runs betting rounds with
//! [`Betting::start_round`] and [`Betting::act`]. At the end, [`Betting::award`] pays every
//! pot (side pots included) to the best eligible hand.

use rand::{Rng, RngExt};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::holdem::Street;
use crate::poker::{HandCategory, HandValue};
use crate::table::{turned_seat, turned_slice};

/// Something a player does when it is their turn to bet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    /// Give up the hand and any chips already in the pot.
    Fold,
    /// Bet nothing more; only possible when nobody has bet in this round.
    Check,
    /// Match the current bet, or put in every chip if that is less.
    Call,
    /// Bet or raise so the seat's total bet this round becomes the amount. Raising to all of
    /// a stack goes all in, even when it is less than a full raise.
    RaiseTo(u32),
}

/// A forced bet posted before the cards are seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Forced {
    /// Hold 'em: the seat after the dealer posts half a bet.
    SmallBlind,
    /// Hold 'em: the next seat posts a full bet.
    BigBlind,
}

/// Something that happened at a poker table, for the running commentary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// Every seat put an ante of this many chips into the pot.
    Antes(u32),
    /// A seat posted a blind.
    Posted {
        /// Who posted.
        seat: usize,
        /// Which blind.
        blind: Forced,
        /// Chips posted (less than the blind when the seat was short).
        amount: u32,
    },
    /// A seat bet, called, checked or folded.
    Acted {
        /// Who acted.
        seat: usize,
        /// What they did; a raise carries the new total bet.
        action: Action,
        /// Chips added: the call amount for a call, the new total bet for a raise.
        amount: u32,
        /// Whether the seat has no chips left.
        all_in: bool,
    },
    /// Five-Card Draw: a seat swapped this many cards (0 means it stood pat).
    Drew {
        /// Who drew.
        seat: usize,
        /// Cards swapped.
        count: usize,
    },
    /// Hold 'em: community cards were dealt, opening this street (the flop, turn or river).
    Dealt(Street),
    /// A seat won chips, with the hand shown (none when everyone else folded).
    Won {
        /// Who won.
        seat: usize,
        /// Chips won.
        amount: u32,
        /// The winning hand's category at a showdown.
        hand: Option<HandCategory>,
    },
}

impl Event {
    /// The same event with the seats turned so that seat `by` becomes seat 0.
    pub(crate) fn turned(self, by: usize, seats: usize) -> Self {
        let turn = |seat| turned_seat(seat, by, seats);
        match self {
            Self::Posted {
                seat,
                blind,
                amount,
            } => Self::Posted {
                seat: turn(seat),
                blind,
                amount,
            },
            Self::Acted {
                seat,
                action,
                amount,
                all_in,
            } => Self::Acted {
                seat: turn(seat),
                action,
                amount,
                all_in,
            },
            Self::Drew { seat, count } => Self::Drew {
                seat: turn(seat),
                count,
            },
            Self::Won { seat, amount, hand } => Self::Won {
                seat: turn(seat),
                amount,
                hand,
            },
            Self::Antes(_) | Self::Dealt(_) => self,
        }
    }
}

/// What the player to act may do, for the buttons on the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// Chips needed to call; 0 means checking is possible.
    pub to_call: u32,
    /// The smallest total to raise to, or `None` when raising is impossible.
    pub min_raise_to: Option<u32>,
    /// The largest total to raise to: the whole stack.
    pub max_raise_to: u32,
}

/// Why a betting action was refused. The state is unchanged after any error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BetError {
    /// The betting round is complete; nobody is due to act.
    #[error("nobody is due to act")]
    RoundOver,
    /// There is a bet to call, so checking is not allowed.
    #[error("there is a bet to call")]
    CannotCheck,
    /// A raise must be at least the size of the previous bet or raise.
    #[error("raise to at least {0}")]
    RaiseTooSmall(u32),
    /// A raise cannot exceed the chips in front of the player.
    #[error("you only have chips to raise to {0}")]
    RaiseTooLarge(u32),
}

/// One pot: the chips in it and the seats that can win it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pot {
    /// Chips in the pot.
    pub amount: u32,
    /// Seats still in the hand that put in enough to win it.
    pub eligible: Vec<usize>,
}

/// Chips and bets around a poker table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Betting {
    stacks: Vec<u32>,
    /// Chips each seat has bet in the current round.
    bets: Vec<u32>,
    /// Chips each seat has put in during the whole hand.
    contributed: Vec<u32>,
    folded: Vec<bool>,
    /// Whether each seat has acted since the last bet or raise.
    acted: Vec<bool>,
    current: Option<usize>,
    /// The largest bet this round.
    high_bet: u32,
    /// The smallest raise allowed: the size of the last bet or raise.
    min_raise: u32,
    big_blind: u32,
}

impl Betting {
    /// Seat `players` players with `stack` chips each.
    ///
    /// # Arguments
    ///
    /// * `players` - Seats at the table.
    /// * `stack` - Chips each seat starts with.
    /// * `big_blind` - The smallest bet, used as the minimum raise.
    #[must_use]
    pub fn new(players: usize, stack: u32, big_blind: u32) -> Self {
        Self {
            stacks: vec![stack; players],
            bets: vec![0; players],
            contributed: vec![0; players],
            folded: vec![false; players],
            acted: vec![false; players],
            current: None,
            high_bet: 0,
            min_raise: big_blind,
            big_blind,
        }
    }

    /// The same state with the seats turned so that seat `by` becomes seat 0.
    pub(crate) fn turned(&self, by: usize) -> Self {
        Self {
            stacks: turned_slice(&self.stacks, by),
            bets: turned_slice(&self.bets, by),
            contributed: turned_slice(&self.contributed, by),
            folded: turned_slice(&self.folded, by),
            acted: turned_slice(&self.acted, by),
            current: self
                .current
                .map(|seat| turned_seat(seat, by, self.players())),
            high_bet: self.high_bet,
            min_raise: self.min_raise,
            big_blind: self.big_blind,
        }
    }

    /// Number of seats.
    #[must_use]
    pub fn players(&self) -> usize {
        self.stacks.len()
    }

    /// The big blind: the smallest bet and raise.
    #[must_use]
    pub const fn big_blind(&self) -> u32 {
        self.big_blind
    }

    /// Chips in front of `seat`, not yet bet.
    #[must_use]
    pub fn stack(&self, seat: usize) -> u32 {
        self.stacks[seat]
    }

    /// Chips `seat` has bet in the current round.
    #[must_use]
    pub fn bet(&self, seat: usize) -> u32 {
        self.bets[seat]
    }

    /// Whether `seat` has folded this hand (seats without chips sit the hand out folded).
    #[must_use]
    pub fn has_folded(&self, seat: usize) -> bool {
        self.folded[seat]
    }

    /// Whether `seat` is still in the hand with no chips left to bet.
    #[must_use]
    pub fn is_all_in(&self, seat: usize) -> bool {
        !self.folded[seat] && self.stacks[seat] == 0
    }

    /// Total chips in the pot, bets of the current round included.
    #[must_use]
    pub fn pot(&self) -> u32 {
        self.contributed.iter().sum()
    }

    /// The seat due to act, or `None` once the round is complete.
    #[must_use]
    pub const fn current(&self) -> Option<usize> {
        self.current
    }

    /// Seats still in the hand.
    pub fn in_hand(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.players()).filter(|&seat| !self.folded[seat])
    }

    /// Seats that still hold chips; the others are out of the game.
    pub fn with_chips(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.players()).filter(|&seat| self.stacks[seat] > 0)
    }

    /// Begin a hand: clear the bets, and sit out every seat with no chips.
    pub fn start_hand(&mut self) {
        for seat in 0..self.players() {
            self.bets[seat] = 0;
            self.contributed[seat] = 0;
            self.folded[seat] = self.stacks[seat] == 0;
            self.acted[seat] = false;
        }
        self.current = None;
        self.high_bet = 0;
        self.min_raise = self.big_blind;
    }

    /// Take a forced bet (an ante or a blind) from `seat`, or all its chips if it has fewer.
    ///
    /// # Arguments
    ///
    /// * `seat` - Who pays.
    /// * `amount` - The forced bet.
    /// * `counts_as_bet` - `true` for a blind, which counts toward calling this round; `false`
    ///   for an ante, which goes straight into the pot.
    pub fn force(&mut self, seat: usize, amount: u32, counts_as_bet: bool) {
        let paid = amount.min(self.stacks[seat]);
        self.stacks[seat] -= paid;
        self.contributed[seat] += paid;
        if counts_as_bet {
            self.bets[seat] += paid;
            self.high_bet = self.high_bet.max(self.bets[seat]);
        }
    }

    /// Begin a betting round with `first` (or the next seat after it that can bet) to act.
    ///
    /// Bets from a previous round are cleared unless `keep_bets` is set, as it is before the
    /// first round of Hold 'em while the blinds stand.
    pub fn start_round(&mut self, first: usize, keep_bets: bool) {
        if !keep_bets {
            self.bets.iter_mut().for_each(|bet| *bet = 0);
            self.high_bet = 0;
        }
        self.min_raise = self.big_blind;
        self.acted.iter_mut().for_each(|acted| *acted = false);
        self.current = None;
        self.current = self.next_to_act(first);
    }

    /// Whether `seat` can still bet: in the hand and holding chips.
    fn can_bet(&self, seat: usize) -> bool {
        !self.folded[seat] && self.stacks[seat] > 0
    }

    /// The first seat from `start` onward (wrapping) that still owes action, if any.
    fn next_to_act(&self, start: usize) -> Option<usize> {
        if self.in_hand().count() < 2 {
            return None;
        }
        let players = self.players();
        // With one seat left able to bet and nothing to call, there is nobody to bet against.
        let bettors = (0..players).filter(|&seat| self.can_bet(seat)).count();
        (0..players)
            .map(|offset| (start + offset) % players)
            .find(|&seat| {
                let owes = !self.acted[seat] || self.bets[seat] < self.high_bet;
                let facing_bet = self.bets[seat] < self.high_bet;
                self.can_bet(seat) && owes && (bettors > 1 || facing_bet)
            })
    }

    /// What the seat due to act may do.
    ///
    /// # Returns
    ///
    /// `None` once the round is complete.
    #[must_use]
    pub fn options(&self) -> Option<Options> {
        let seat = self.current?;
        let to_call = (self.high_bet - self.bets[seat]).min(self.stacks[seat]);
        let max_raise_to = self.bets[seat] + self.stacks[seat];
        let full_raise = self.high_bet + self.min_raise;
        // Raising needs chips beyond the call, and someone else still able to call it.
        let others_can_bet = (0..self.players()).any(|other| other != seat && self.can_bet(other));
        let min_raise_to =
            (max_raise_to > self.high_bet && others_can_bet).then(|| full_raise.min(max_raise_to));
        Some(Options {
            to_call,
            min_raise_to,
            max_raise_to,
        })
    }

    /// Play `action` for the seat due to act, then pass the turn on.
    ///
    /// # Returns
    ///
    /// The [`Event::Acted`] describing what happened, for the commentary.
    ///
    /// # Errors
    ///
    /// Returns [`BetError::RoundOver`] when nobody is due to act, [`BetError::CannotCheck`]
    /// when facing a bet, and [`BetError::RaiseTooSmall`] or [`BetError::RaiseTooLarge`] for
    /// raises outside the allowed range.
    pub fn act(&mut self, action: Action) -> Result<Event, BetError> {
        let options = self.options().ok_or(BetError::RoundOver)?;
        let Some(seat) = self.current else {
            return Err(BetError::RoundOver);
        };
        let mut amount = 0;
        match action {
            Action::Fold => self.folded[seat] = true,
            Action::Check if options.to_call > 0 => return Err(BetError::CannotCheck),
            Action::Check => {}
            Action::Call => {
                amount = options.to_call;
                self.put_in(seat, amount);
            }
            Action::RaiseTo(total) => {
                let min = options
                    .min_raise_to
                    .ok_or(BetError::RaiseTooLarge(self.high_bet))?;
                if total > options.max_raise_to {
                    return Err(BetError::RaiseTooLarge(options.max_raise_to));
                }
                if total < min {
                    return Err(BetError::RaiseTooSmall(min));
                }
                self.min_raise = self.min_raise.max(total - self.high_bet);
                self.high_bet = total;
                amount = total;
                self.put_in(seat, total - self.bets[seat]);
                // A raise reopens the betting for everyone else.
                self.acted.iter_mut().for_each(|acted| *acted = false);
            }
        }
        self.acted[seat] = true;
        self.current = self.next_to_act((seat + 1) % self.players());
        Ok(Event::Acted {
            seat,
            action,
            amount,
            all_in: self.is_all_in(seat),
        })
    }

    /// The first seat after `seat` (wrapping) that still holds chips, or `seat` itself.
    #[must_use]
    pub fn next_with_chips(&self, seat: usize) -> usize {
        let players = self.players();
        (1..=players)
            .map(|offset| (seat + offset) % players)
            .find(|&next| self.stacks[next] > 0)
            .unwrap_or(seat)
    }

    fn put_in(&mut self, seat: usize, chips: u32) {
        self.stacks[seat] -= chips;
        self.bets[seat] += chips;
        self.contributed[seat] += chips;
    }

    /// Whether the rest of the hand needs no more betting: at most one seat can still bet.
    #[must_use]
    pub fn betting_closed(&self) -> bool {
        self.in_hand().filter(|&seat| self.can_bet(seat)).count() < 2
    }

    /// The main pot and any side pots, smallest stake first.
    ///
    /// Each pot holds what every seat put in up to one all-in level; only seats still in the
    /// hand that reached that level (or can still bet to reach it) can win it.
    #[must_use]
    pub fn pots(&self) -> Vec<Pot> {
        // A new pot starts above each all-in stake; the last pot runs to the highest stake.
        let top = self
            .in_hand()
            .map(|seat| self.contributed[seat])
            .max()
            .unwrap_or(0);
        let mut levels: Vec<u32> = self
            .in_hand()
            .filter(|&seat| self.is_all_in(seat))
            .map(|seat| self.contributed[seat])
            .chain(std::iter::once(top))
            .collect();
        levels.sort_unstable();
        levels.dedup();
        let mut pots: Vec<Pot> = Vec::with_capacity(levels.len());
        let mut floor = 0;
        for level in levels {
            let amount = self
                .contributed
                .iter()
                .map(|&paid| paid.min(level) - paid.min(floor))
                .sum();
            let eligible = self
                .in_hand()
                .filter(|&seat| self.contributed[seat] >= level || !self.is_all_in(seat))
                .collect();
            pots.push(Pot { amount, eligible });
            floor = level;
        }
        // Chips folded seats put in above the highest live stake join the last pot.
        let extra: u32 = self
            .contributed
            .iter()
            .map(|&paid| paid.saturating_sub(floor))
            .sum();
        if let Some(last) = pots.last_mut() {
            last.amount += extra;
        }
        pots
    }

    /// Pay every pot to its best eligible hands, splitting ties; odd chips go to the first
    /// winner after `button`.
    ///
    /// # Arguments
    ///
    /// * `strength` - A comparable hand value for each seat still in; larger is better.
    /// * `button` - The dealer's seat, for the odd chips.
    ///
    /// # Returns
    ///
    /// The chips each seat won, indexed by seat.
    pub fn award<V: Ord + Copy>(
        &mut self,
        strength: impl Fn(usize) -> V,
        button: usize,
    ) -> Vec<u32> {
        let players = self.players();
        let mut won = vec![0; players];
        for pot in self.pots() {
            let Some(best) = pot.eligible.iter().map(|&seat| strength(seat)).max() else {
                continue;
            };
            // Winners in order from the seat after the button, so odd chips go there first.
            let winners: Vec<usize> = (1..=players)
                .map(|offset| (button + offset) % players)
                .filter(|seat| pot.eligible.contains(seat) && strength(*seat) == best)
                .collect();
            let share = pot.amount / u32::try_from(winners.len()).unwrap_or(1);
            let mut odd = pot.amount - share * u32::try_from(winners.len()).unwrap_or(1);
            for seat in winners {
                won[seat] += share + u32::from(odd > 0);
                odd = odd.saturating_sub(1);
            }
        }
        for (stack, chips) in self.stacks.iter_mut().zip(&won) {
            *stack += chips;
        }
        self.contributed.iter_mut().for_each(|paid| *paid = 0);
        self.bets.iter_mut().for_each(|bet| *bet = 0);
        self.current = None;
        won
    }

    /// End the hand: pay the pots by `values` and describe the winners.
    ///
    /// # Arguments
    ///
    /// * `values` - Each seat's shown hand; leave them all `None` when everyone else folded.
    /// * `button` - The dealer's seat, for odd chips.
    ///
    /// # Returns
    ///
    /// One [`Event::Won`] per seat that won chips.
    pub fn settle(&mut self, values: &[Option<HandValue>], button: usize) -> Vec<Event> {
        let won = self.award(|seat| values[seat], button);
        won.iter()
            .enumerate()
            .filter(|&(_, &amount)| amount > 0)
            .map(|(seat, &amount)| Event::Won {
                seat,
                amount,
                hand: values[seat].map(HandValue::category),
            })
            .collect()
    }
}

/// The computer's betting decision from its chance of winning.
///
/// It calls when its `equity` beats the pot odds, raises with a strong edge (more often the
/// stronger it is), and now and then bluffs or slow-plays so it is not too predictable.
///
/// # Arguments
///
/// * `equity` - Estimated chance of winning the pot, 0 to 1.
/// * `options` - What the seat may do, from [`Betting::options`].
/// * `pot` - Chips already in the pot.
/// * `big_blind` - The base bet size, used to size raises.
/// * `rng` - Randomness for the mixed choices.
pub fn decide<R: Rng + ?Sized>(
    equity: f64,
    options: Options,
    pot: u32,
    big_blind: u32,
    rng: &mut R,
) -> Action {
    let strong = equity > 0.65 || (equity > 0.5 && rng.random_bool(0.5));
    if let Some(raise) = raise(equity, options, pot, big_blind)
        && (strong && rng.random_bool(0.8) || rng.random_bool(0.04))
    {
        return raise;
    }
    call_or_fold(
        equity >= pot_odds(options, pot) || rng.random_bool(0.05),
        options,
    )
}

/// The steady betting choice from a chance of winning, with none of [`decide`]'s bluffs
/// or slow play: raise with a strong edge, call when the chance beats the pot odds, and
/// otherwise check if that is free or fold.
///
/// # Arguments
///
/// * `equity` - Estimated chance of winning the pot, 0 to 1.
/// * `options` - What the seat may do, from [`Betting::options`].
/// * `pot` - Chips already in the pot.
/// * `big_blind` - The base bet size, used to size raises.
///
/// # Returns
///
/// The action to take.
#[must_use]
pub fn advice(equity: f64, options: Options, pot: u32, big_blind: u32) -> Action {
    if equity > 0.65
        && let Some(raise) = raise(equity, options, pot, big_blind)
    {
        return raise;
    }
    call_or_fold(equity >= pot_odds(options, pot), options)
}

/// The share of the pot, call included, that a call costs: a call pays off when the chance
/// of winning is at least this.
fn pot_odds(options: Options, pot: u32) -> f64 {
    let to_call = f64::from(options.to_call);
    to_call / (f64::from(pot) + to_call).max(1.0)
}

/// A raise of about half the pot (at least the minimum), more with a stronger hand, or
/// `None` when raising is not allowed.
fn raise(equity: f64, options: Options, pot: u32, big_blind: u32) -> Option<Action> {
    options.min_raise_to.map(|min| {
        let wanted = f64::from(pot) * (0.4 + equity) + f64::from(big_blind);
        // The product is positive and far below u32::MAX for any real table.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let target = options.to_call + wanted as u32;
        Action::RaiseTo(target.clamp(min, options.max_raise_to))
    })
}

/// Check when nothing is owed; otherwise call if `call` says so, or fold.
const fn call_or_fold(call: bool, options: Options) -> Action {
    match (options.to_call, call) {
        (0, _) => Action::Check,
        (_, true) => Action::Call,
        (_, false) => Action::Fold,
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;

    /// Three seats with 100 chips; seat 1 posts 5 and seat 2 posts 10, and seat 0 acts first.
    fn blinds() -> Betting {
        let mut table = Betting::new(3, 100, 10);
        table.start_hand();
        table.force(1, 5, true);
        table.force(2, 10, true);
        table.start_round(0, true);
        table
    }

    #[test]
    fn blinds_set_the_bet_and_the_big_blind_gets_an_option() {
        let mut table = blinds();

        assert_eq!(table.current(), Some(0));
        assert_eq!(table.options().map(|options| options.to_call), Some(10));
        table.act(Action::Call).expect("call");
        table.act(Action::Call).expect("small blind completes");
        assert_eq!(table.current(), Some(2), "the big blind may still raise");
        table.act(Action::Fold).expect("the big blind folds");

        assert_eq!(table.pot(), 30, "the folded blind stays in the pot");
        assert_eq!(table.current(), None);
    }

    #[test]
    fn checking_needs_nothing_to_call() {
        let mut table = blinds();

        assert_eq!(table.act(Action::Check), Err(BetError::CannotCheck));
    }

    #[test]
    fn raises_have_a_minimum_and_reopen_the_betting() {
        let mut table = blinds();

        assert_eq!(
            table.act(Action::RaiseTo(15)),
            Err(BetError::RaiseTooSmall(20))
        );
        assert_eq!(
            table.act(Action::RaiseTo(500)),
            Err(BetError::RaiseTooLarge(100))
        );
        table.act(Action::RaiseTo(30)).expect("raise");
        table.act(Action::Call).expect("call");
        table.act(Action::RaiseTo(60)).expect("re-raise to 60");
        assert_eq!(table.current(), Some(0), "the first raiser acts again");
        table.act(Action::Call).expect("call");
        table.act(Action::Call).expect("call");

        assert_eq!(table.current(), None);
        assert_eq!(table.pot(), 180);
    }

    #[test]
    fn a_new_round_starts_with_no_bets() {
        let mut table = blinds();
        for _ in 0..3 {
            let action = if table.options().is_some_and(|options| options.to_call > 0) {
                Action::Call
            } else {
                Action::Check
            };
            table.act(action).expect("act");
        }

        table.start_round(1, false);

        assert_eq!(table.current(), Some(1));
        assert_eq!(table.options().map(|options| options.to_call), Some(0));
        assert_eq!(table.pot(), 30);
    }

    #[test]
    fn all_ins_make_side_pots() {
        let mut table = Betting::new(3, 0, 10);
        table.stacks = vec![50, 100, 100];
        table.start_hand();
        table.start_round(0, false);
        table.act(Action::RaiseTo(50)).expect("all in for 50");
        table.act(Action::RaiseTo(100)).expect("all in for 100");
        table.act(Action::Call).expect("call 100");

        assert!(table.betting_closed());
        let pots = table.pots();
        assert_eq!(
            pots,
            [
                Pot {
                    amount: 150,
                    eligible: vec![0, 1, 2]
                },
                Pot {
                    amount: 100,
                    eligible: vec![1, 2]
                },
            ]
        );

        // Seat 0 has the best hand, seat 2 the second best.
        let won = table.award(|seat| [3, 1, 2][seat], 0);
        assert_eq!(won, [150, 0, 100]);
        assert_eq!(table.stack(0), 150);
    }

    #[test]
    fn folded_chips_stay_in_the_pot_and_ties_split() {
        let mut table = blinds();
        table.act(Action::RaiseTo(25)).expect("raise");
        table.act(Action::Fold).expect("small blind folds");
        table.act(Action::Call).expect("call");

        assert_eq!(table.pot(), 55);
        let won = table.award(|_| 7, 2);
        // 55 splits 27 and 28; the odd chip goes to the first winner after the button.
        assert_eq!(won, [28, 0, 27]);
    }

    #[test]
    fn seats_without_chips_sit_out() {
        let mut table = Betting::new(3, 100, 10);
        table.stacks[1] = 0;
        table.start_hand();
        table.start_round(0, false);
        table.act(Action::Check).expect("check");

        assert!(table.has_folded(1));
        assert_eq!(table.current(), Some(2));
        assert_eq!(table.with_chips().collect::<Vec<_>>(), [0, 2]);
    }

    #[test]
    fn decisions_follow_the_odds() {
        let mut rng = StdRng::seed_from_u64(1);
        let facing = Options {
            to_call: 50,
            min_raise_to: Some(100),
            max_raise_to: 500,
        };
        let free = Options {
            to_call: 0,
            min_raise_to: Some(10),
            max_raise_to: 500,
        };

        let folds = (0..200)
            .filter(|_| decide(0.05, facing, 100, 10, &mut rng) == Action::Fold)
            .count();
        let raises = (0..200)
            .filter(|_| matches!(decide(0.9, facing, 100, 10, &mut rng), Action::RaiseTo(_)))
            .count();
        let never_folds_free =
            (0..200).all(|_| decide(0.01, free, 100, 10, &mut rng) != Action::Fold);

        assert!(folds > 150, "{folds} folds");
        assert!(raises > 120, "{raises} raises");
        assert!(never_folds_free);
    }

    #[test]
    fn settling_describes_the_winners() {
        let mut table = blinds();
        table.act(Action::Call).expect("call");
        table.act(Action::Fold).expect("fold");
        table.act(Action::Check).expect("check");
        let strong = evaluate_text([12, 12, 12, 0, 0]);
        let weak = evaluate_text([5, 5, 7, 9, 11]);

        let events = table.settle(&[Some(weak), None, Some(strong)], 0);

        assert_eq!(
            events,
            [Event::Won {
                seat: 2,
                amount: 25,
                hand: Some(HandCategory::FullHouse)
            }]
        );
        assert_eq!(table.next_with_chips(2), 0);
    }

    /// The value of five cards of the given rank indexes (0 = Two) in mixed suits.
    fn evaluate_text(ranks: [usize; 5]) -> HandValue {
        use crate::cards::{Card, Rank, Suit};
        let cards: Vec<Card> = ranks
            .iter()
            .enumerate()
            .map(|(position, &rank)| Card::new(Rank::ALL[(rank + 1) % 13], Suit::ALL[position % 4]))
            .collect();
        crate::poker::evaluate(&cards).expect("five cards")
    }

    #[test]
    fn unequal_bets_without_all_ins_make_one_pot() {
        let table = blinds();

        assert_eq!(
            table.pots(),
            [Pot {
                amount: 15,
                eligible: vec![0, 1, 2]
            }]
        );
    }

    #[test]
    fn advice_raises_strong_hands_calls_good_odds_and_folds_the_rest() {
        let facing = Options {
            to_call: 10,
            min_raise_to: Some(20),
            max_raise_to: 100,
        };
        let free = Options {
            to_call: 0,
            ..facing
        };

        assert!(matches!(
            advice(0.9, facing, 30, 10),
            Action::RaiseTo(20..=100)
        ));
        assert_eq!(
            advice(0.3, facing, 30, 10),
            Action::Call,
            "0.3 beats 10 / 40"
        );
        assert_eq!(advice(0.2, facing, 30, 10), Action::Fold);
        assert_eq!(advice(0.2, free, 30, 10), Action::Check);
    }
}
