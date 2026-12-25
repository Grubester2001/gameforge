//! Connect Four on bitboards, with an evaluation for the alpha-beta search.
//!
//! Each player's discs are one `u64`. Column `c` uses bits `7c` to `7c + 5` (bottom row
//! first); bit `7c + 6` stays empty as a guard, so shifting a board never carries a disc
//! from the top of one column into the next. Four in a row is then four shifts and ANDs.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ai::{Difficulty, SearchGame, WIN_SCORE};

/// Columns on the board.
pub const COLUMNS: usize = 7;
/// Rows on the board.
pub const ROWS: usize = 6;
/// Bits per column: the rows plus the guard bit.
const STRIDE: usize = ROWS + 1;
/// Columns from the center outward: searching these first prunes far more.
const SEARCH_ORDER: [usize; COLUMNS] = [3, 2, 4, 1, 5, 0, 6];
/// Bit shifts for the four line directions: up, right, and the two diagonals.
const DIRECTIONS: [usize; 4] = [1, STRIDE, STRIDE - 1, STRIDE + 1];

/// Bit of the square at `column`, `row` (row 0 at the bottom).
const fn bit(column: usize, row: usize) -> u64 {
    1 << (column * STRIDE + row)
}

/// The four squares from `column`, `row` stepping `columns_step` right and one row up
/// (`rising`) or down per step; `columns_step` 0 with `rising` makes a vertical line.
const fn line(column: usize, row: usize, columns_step: usize, rising: Option<bool>) -> u64 {
    let mut mask = 0;
    let mut step = 0;
    while step < 4 {
        let r = match rising {
            Some(true) => row + step,
            Some(false) => row - step,
            None => row,
        };
        mask |= bit(column + step * columns_step, r);
        step += 1;
    }
    mask
}

/// Every line of four squares on the board as a bitmask: 69 in all.
const WINDOWS: [u64; 69] = {
    let mut windows = [0u64; 69];
    let mut count = 0;
    let mut column = 0;
    while column < COLUMNS {
        let mut row = 0;
        while row < ROWS {
            let fits_right = column + 3 < COLUMNS;
            if fits_right {
                windows[count] = line(column, row, 1, None);
                count += 1;
            }
            if row + 3 < ROWS {
                windows[count] = line(column, row, 0, Some(true));
                count += 1;
                if fits_right {
                    windows[count] = line(column, row, 1, Some(true));
                    count += 1;
                }
            }
            if fits_right && row >= 3 {
                windows[count] = line(column, row, 1, Some(false));
                count += 1;
            }
            row += 1;
        }
        column += 1;
    }
    windows
};

/// Whether `board` holds four in a row in any direction.
fn has_four(board: u64) -> bool {
    DIRECTIONS.iter().any(|&shift| {
        let pairs = board & (board >> shift);
        pairs & (pairs >> (2 * shift)) != 0
    })
}

/// Why a drop was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DropError {
    /// The column number is 7 or more.
    #[error("column {0} does not exist")]
    NoSuchColumn(usize),
    /// The column has no empty space left.
    #[error("column {0} is full")]
    ColumnFull(usize),
    /// Someone has already won, or the board is full.
    #[error("the game is over")]
    GameOver,
}

/// A Connect Four position. Player 0 moves first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ConnectFour {
    discs: [u64; 2],
    heights: [u8; COLUMNS],
    moves: u8,
}

impl ConnectFour {
    /// An empty board.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The player (0 or 1) whose turn it is.
    #[must_use]
    pub fn to_move(&self) -> u8 {
        self.moves % 2
    }

    /// The owner of the disc at `column`, `row` (row 0 at the bottom), if any.
    #[must_use]
    pub fn disc(&self, column: usize, row: usize) -> Option<u8> {
        if column >= COLUMNS || row >= ROWS {
            return None;
        }
        let mask = bit(column, row);
        (0..2).find(|&player| self.discs[usize::from(player)] & mask != 0)
    }

    /// The player who has four in a row, if any.
    #[must_use]
    pub fn winner(&self) -> Option<u8> {
        (0..2).find(|&player| has_four(self.discs[usize::from(player)]))
    }

    /// Whether the game has ended in a win or a full board.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.winner().is_some() || usize::from(self.moves) == COLUMNS * ROWS
    }

    /// The four squares of the winning line, as `(column, row)`, if someone has won.
    #[must_use]
    pub fn winning_line(&self) -> Option<[(usize, usize); 4]> {
        let board = self.discs[usize::from(self.winner()?)];
        WINDOWS
            .iter()
            .find(|&&window| board & window == window)
            .and_then(|&window| {
                let squares: Vec<(usize, usize)> = (0..COLUMNS * STRIDE)
                    .filter(|&index| window & (1 << index) != 0)
                    .map(|index| (index / STRIDE, index % STRIDE))
                    .collect();
                squares.try_into().ok()
            })
    }

    /// Drop a disc for the player to move into `column`.
    ///
    /// # Returns
    ///
    /// The row (0 at the bottom) where the disc came to rest.
    ///
    /// # Errors
    ///
    /// [`DropError`] if the game is over, the column does not exist or it is full.
    pub fn drop_disc(&mut self, column: usize) -> Result<usize, DropError> {
        if self.is_over() {
            return Err(DropError::GameOver);
        }
        let row = usize::from(
            *self
                .heights
                .get(column)
                .ok_or(DropError::NoSuchColumn(column))?,
        );
        if row == ROWS {
            return Err(DropError::ColumnFull(column));
        }
        self.discs[usize::from(self.to_move())] |= bit(column, row);
        self.heights[column] += 1;
        self.moves += 1;
        Ok(row)
    }
}

impl SearchGame for ConnectFour {
    type Move = usize;

