//! Memory Match: find the pairs among face-down cards, alone or with two players.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};

/// Board side lengths on offer; every board has an even number of cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum BoardSize {
    /// 4x4: 8 pairs.
    #[default]
    Small,
    /// 6x6: 18 pairs.
    Medium,
    /// 8x8: 32 pairs.
    Large,
}

impl BoardSize {
    /// All sizes, smallest first.
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// Cards per side.
    #[must_use]
    pub const fn side(self) -> usize {
        match self {
            Self::Small => 4,
            Self::Medium => 6,
            Self::Large => 8,
        }
    }

    /// Display name, such as `4x4`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Small => "4x4",
            Self::Medium => "6x6",
            Self::Large => "8x8",
        }
    }
}

/// Number of different pictures; enough for the largest board.
pub const PICTURES: u8 = 32;

/// What a flip did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Flip {
    /// The card was already face up, or the game is over: nothing happened.
    Ignored,
    /// The first card of a turn is now face up.
    First,
    /// The second card matched the first; the pair stays face up.
    Match,
    /// The second card differs. Both stay visible until the next flip or
    /// [`MemoryMatch::hide_mismatch`].
    Mismatch,
}

/// A game of Memory Match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryMatch {
    size: BoardSize,
    /// Picture id (0 to `PICTURES - 1`) of each card, row by row.
    pictures: Vec<u8>,
    /// Who found each card's pair, if anyone yet.
    found_by: Vec<Option<u8>>,
    /// The face-up card waiting for its partner.
    first: Option<usize>,
    /// A mismatched pair still showing.
    mismatch: Option<(usize, usize)>,
    players: u8,
    current: u8,
    scores: [u32; 2],
    turns: u32,
}

impl MemoryMatch {
    /// Deal a new game.
    ///
    /// # Arguments
    ///
    /// * `size` - The board size.
    /// * `players` - 1 for solo play, 2 for two players taking turns (clamped to 1 to 2).
    /// * `seed` - The same seed always deals the same layout.
    #[must_use]
    pub fn new(size: BoardSize, players: u8, seed: u64) -> Self {
        let cards = size.side() * size.side();
        let mut pictures: Vec<u8> = (0..PICTURES)
            .take(cards / 2)
            .flat_map(|picture| [picture, picture])
            .collect();
        pictures.shuffle(&mut StdRng::seed_from_u64(seed));
        Self {
            size,
            pictures,
            found_by: vec![None; cards],
            first: None,
            mismatch: None,
            players: players.clamp(1, 2),
            current: 0,
            scores: [0; 2],
            turns: 0,
        }
    }

    /// The board size.
    #[must_use]
    pub fn size(&self) -> BoardSize {
        self.size
    }

    /// 1 or 2.
    #[must_use]
    pub fn players(&self) -> u8 {
        self.players
    }

    /// Whose turn it is: 0 or 1 (always 0 in solo play).
    #[must_use]
    pub fn current_player(&self) -> u8 {
        self.current
    }

    /// Pairs found by each player.
    #[must_use]
    pub fn scores(&self) -> [u32; 2] {
        self.scores
    }

    /// Turns taken: one per pair of cards turned over.
    #[must_use]
    pub fn turns(&self) -> u32 {
        self.turns
    }

    /// The picture on card `index`, if it is face up; `None` while face down.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the board.
    #[must_use]
    pub fn visible_picture(&self, index: usize) -> Option<u8> {
        let showing = self.found_by[index].is_some()
            || self.first == Some(index)
            || self
                .mismatch
                .is_some_and(|(first, second)| index == first || index == second);
        showing.then_some(self.pictures[index])
    }

    /// Who found card `index`'s pair, if it has been found.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the board.
    #[must_use]
    pub fn found_by(&self, index: usize) -> Option<u8> {
        self.found_by[index]
    }

    /// Whether a mismatched pair is still showing.
    #[must_use]
    pub fn has_mismatch(&self) -> bool {
        self.mismatch.is_some()
    }

