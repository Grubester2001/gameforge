//! Minesweeper rules: mine placement, revealing, flood fill, flags, chording and win/loss.

use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Board size and mine count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardConfig {
    width: usize,
    height: usize,
    mines: usize,
}

impl BoardConfig {
    /// Beginner: 9x9 with 10 mines.
    pub const BEGINNER: Self = Self {
        width: 9,
        height: 9,
        mines: 10,
    };
    /// Intermediate: 16x16 with 40 mines.
    pub const INTERMEDIATE: Self = Self {
        width: 16,
        height: 16,
        mines: 40,
    };
    /// Expert: 30x16 with 99 mines.
    pub const EXPERT: Self = Self {
        width: 30,
        height: 16,
        mines: 99,
    };

    /// A custom board.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] if a side is outside 5 to 50 cells, or if the mines would not
    /// leave room for the safe 3x3 opening (at least 9 free cells).
    pub const fn new(width: usize, height: usize, mines: usize) -> Result<Self, ConfigError> {
        if width < 5 || height < 5 || width > 50 || height > 50 {
            return Err(ConfigError::BadSize);
        }
        if mines == 0 || mines + 9 > width * height {
            return Err(ConfigError::BadMineCount);
        }
        Ok(Self {
            width,
            height,
            mines,
        })
    }

    /// Columns.
    #[must_use]
    pub const fn width(self) -> usize {
        self.width
    }

    /// Rows.
    #[must_use]
    pub const fn height(self) -> usize {
        self.height
    }

    /// Number of mines.
    #[must_use]
    pub const fn mines(self) -> usize {
        self.mines
    }
}

/// Why a custom board was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ConfigError {
    /// Width and height must each be 5 to 50.
    #[error("width and height must each be between 5 and 50")]
    BadSize,
    /// At least one mine, and at least 9 cells left free.
    #[error("the mine count must be at least 1 and leave 9 cells free")]
    BadMineCount,
}

/// What the player sees in a cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cell {
    /// Not revealed yet.
    Hidden,
    /// Marked by the player as a mine.
    Flagged,
    /// Revealed and safe, with this many neighboring mines (0 to 8).
    Revealed(u8),
    /// A mine, shown when the game is lost.
    Mine,
    /// The mine the player revealed, ending the game.
    Exploded,
    /// A flag on a cell that had no mine, shown when the game is lost.
    WrongFlag,
}

/// Where the game stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// No cell revealed yet; mines are placed on the first reveal.
    Ready,
    /// Play in progress.
    Playing,
    /// Every safe cell is revealed.
    Won,
    /// A mine was revealed.
    Lost,
}

/// A game of Minesweeper.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Minesweeper {
    config: BoardConfig,
    seed: u64,
    mines: Vec<bool>,
    adjacent: Vec<u8>,
    revealed: Vec<bool>,
    flagged: Vec<bool>,
    exploded: Option<usize>,
    safe_left: usize,
    flags: usize,
    status: Status,
}

impl Minesweeper {
    /// Start a game. Mines are placed on the first reveal so it is always safe.
    ///
    /// # Arguments
    ///
    /// * `config` - Board size and mine count.
    /// * `seed` - Selects the mine layout, together with the first cell revealed.
    #[must_use]
    pub fn new(config: BoardConfig, seed: u64) -> Self {
        let cells = config.width * config.height;
        Self {
            config,
            seed,
            mines: vec![false; cells],
            adjacent: vec![0; cells],
            revealed: vec![false; cells],
            flagged: vec![false; cells],
            exploded: None,
            safe_left: cells - config.mines,
            flags: 0,
            status: Status::Ready,
        }
    }

    /// The board configuration.
    #[must_use]
    pub const fn config(&self) -> BoardConfig {
        self.config
    }

    /// Where the game stands.
    #[must_use]
    pub const fn status(&self) -> Status {
        self.status
    }

    /// Safe cells still hidden; the game is won when none are left.
    #[must_use]
    pub const fn safe_left(&self) -> usize {
        self.safe_left
    }

    /// Mines minus flags placed; negative when the player has over-flagged.
    #[must_use]
    pub fn mines_left(&self) -> i64 {
        // Board sizes are at most 50x50, so both counts fit easily in an i64.
        i64::try_from(self.config.mines).unwrap_or(i64::MAX)
            - i64::try_from(self.flags).unwrap_or(i64::MAX)
    }