    /// Search depth and random-move chance for a computer at `difficulty`.
    fn ai_settings(difficulty: Difficulty) -> (u32, f64) {
        match difficulty {
            Difficulty::Easy => (2, 0.25),
            Difficulty::Medium => (6, 0.05),
            // Depth 12 took up to 1.4 s on a fast desktop; 11 stays near 0.5 s.
            Difficulty::Hard => (11, 0.0),
        }
    }

    fn legal_moves(&self) -> Vec<usize> {
        if self.is_over() {
            return Vec::new();
        }
        SEARCH_ORDER
            .into_iter()
            .filter(|&column| usize::from(self.heights[column]) < ROWS)
            .collect()
    }

    fn play(&self, column: usize) -> Self {
        let mut next = *self;
        // The search only plays legal moves.
        let _ = next.drop_disc(column);
        next
    }

    fn side_to_move(&self) -> u8 {
        self.to_move()
    }

    fn terminal_score(&self) -> Option<i32> {
        // A win always belongs to the player who just moved: a loss for the side to move.
        if has_four(self.discs[usize::from(1 - self.to_move())]) {
            Some(-WIN_SCORE)
        } else if usize::from(self.moves) == COLUMNS * ROWS {
            Some(0)
        } else {
            None
        }
    }

    /// Open lines: a line of four holding only one player's discs counts for that
    /// player, more the fuller it is. Center-column discs earn a small bonus.
    fn evaluate(&self) -> i32 {
        const LINE_WEIGHTS: [i32; 4] = [0, 1, 4, 16];
        let center = (0..ROWS).fold(0, |mask, row| mask | bit(3, row));
        let score_for = |own: u64, other: u64| -> i32 {
            let lines: i32 = WINDOWS
                .iter()
                .filter(|&&window| window & other == 0)
                .map(|&window| LINE_WEIGHTS[(window & own).count_ones().min(3) as usize])
                .sum();
            lines + 3 * i32::try_from((own & center).count_ones()).unwrap_or(0)
        };
        let me = usize::from(self.to_move());
        score_for(self.discs[me], self.discs[1 - me])
            - score_for(self.discs[1 - me], self.discs[me])
    }
}

#[cfg(test)]
mod tests {
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    use super::*;
    use crate::ai::best_move;

    fn play(columns: &[usize]) -> ConnectFour {
        let mut game = ConnectFour::new();
        for &column in columns {
            game.drop_disc(column).expect("legal drop");
        }
        game
    }

    #[test]
    fn there_are_69_distinct_lines() {
        let mut windows = WINDOWS.to_vec();
        windows.sort_unstable();
        windows.dedup();

        assert_eq!(windows.len(), 69);
        assert!(windows.iter().all(|window| window.count_ones() == 4));
    }

    #[test]
    fn discs_stack_and_full_columns_refuse() {
        let mut game = play(&[3, 3, 3, 3, 3]);

        assert_eq!(game.disc(3, 0), Some(0));
        assert_eq!(game.disc(3, 1), Some(1));
        assert_eq!(game.drop_disc(3), Ok(5));
        assert_eq!(game.drop_disc(3), Err(DropError::ColumnFull(3)));
        assert_eq!(game.drop_disc(7), Err(DropError::NoSuchColumn(7)));
    }

    #[test]
    fn four_in_a_row_wins_in_every_direction() {
        let vertical = play(&[0, 1, 0, 1, 0, 1, 0]);
        let horizontal = play(&[0, 0, 1, 1, 2, 2, 3]);
        let rising = play(&[0, 1, 1, 2, 2, 3, 2, 3, 3, 6, 3]);
        let falling = play(&[3, 2, 2, 1, 1, 0, 1, 0, 0, 6, 0]);

        for game in [vertical, horizontal, rising, falling] {
            assert_eq!(game.winner(), Some(0), "{game:?}");
            assert!(game.winning_line().is_some());
        }
        assert_eq!(
            vertical.winning_line(),
            Some([(0, 0), (0, 1), (0, 2), (0, 3)])
        );
        assert_eq!(vertical.drop_disc_copy(1), Err(DropError::GameOver));
    }

    #[test]
    fn lines_do_not_wrap_between_columns() {
        // The top of column 0 and the bottom of column 1 would be four consecutive bits
        // without the guard bit between columns.
        let wrapped = bit(0, 4) | bit(0, 5) | bit(1, 0) | bit(1, 1);
        let vertical = bit(1, 0) | bit(1, 1) | bit(1, 2) | bit(1, 3);

        assert!(!has_four(wrapped));
        assert!(has_four(vertical));
    }

    #[test]
    fn computer_takes_a_win_and_blocks_a_loss() {
        let mut rng = StdRng::seed_from_u64(1);
        // Shallow enough to stay quick in unoptimized test builds.
        let (depth, chance) = (4, 0.0);
        // Player 0 has three in column 0 and is to move: it wins there.
        let win = play(&[0, 1, 0, 1, 0, 1]);
        assert_eq!(best_move(&win, depth, chance, &mut rng), Some(0));
        // Player 1 must block column 0.
        let block = play(&[0, 1, 0, 1, 0]);
        assert_eq!(best_move(&block, depth, chance, &mut rng), Some(0));
    }

    #[test]
    fn evaluation_is_symmetric() {
        let game = play(&[3, 2, 3]);
        let mirrored = play(&[3, 4, 3]);

        assert_eq!(game.evaluate(), mirrored.evaluate());
        assert_eq!(ConnectFour::new().evaluate(), 0);
    }

    impl ConnectFour {
        fn drop_disc_copy(mut self, column: usize) -> Result<usize, DropError> {
            self.drop_disc(column)
        }
    }
}
