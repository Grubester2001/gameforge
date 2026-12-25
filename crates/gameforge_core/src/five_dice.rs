//! Five Dice: a scoring dice game for you and a computer opponent. Each turn you roll five
//! dice up to three times, keeping any between rolls, then score them in one of thirteen
//! categories. Every category is used once; the higher total after thirteen turns each wins.

use rand::rngs::StdRng;
use rand::{RngExt, SeedableRng};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Dice rolled each turn.
pub const DICE: usize = 5;

/// Rolls allowed in a turn.
pub const ROLLS_PER_TURN: u8 = 3;

/// Upper-section total that earns the bonus.
pub const BONUS_THRESHOLD: u32 = 63;

/// Points for reaching [`BONUS_THRESHOLD`] in the upper section.
pub const UPPER_BONUS: u32 = 35;

/// Players: you (0) and the computer (1).
pub const PLAYERS: usize = 2;

/// Five dice, each showing 1 to 6.
pub type Dice = [u8; DICE];

/// A row of the scorecard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[allow(missing_docs)] // Each variant is named after its row; `Category::name` has the title.
pub enum Category {
    Ones,
    Twos,
    Threes,
    Fours,
    Fives,
    Sixes,
    ThreeOfAKind,
    FourOfAKind,
    FullHouse,
    SmallStraight,
    LargeStraight,
    FiveOfAKind,
    Chance,
}

impl Category {
    /// Every row, top to bottom. A category's index here is its place on the scorecard.
    pub const ALL: [Self; 13] = [
        Self::Ones,
        Self::Twos,
        Self::Threes,
        Self::Fours,
        Self::Fives,
        Self::Sixes,
        Self::ThreeOfAKind,
        Self::FourOfAKind,
        Self::FullHouse,
        Self::SmallStraight,
        Self::LargeStraight,
        Self::FiveOfAKind,
        Self::Chance,
    ];

    /// Display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Ones => "Ones",
            Self::Twos => "Twos",
            Self::Threes => "Threes",
            Self::Fours => "Fours",
            Self::Fives => "Fives",
            Self::Sixes => "Sixes",
            Self::ThreeOfAKind => "Three of a kind",
            Self::FourOfAKind => "Four of a kind",
            Self::FullHouse => "Full house",
            Self::SmallStraight => "Small straight",
            Self::LargeStraight => "Large straight",
            Self::FiveOfAKind => "Five of a kind",
            Self::Chance => "Chance",
        }
    }

    /// Whether the row is in the upper section (Ones to Sixes), which earns the bonus.
    #[must_use]
    pub const fn is_upper(self) -> bool {
        (self as usize) < 6
    }

    /// The row's place on the scorecard.
    const fn index(self) -> usize {
        self as usize
    }

    /// What `dice` would score in this row.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::five_dice::Category;
    ///
    /// assert_eq!(Category::Fives.score(&[5, 5, 2, 5, 1]), 15);
    /// assert_eq!(Category::FullHouse.score(&[3, 3, 6, 6, 6]), 25);
    /// assert_eq!(Category::LargeStraight.score(&[1, 2, 3, 4, 6]), 0);
    /// ```
    #[must_use]
    pub fn score(self, dice: &Dice) -> u32 {
        let counts = counts(*dice);
        let sum = dice.iter().map(|&die| u32::from(die)).sum();
        let most = counts.iter().copied().max().unwrap_or(0);
        // A bitmask of the faces showing: bit 1 for a one, up to bit 6 for a six.
        let faces = dice.iter().fold(0u8, |mask, &die| mask | 1 << die);
        // A straight starts on face 1, 2 or 3; bit 7 is never set, so a large straight
        // shifted to start on 3 simply never matches.
        let has_run = |run: u8| (1..=3).any(|start| faces & (run << start) == run << start);
        match self {
            Self::Ones | Self::Twos | Self::Threes | Self::Fours | Self::Fives | Self::Sixes => {
                // `index` is 0 for Ones, so the face is index + 1.
                let face = self.index() + 1;
                u32::from(counts[face]) * u32::try_from(face).unwrap_or(0)
            }
            Self::ThreeOfAKind if most >= 3 => sum,
            Self::FourOfAKind if most >= 4 => sum,
            Self::FullHouse if counts.contains(&3) && counts.contains(&2) => 25,
            Self::SmallStraight if has_run(0b1111) => 30,
            Self::LargeStraight if has_run(0b1_1111) => 40,
            Self::FiveOfAKind if most == 5 => 50,
            Self::Chance => sum,
            Self::ThreeOfAKind
            | Self::FourOfAKind
            | Self::FullHouse
            | Self::SmallStraight
            | Self::LargeStraight
            | Self::FiveOfAKind => 0,
        }
    }
}