    /// What the player sees at column `x`, row `y`.
    ///
    /// # Panics
    ///
    /// Panics if `(x, y)` is outside the board.
    #[must_use]
    pub fn cell(&self, x: usize, y: usize) -> Cell {
        let index = self.index(x, y);
        let finished_lost = self.status == Status::Lost;
        match (self.revealed[index], self.flagged[index], self.mines[index]) {
            (true, _, _) => Cell::Revealed(self.adjacent[index]),
            _ if self.exploded == Some(index) => Cell::Exploded,
            (false, true, false) if finished_lost => Cell::WrongFlag,
            (false, true, _) => Cell::Flagged,
            (false, false, true) if finished_lost => Cell::Mine,
            (false, false, _) => Cell::Hidden,
        }
    }

    /// Reveal a cell. Revealing a 0 opens all its neighbors, spreading across the empty area.
    ///
    /// Flagged cells, revealed cells and finished games are left alone.
    pub fn reveal(&mut self, x: usize, y: usize) {
        if !self.in_bounds(x, y) || matches!(self.status, Status::Won | Status::Lost) {
            return;
        }
        let start = self.index(x, y);
        if self.flagged[start] || self.revealed[start] {
            return;
        }
        if self.status == Status::Ready {
            self.place_mines(start);
            self.status = Status::Playing;
        }
        if self.mines[start] {
            self.exploded = Some(start);
            self.status = Status::Lost;
            return;
        }
        self.flood_reveal(start);
        if self.safe_left == 0 {
            self.status = Status::Won;
            // Flag every mine so the finished board reads clearly.
            self.flagged.clone_from(&self.mines);
            self.flags = self.config.mines;
        }
    }

    /// Flag or unflag a hidden cell.
    pub fn toggle_flag(&mut self, x: usize, y: usize) {
        if !self.in_bounds(x, y) || matches!(self.status, Status::Won | Status::Lost) {
            return;
        }
        let index = self.index(x, y);
        if self.revealed[index] {
            return;
        }
        self.flagged[index] = !self.flagged[index];
        if self.flagged[index] {
            self.flags += 1;
        } else {
            self.flags -= 1;
        }
    }

    /// Chord: on a revealed number whose neighboring flags match it, reveal every other
    /// hidden neighbor at once.
    pub fn chord(&mut self, x: usize, y: usize) {
        if !self.in_bounds(x, y) || self.status != Status::Playing {
            return;
        }
        let index = self.index(x, y);
        if !self.revealed[index] {
            return;
        }
        let flags = self
            .neighbors(index)
            .filter(|&neighbor| self.flagged[neighbor])
            .count();
        if flags != usize::from(self.adjacent[index]) {
            return;
        }
        let to_reveal: Vec<usize> = self.neighbors(index).collect();
        for neighbor in to_reveal {
            let (nx, ny) = (neighbor % self.config.width, neighbor / self.config.width);
            self.reveal(nx, ny);
        }
    }

    /// A hidden cell that is sure to be safe from what the player can see, as `(x, y)`,
    /// or `None` when the numbers settle no cell (a guess is needed) or the game is over.
    /// Before the first reveal any cell is safe, and the centre is suggested.
    ///
    /// Deduces from the numbers alone, never from the hidden mines: a number whose mines
    /// are all known makes its other hidden neighbors safe; one with as many hidden
    /// neighbors as mines left makes them all mines; and when one number's unknown
    /// neighbors are among another's, the difference in their mines settles the rest.
    #[must_use]
    pub fn hint(&self) -> Option<(usize, usize)> {
        let BoardConfig { width, height, .. } = self.config;
        match self.status {
            Status::Won | Status::Lost => return None,
            Status::Ready => return Some((width / 2, height / 2)),
            Status::Playing => {}
        }
        // What is deduced about each cell: `Some(true)` a mine, `Some(false)` safe.
        let mut known: Vec<Option<bool>> = vec![None; self.mines.len()];
        let clues: Vec<usize> = (0..self.mines.len())
            .filter(|&cell| self.revealed[cell])
            .filter(|&cell| self.neighbors(cell).any(|next| !self.revealed[next]))
            .collect();
        let safe = |known: &[Option<bool>]| {
            (0..known.len())
                .find(|&cell| known[cell] == Some(false) && !self.revealed[cell])
                .map(|cell| (cell % width, cell / width))
        };
        loop {
            // Each number's still-unknown hidden neighbors and the mines among them.
            let constraints: Vec<(Vec<usize>, usize)> = clues
                .iter()
                .map(|&clue| {
                    let hidden = self.neighbors(clue).filter(|&next| !self.revealed[next]);
                    let (mines, unknown): (Vec<usize>, Vec<usize>) = hidden
                        .filter(|&next| known[next] != Some(false))
                        .partition(|&next| known[next] == Some(true));
                    let left = usize::from(self.adjacent[clue]).saturating_sub(mines.len());
                    (unknown, left)
                })
                .filter(|(unknown, _)| !unknown.is_empty())
                .collect();
            let mut settled: Vec<(usize, bool)> = Vec::new();
            for (unknown, left) in &constraints {
                if *left == 0 || *left == unknown.len() {
                    settled.extend(unknown.iter().map(|&cell| (cell, *left > 0)));
                }
            }
            for (inner, inner_left) in &constraints {
                for (outer, outer_left) in &constraints {
                    let contained =
                        inner.len() < outer.len() && inner.iter().all(|cell| outer.contains(cell));
                    let Some(extra_mines) = outer_left.checked_sub(*inner_left) else {
                        continue;
                    };
                    if !contained {
                        continue;
                    }
                    let rest = outer.iter().filter(|cell| !inner.contains(cell));
                    if extra_mines == 0 {
                        settled.extend(rest.map(|&cell| (cell, false)));
                    } else if extra_mines == outer.len() - inner.len() {
                        settled.extend(rest.map(|&cell| (cell, true)));
                    }
                }
            }
            let mut changed = false;
            for (cell, mine) in settled {
                changed |= known[cell].is_none();
                known[cell] = Some(mine);
            }
            if let Some(cell) = safe(&known) {
                return Some(cell);
            }
            if !changed {
                break;
            }
        }
        // Once every mine is known, every other hidden cell is safe.
        let mines_known = known.iter().filter(|&&cell| cell == Some(true)).count();
        if mines_known == self.config.mines {
            for (cell, state) in known.iter_mut().enumerate() {
                if state.is_none() && !self.revealed[cell] {
                    *state = Some(false);
                }
            }
        }
        safe(&known)
    }