    /// Whether every pair has been found.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.found_by.iter().all(Option::is_some)
    }

    /// Turn a showing mismatched pair face down again.
    pub fn hide_mismatch(&mut self) {
        self.mismatch = None;
    }

    /// Turn card `index` face up.
    ///
    /// # Panics
    ///
    /// Panics if `index` is outside the board.
    pub fn flip(&mut self, index: usize) -> Flip {
        self.hide_mismatch();
        if self.found_by[index].is_some() || self.first == Some(index) {
            return Flip::Ignored;
        }
        let Some(first) = self.first.take() else {
            self.first = Some(index);
            return Flip::First;
        };
        self.turns += 1;
        if self.pictures[first] == self.pictures[index] {
            self.found_by[first] = Some(self.current);
            self.found_by[index] = Some(self.current);
            self.scores[usize::from(self.current)] += 1;
            Flip::Match
        } else {
            self.mismatch = Some((first, index));
            self.current = (self.current + 1) % self.players;
            Flip::Mismatch
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Positions of the two cards showing `picture`.
    fn pair_of(game: &MemoryMatch, picture: u8) -> (usize, usize) {
        let mut positions = (0..game.pictures.len()).filter(|&i| game.pictures[i] == picture);
        (
            positions.next().expect("first card"),
            positions.next().expect("second card"),
        )
    }

    #[test]
    fn every_picture_appears_exactly_twice() {
        for size in BoardSize::ALL {
            let game = MemoryMatch::new(size, 1, 3);
            let mut counts = vec![0; usize::from(PICTURES)];
            for &picture in &game.pictures {
                counts[usize::from(picture)] += 1;
            }

            let pairs = size.side() * size.side() / 2;
            assert!(counts[..pairs].iter().all(|&count| count == 2));
            assert!(counts[pairs..].iter().all(|&count| count == 0));
        }
    }

    #[test]
    fn cards_start_face_down_and_deals_are_reproducible() {
        let game = MemoryMatch::new(BoardSize::Medium, 1, 8);

        assert!((0..36).all(|index| game.visible_picture(index).is_none()));
        assert_eq!(game, MemoryMatch::new(BoardSize::Medium, 1, 8));
    }

    #[test]
    fn matching_pair_stays_up_and_scores() {
        let mut game = MemoryMatch::new(BoardSize::Small, 2, 1);
        let (first, second) = pair_of(&game, 0);

        assert_eq!(game.flip(first), Flip::First);
        assert_eq!(game.flip(first), Flip::Ignored);
        assert_eq!(game.flip(second), Flip::Match);

        assert_eq!(game.visible_picture(second), Some(0));
        assert_eq!(game.scores(), [1, 0]);
        assert_eq!(game.current_player(), 0, "a match earns another turn");
        assert_eq!(game.flip(first), Flip::Ignored);
    }

    #[test]
    fn mismatch_shows_both_then_passes_the_turn() {
        let mut game = MemoryMatch::new(BoardSize::Small, 2, 1);
        let (a, _) = pair_of(&game, 0);
        let (b, _) = pair_of(&game, 1);

        game.flip(a);
        assert_eq!(game.flip(b), Flip::Mismatch);

        assert!(game.visible_picture(a).is_some() && game.visible_picture(b).is_some());
        assert_eq!(game.current_player(), 1);
        game.hide_mismatch();
        assert!(game.visible_picture(a).is_none());
        assert_eq!(game.turns(), 1);
    }

    #[test]
    fn next_flip_hides_a_showing_mismatch() {
        let mut game = MemoryMatch::new(BoardSize::Small, 1, 2);
        let (a, _) = pair_of(&game, 0);
        let (b, c) = pair_of(&game, 1);
        game.flip(a);
        game.flip(b);

        assert_eq!(game.flip(c), Flip::First);

        assert!(game.visible_picture(a).is_none());
        assert!(!game.has_mismatch());
        assert_eq!(game.current_player(), 0, "solo play keeps player 0");
    }

    #[test]
    fn finding_every_pair_ends_the_game() {
        let mut game = MemoryMatch::new(BoardSize::Small, 1, 5);
        for picture in 0..8 {
            let (first, second) = pair_of(&game, picture);
            game.flip(first);
            game.flip(second);
        }

        assert!(game.is_over());
        assert_eq!((game.turns(), game.scores()), (8, [8, 0]));
    }
}