/// How many dice show each face: index 1 for ones up to index 6 for sixes (index 0 unused).
fn counts(dice: Dice) -> [u8; 7] {
    let mut counts = [0; 7];
    for die in dice {
        counts[usize::from(die)] += 1;
    }
    counts
}

/// One player's scorecard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scorecard {
    scores: [Option<u32>; 13],
}

impl Scorecard {
    /// The score written in `category`, or `None` while it is open.
    #[must_use]
    pub const fn get(&self, category: Category) -> Option<u32> {
        self.scores[category.index()]
    }

    /// The upper-section total, without the bonus.
    #[must_use]
    pub fn upper(&self) -> u32 {
        self.scores[..6].iter().flatten().sum()
    }

    /// The upper-section bonus: [`UPPER_BONUS`] once the upper total reaches
    /// [`BONUS_THRESHOLD`], otherwise 0.
    #[must_use]
    pub fn bonus(&self) -> u32 {
        if self.upper() >= BONUS_THRESHOLD {
            UPPER_BONUS
        } else {
            0
        }
    }

    /// Every score plus the bonus.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.scores.iter().flatten().sum::<u32>() + self.bonus()
    }

    /// Whether every category is used.
    #[must_use]
    pub fn is_full(&self) -> bool {
        self.scores.iter().all(Option::is_some)
    }
}

/// Why an action was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlayError {
    /// All three rolls of the turn are used.
    #[error("no rolls left this turn")]
    NoRollsLeft,
    /// The dice must be rolled before they are held or scored.
    #[error("roll the dice first")]
    NotRolled,
    /// The category already has a score.
    #[error("that category is already used")]
    Taken,
    /// Every category of both players is used.
    #[error("the game is over")]
    GameOver,
}

/// A suggested next step, from [`FiveDice::hint`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hint {
    /// Roll the dice.
    Roll,
    /// Keep these dice (and no others), then roll again.
    Keep([bool; DICE]),
    /// Score the dice in this category.
    Score(Category),
}

/// A game of Five Dice.
#[derive(Debug, Serialize, Deserialize)]
pub struct FiveDice {
    cards: [Scorecard; PLAYERS],
    to_move: usize,
    dice: Dice,
    held: [bool; DICE],
    rolls_left: u8,
    #[serde(skip, default = "crate::fresh_rng")]
    rng: StdRng,
}