    const fn in_bounds(&self, x: usize, y: usize) -> bool {
        x < self.config.width && y < self.config.height
    }

    fn index(&self, x: usize, y: usize) -> usize {
        assert!(self.in_bounds(x, y), "cell ({x}, {y}) is off the board");
        y * self.config.width + x
    }

    /// Indexes of the up to 8 cells around `index`.
    fn neighbors(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        let (width, height) = (self.config.width, self.config.height);
        let (x, y) = (index % width, index / width);
        let columns = x.saturating_sub(1)..=(x + 1).min(width - 1);
        let rows = y.saturating_sub(1)..=(y + 1).min(height - 1);
        rows.flat_map(move |ny| columns.clone().map(move |nx| ny * width + nx))
            .filter(move |&neighbor| neighbor != index)
    }

    /// Place mines anywhere except `first` and its neighbors, then count neighbors.
    fn place_mines(&mut self, first: usize) {
        let keep_clear: Vec<usize> = self.neighbors(first).chain([first]).collect();
        let mut candidates: Vec<usize> = (0..self.mines.len())
            .filter(|cell| !keep_clear.contains(cell))
            .collect();
        candidates.shuffle(&mut StdRng::seed_from_u64(self.seed));
        for &cell in &candidates[..self.config.mines] {
            self.mines[cell] = true;
        }
        for cell in 0..self.mines.len() {
            let count = self.neighbors(cell).filter(|&n| self.mines[n]).count();
            // At most 8 neighbors, so the count always fits in a u8.
            self.adjacent[cell] = u8::try_from(count).unwrap_or(u8::MAX);
        }
    }