impl FiveDice {
    /// A new game whose rolls come from `seed`; you move first.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            cards: [Scorecard::default(); PLAYERS],
            to_move: 0,
            dice: [1; DICE],
            held: [false; DICE],
            rolls_left: ROLLS_PER_TURN,
            rng: StdRng::seed_from_u64(seed),
        }
    }

    /// Roll every die not held.
    ///
    /// # Errors
    ///
    /// [`PlayError::GameOver`] after the last turn, or [`PlayError::NoRollsLeft`] after the
    /// third roll of a turn.
    pub fn roll(&mut self) -> Result<(), PlayError> {
        if self.is_over() {
            return Err(PlayError::GameOver);
        }
        if self.rolls_left == 0 {
            return Err(PlayError::NoRollsLeft);
        }
        for (die, &held) in self.dice.iter_mut().zip(&self.held) {
            if !held {
                *die = self.rng.random_range(1..=6);
            }
        }
        self.rolls_left -= 1;
        Ok(())
    }

    /// Keep die `index` (0 to 4) through the next roll, or release it.
    ///
    /// # Errors
    ///
    /// [`PlayError::NotRolled`] before the turn's first roll, or [`PlayError::NoRollsLeft`]
    /// when no roll remains for holding to matter.
    pub fn toggle_hold(&mut self, index: usize) -> Result<(), PlayError> {
        self.check_rolled()?;
        if self.rolls_left == 0 {
            return Err(PlayError::NoRollsLeft);
        }
        if let Some(held) = self.held.get_mut(index) {
            *held = !*held;
        }
        Ok(())
    }

    /// Score the dice in `category` for the player to move, ending the turn.
    ///
    /// # Returns
    ///
    /// The points written.
    ///
    /// # Errors
    ///
    /// [`PlayError::GameOver`], [`PlayError::NotRolled`] before the turn's first roll, or
    /// [`PlayError::Taken`] for a used category.
    pub fn choose(&mut self, category: Category) -> Result<u32, PlayError> {
        self.check_rolled()?;
        let slot = &mut self.cards[self.to_move].scores[category.index()];
        if slot.is_some() {
            return Err(PlayError::Taken);
        }
        let points = category.score(&self.dice);
        *slot = Some(points);
        self.to_move = (self.to_move + 1) % PLAYERS;
        self.held = [false; DICE];
        self.rolls_left = ROLLS_PER_TURN;
        Ok(points)
    }

    fn check_rolled(&self) -> Result<(), PlayError> {
        if self.is_over() {
            Err(PlayError::GameOver)
        } else if self.rolls_left == ROLLS_PER_TURN {
            Err(PlayError::NotRolled)
        } else {
            Ok(())
        }
    }

    /// The dice as they lie.
    #[must_use]
    pub const fn dice(&self) -> Dice {
        self.dice
    }

    /// Which dice are held.
    #[must_use]
    pub const fn held(&self) -> [bool; DICE] {
        self.held
    }

    /// Rolls left this turn.
    #[must_use]
    pub const fn rolls_left(&self) -> u8 {
        self.rolls_left
    }

    /// Whether the dice have been rolled this turn.
    #[must_use]
    pub const fn has_rolled(&self) -> bool {
        self.rolls_left < ROLLS_PER_TURN
    }

    /// The player to move: 0 for you, 1 for the computer.
    #[must_use]
    pub const fn to_move(&self) -> usize {
        self.to_move
    }

    /// Player `player`'s scorecard.
    #[must_use]
    pub const fn card(&self, player: usize) -> &Scorecard {
        &self.cards[player % PLAYERS]
    }

    /// Whether every category of both players is used.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.cards.iter().all(Scorecard::is_full)
    }

    /// What the player to move might do next, judged as the computer plays, or `None` once
    /// the game is over: roll first; then keep the dice worth keeping and roll again; and
    /// score once no rolls are left or every die is worth keeping.
    #[must_use]
    pub fn hint(&self) -> Option<Hint> {
        if self.is_over() {
            return None;
        }
        if !self.has_rolled() {
            return Some(Hint::Roll);
        }
        let keep = self.computer_holds();
        Some(if self.rolls_left == 0 || keep.iter().all(|&kept| kept) {
            Hint::Score(self.computer_category())
        } else {
            Hint::Keep(keep)
        })
    }

    /// Which dice the computer keeps for its next roll: a straight in progress, two pairs
    /// toward a full house, or else every die of its most common face.
    #[must_use]
    pub fn computer_holds(&self) -> [bool; DICE] {
        let card = self.card(self.to_move);
        let open = |category| card.get(category).is_none();
        let counts = counts(self.dice);
        // The longest run of consecutive faces showing.
        let (run_start, run_length) = (1..=6usize)
            .map(|start| {
                let length = (start..=6).take_while(|&face| counts[face] > 0).count();
                (start, length)
            })
            .max_by_key(|&(_, length)| length)
            .unwrap_or((1, 0));
        let wants_straight = open(Category::LargeStraight) || open(Category::SmallStraight);
        if wants_straight && run_length >= 4 {
            let mut kept = [false; 7];
            return self.dice.map(|die| {
                let face = usize::from(die);
                let in_run = (run_start..run_start + run_length).contains(&face);
                // Keep one die of each face in the run.
                let keep = in_run && !kept[face];
                kept[face] |= keep;
                keep
            });
        }
        let pairs = counts.into_iter().filter(|&count| count == 2).count();
        if open(Category::FullHouse) && pairs == 2 {
            return self.dice.map(|die| counts[usize::from(die)] == 2);
        }
        // The most common face, the higher one on a tie; a single die is not worth keeping.
        let (face, count) = (1..=6usize)
            .map(|face| (face, counts[face]))
            .max_by_key(|&(face, count)| (count, face))
            .unwrap_or((1, 0));
        self.dice.map(|die| count >= 2 && usize::from(die) == face)
    }

    /// The open category where the computer scores its dice: the one beating its usual
    /// score by the most, so poor rolls go where little is lost.
    #[must_use]
    pub fn computer_category(&self) -> Category {
        // Rough usual scores, so a row is used when it pays better than normal.
        const PAR: [u32; 13] = [2, 5, 8, 11, 14, 17, 15, 8, 15, 18, 15, 10, 22];
        let card = self.card(self.to_move);
        Category::ALL
            .into_iter()
            .filter(|&category| card.get(category).is_none())
            .max_by_key(|&category| {
                i64::from(category.score(&self.dice)) - i64::from(PAR[category.index()])
            })
            .unwrap_or(Category::Chance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_rolls_then_keeps_then_scores() {
        let mut game = FiveDice::new(4);
        assert_eq!(game.hint(), Some(Hint::Roll));

        game.roll().expect("the first roll");
        assert!(matches!(game.hint(), Some(Hint::Keep(_) | Hint::Score(_))));
        while game.rolls_left() > 0 {
            game.roll().expect("rolls are left");
        }
        let Some(Hint::Score(category)) = game.hint() else {
            panic!("with no rolls left the hint scores");
        };
        assert!(game.card(0).get(category).is_none(), "an open row");
    }

    #[test]
    fn categories_score_their_patterns_and_zero_otherwise() {
        let full_house = [2, 2, 5, 5, 5];
        let straight = [3, 4, 5, 6, 1];
        let five = [4; DICE];

        assert_eq!(Category::Twos.score(&full_house), 4);
        assert_eq!(Category::ThreeOfAKind.score(&full_house), 19);
        assert_eq!(Category::FourOfAKind.score(&full_house), 0);
        assert_eq!(Category::FullHouse.score(&full_house), 25);
        assert_eq!(Category::FullHouse.score(&five), 0);
        assert_eq!(Category::SmallStraight.score(&straight), 30);
        assert_eq!(Category::LargeStraight.score(&straight), 0);
        assert_eq!(Category::LargeStraight.score(&[2, 3, 4, 5, 6]), 40);
        assert_eq!(Category::FiveOfAKind.score(&five), 50);
        assert_eq!(Category::FourOfAKind.score(&five), 20);
        assert_eq!(Category::Chance.score(&straight), 19);
    }

    #[test]
    fn the_upper_bonus_needs_sixty_three() {
        let mut card = Scorecard::default();
        for (category, score) in Category::ALL[..6].iter().zip([3, 6, 9, 12, 15, 18]) {
            card.scores[category.index()] = Some(score);
        }

        assert_eq!((card.upper(), card.bonus(), card.total()), (63, 35, 98));
        card.scores[0] = Some(2);
        assert_eq!(card.bonus(), 0);
    }

    #[test]
    fn a_turn_rolls_at_most_three_times_and_scoring_passes_the_dice() {
        let mut game = FiveDice::new(3);
        assert_eq!(game.toggle_hold(0), Err(PlayError::NotRolled));
        assert_eq!(game.choose(Category::Chance), Err(PlayError::NotRolled));

        game.roll().expect("first roll");
        game.toggle_hold(0).expect("hold");
        let kept = game.dice()[0];
        game.roll().expect("second roll");
        game.roll().expect("third roll");
        assert_eq!(game.roll(), Err(PlayError::NoRollsLeft));
        assert_eq!(game.dice()[0], kept);
        let points = game.choose(Category::Chance).expect("score");

        assert_eq!(game.card(0).get(Category::Chance), Some(points));
        assert_eq!((game.to_move(), game.rolls_left()), (1, ROLLS_PER_TURN));
        assert_eq!(game.held(), [false; DICE]);
        game.roll().expect("computer roll");
        game.choose(Category::Chance).expect("computer's own card");
        game.roll().expect("your roll");
        assert_eq!(game.choose(Category::Chance), Err(PlayError::Taken));
    }

    #[test]
    fn the_computer_holds_runs_pairs_and_its_best_face() {
        let mut game = FiveDice::new(1);

        game.dice = [2, 3, 4, 5, 5];
        assert_eq!(game.computer_holds(), [true, true, true, true, false]);
        game.dice = [6, 2, 6, 2, 1];
        assert_eq!(game.computer_holds(), [true, true, true, true, false]);
        game.cards[0].scores[Category::FullHouse.index()] = Some(25);
        assert_eq!(game.computer_holds(), [true, false, true, false, false]);
        game.dice = [1, 3, 5, 6, 2];
        assert_eq!(game.computer_holds(), [false; DICE]);
    }

    #[test]
    fn a_game_played_by_the_computer_strategy_fills_both_cards() {
        let mut game = FiveDice::new(9);

        while !game.is_over() {
            game.roll().expect("roll");
            while game.rolls_left() > 0 {
                let holds = game.computer_holds();
                for (index, hold) in holds.into_iter().enumerate() {
                    if hold != game.held()[index] {
                        game.toggle_hold(index).expect("hold");
                    }
                }
                game.roll().expect("reroll");
            }
            game.choose(game.computer_category())
                .expect("open category");
        }

        assert!(game.card(0).is_full() && game.card(1).is_full());
        assert!(game.card(0).total() > 50 && game.card(1).total() > 50);
        assert_eq!(game.roll(), Err(PlayError::GameOver));
    }
}