    /// Reveal `start`, then keep opening neighbors of every revealed 0 (iterative, no
    /// recursion, so large empty areas cannot overflow the stack).
    fn flood_reveal(&mut self, start: usize) {
        let mut stack = vec![start];
        while let Some(cell) = stack.pop() {
            if self.revealed[cell] || self.flagged[cell] {
                continue;
            }
            self.revealed[cell] = true;
            self.safe_left -= 1;
            if self.adjacent[cell] == 0 {
                stack.extend(self.neighbors(cell).filter(|&n| !self.revealed[n]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(game: &Minesweeper) -> impl Iterator<Item = (usize, usize)> + use<> {
        let BoardConfig { width, height, .. } = game.config();
        (0..height).flat_map(move |y| (0..width).map(move |x| (x, y)))
    }

    fn count(game: &Minesweeper, wanted: Cell) -> usize {
        cells(game)
            .filter(|&(x, y)| game.cell(x, y) == wanted)
            .count()
    }

    #[test]
    fn hint_starts_in_the_centre_and_only_ever_names_safe_cells() {
        for seed in 0..30 {
            let mut game = Minesweeper::new(BoardConfig::BEGINNER, seed);
            assert_eq!(game.hint(), Some((4, 4)));

            while let Some((x, y)) = game.hint() {
                assert!(!game.mines[game.index(x, y)], "seed {seed}: hinted a mine");
                game.reveal(x, y);
            }

            assert_ne!(game.status(), Status::Lost, "seed {seed}");
        }
    }

    #[test]
    fn hint_uses_one_number_inside_another() {
        // Row of hidden cells over a revealed row reading 1 2 1 on a 3x2 board with two
        // mines: the outer cells are mines, so the middle one is safe.
        // Smaller than the menus allow, so built directly.
        let tiny = BoardConfig {
            width: 3,
            height: 2,
            mines: 2,
        };
        let mut game = Minesweeper::new(tiny, 0);
        game.status = Status::Playing;
        game.mines = vec![true, false, true, false, false, false];
        game.adjacent = vec![0, 2, 0, 1, 2, 1];
        game.revealed = vec![false, false, false, true, true, true];
        game.safe_left = 1;

        assert_eq!(game.hint(), Some((1, 0)));
    }

    /// Reveal every safe cell directly, using the hidden mine layout.
    fn solve(game: &mut Minesweeper) {
        for (x, y) in cells(game) {
            if !game.mines[game.index(x, y)] {
                game.reveal(x, y);
            }
        }
    }

    #[test]
    fn config_presets_and_validation() {
        assert_eq!(BoardConfig::EXPERT.mines(), 99);
        assert_eq!(BoardConfig::new(4, 9, 5), Err(ConfigError::BadSize));
        assert_eq!(BoardConfig::new(5, 5, 17), Err(ConfigError::BadMineCount));
        assert_eq!(BoardConfig::new(5, 5, 0), Err(ConfigError::BadMineCount));
        assert!(BoardConfig::new(5, 5, 16).is_ok());
    }

    #[test]
    fn first_reveal_is_safe_and_opens_an_area() {
        for seed in 0..50 {
            let mut game = Minesweeper::new(BoardConfig::EXPERT, seed);

            game.reveal(10, 8);

            assert_eq!(game.status(), Status::Playing, "seed {seed}");
            assert_eq!(game.cell(10, 8), Cell::Revealed(0), "seed {seed}");
            assert_eq!(game.mines.iter().filter(|&&mine| mine).count(), 99);
        }
    }

    #[test]
    fn numbers_count_neighboring_mines() {
        let mut game = Minesweeper::new(BoardConfig::INTERMEDIATE, 3);
        game.reveal(0, 0);

        for cell in 0..game.mines.len() {
            let expected = game.neighbors(cell).filter(|&n| game.mines[n]).count();
            assert_eq!(usize::from(game.adjacent[cell]), expected);
        }
    }

    #[test]
    fn flags_block_reveals_and_change_the_mine_counter() {
        let mut game = Minesweeper::new(BoardConfig::BEGINNER, 1);
        game.toggle_flag(4, 4);

        game.reveal(4, 4);

        assert_eq!(game.cell(4, 4), Cell::Flagged);
        assert_eq!(game.status(), Status::Ready);
        assert_eq!(game.mines_left(), 9);
        game.toggle_flag(4, 4);
        assert_eq!(game.mines_left(), 10);
    }

    #[test]
    fn revealing_a_mine_loses_and_shows_the_board() {
        let mut game = Minesweeper::new(BoardConfig::BEGINNER, 8);
        game.reveal(0, 0);
        let mine = game
            .mines
            .iter()
            .position(|&mine| mine)
            .expect("mines placed");
        let (x, y) = (mine % 9, mine / 9);

        game.reveal(x, y);

        assert_eq!(game.status(), Status::Lost);
        assert_eq!(game.cell(x, y), Cell::Exploded);
        assert_eq!(count(&game, Cell::Mine), 9);
    }

    #[test]
    fn revealing_every_safe_cell_wins_and_flags_the_mines() {
        let mut game = Minesweeper::new(BoardConfig::BEGINNER, 5);
        game.reveal(4, 4);

        solve(&mut game);

        assert_eq!(game.status(), Status::Won);
        assert_eq!(count(&game, Cell::Flagged), 10);
        assert_eq!(game.mines_left(), 0);
    }

    #[test]
    fn chording_reveals_unflagged_neighbors_when_flags_match() {
        let mut game = Minesweeper::new(BoardConfig::INTERMEDIATE, 21);
        game.reveal(8, 8);
        // Find a revealed 1 and flag its mine, then chord it.
        let (x, y, mine) = cells(&game)
            .find_map(|(x, y)| {
                let index = game.index(x, y);
                (game.cell(x, y) == Cell::Revealed(1)).then(|| {
                    let mine = game.neighbors(index).find(|&n| game.mines[n])?;
                    let hidden = game
                        .neighbors(index)
                        .any(|n| !game.revealed[n] && !game.mines[n]);
                    hidden.then_some((x, y, mine))
                })?
            })
            .expect("a 1 with a hidden safe neighbor");
        let hidden_before = count(&game, Cell::Hidden);
        game.toggle_flag(mine % 16, mine / 16);

        game.chord(x, y);

        assert_eq!(game.status(), Status::Playing);
        assert!(count(&game, Cell::Hidden) < hidden_before - 1);
    }
}
