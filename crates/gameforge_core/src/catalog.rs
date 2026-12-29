//! The game catalog: every category and game GameForge offers.
//!
//! [`CATALOG`] is the single list the launcher reads to build its screens, so adding a game
//! means adding one [`GameId`] variant and one entry here.

use std::sync::LazyLock;

use crate::help::{self, HelpContent};

/// A group of related games, shown as a tile on the home screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// Games played with a standard 52-card deck.
    Card,
    /// Two-player strategy games on a board.
    Board,
    /// Single-player games of deduction, memory and arithmetic.
    Brain,
    /// Single-player mechanical puzzles with one solved state.
    LogicPuzzles,
    /// Games built on letters and words.
    Word,
    /// Real-time games of quick reactions.
    Arcade,
}

impl Category {
    /// Every category, in home-screen order.
    pub const ALL: [Self; 6] = [
        Self::Card,
        Self::Board,
        Self::Brain,
        Self::LogicPuzzles,
        Self::Word,
        Self::Arcade,
    ];

    /// Display name, such as "Card Games".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Card => "Card Games",
            Self::Board => "Board Games",
            Self::Brain => "Brain Games",
            Self::LogicPuzzles => "Logic Puzzles",
            Self::Word => "Word Games",
            Self::Arcade => "Arcade",
        }
    }

    /// One-line description for the category tile.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Card => "Solitaire, trick-taking and poker games",
            Self::Board => "Strategy games against the computer or a friend",
            Self::Brain => "Deduction, memory and number puzzles",
            Self::LogicPuzzles => "Classic puzzles with one perfect solution",
            Self::Word => "Guess and find hidden words",
            Self::Arcade => "Quick reactions against the clock",
        }
    }

    /// The games in this category, in catalog order.
    ///
    /// # Examples
    ///
    /// ```
    /// use gameforge_core::{Category, GameId};
    ///
    /// let first = Category::Board.games().next().map(|game| game.id());
    /// assert_eq!(first, Some(GameId::Chess));
    /// ```
    pub fn games(self) -> impl Iterator<Item = &'static GameInfo> {
        // `move` copies `self` into the closure so the iterator can outlive this call.
        CATALOG.iter().filter(move |game| game.category == self)
    }
}

/// Identifies one game. The discriminant is the game's index in [`CATALOG`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)] // Each variant is named after its game; `GameInfo::name` has the title.
pub enum GameId {
    Klondike,
    CrazyEights,
    GoFish,
    FiveCardDraw,
    TexasHoldem,
    FreeCell,
    Spider,
    Pyramid,
    ThreePeaks,
    Hearts,
    Spades,
    Euchre,
    GinRummy,
    Cribbage,
    Blackjack,
    War,
    Chess,
    ChessLessons,
    Shogi,
    Checkers,
    Reversi,
    ConnectFour,
    Backgammon,
    Mancala,
    NineMensMorris,
    Gomoku,
    Hex,
    Dominoes,
    TicTacToe,
    DotsAndBoxes,
    Minesweeper,
    Sudoku,
    MathSudoku,
    KillerSudoku,
    Kakuro,
    MemoryMatch,
    CodeBreaker,
    ChessPuzzles,
    GoProblems,
    Nonograms,
    Slitherlink,
    LightsOut,
    FifteenPuzzle,
    NumberMerge,
    TowerOfHanoi,
    Hangman,
    WordSearch,
    WordGuess,
    Anagram,
    LetterGrid,
    FiveDice,
    SeaBattle,
    Go,
    GoLessons,
    TilePairs,
    Snake,
    BrickBreaker,
    BlockDrop,
    ShogiLessons,
}

impl GameId {
    /// The catalog entry for this game, found in constant time.
    #[must_use]
    pub fn info(self) -> &'static GameInfo {
        // `as usize` reads the enum discriminant (0, 1, 2, ...), which matches the catalog
        // order; a unit test guards that invariant.
        &CATALOG[self as usize]
    }
}

/// Static description of one game: what the launcher shows before the game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameInfo {
    id: GameId,
    name: &'static str,
    category: Category,
    players: &'static str,
    summary: &'static str,
    help: &'static HelpContent,
}

impl GameInfo {
    /// The game's identifier.
    #[must_use]
    pub const fn id(&self) -> GameId {
        self.id
    }

    /// Display name, such as "Texas Hold 'em".
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// The category the game is listed under.
    #[must_use]
    pub const fn category(&self) -> Category {
        self.category
    }

    /// Who can play, such as "1 vs 1-3 computer players".
    #[must_use]
    pub const fn players(&self) -> &'static str {
        self.players
    }

    /// Whether two people can play it from two computers on the local network.
    #[must_use]
    pub fn network_play(&self) -> bool {
        self.players == NETWORK
    }

    /// Whether people on other computers of the local network can take seats at its table.
    #[must_use]
    pub fn table_play(&self) -> bool {
        TABLE_GAMES.contains(&self.players)
    }

    /// One-line description for the game card.
    #[must_use]
    pub const fn summary(&self) -> &'static str {
        self.summary
    }

    /// Instructions for new players.
    #[must_use]
    pub const fn help(&self) -> &'static HelpContent {
        self.help
    }
}

/// Lower-case `text` without apostrophes, so "hold em" finds "Texas Hold 'em".
fn searchable(text: &str) -> String {
    text.chars()
        .filter(|&c| c != '\'')
        .flat_map(char::to_lowercase)
        .collect()
}

/// Each game's searchable name, and its name, summary and category together, worked out
/// the first time a search runs. `LazyLock` is like a module-level value computed on first
/// use and kept for the rest of the run.
static SEARCH_TEXT: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    CATALOG
        .iter()
        .map(|game| {
            let name = searchable(game.name);
            let everywhere = format!(
                "{name} {} {}",
                searchable(game.summary),
                searchable(game.category.name())
            );
            (name, everywhere)
        })
        .collect()
});

/// The games that match a search, best first.
///
/// Every word of `query` must appear in a game's name, summary or category, ignoring case
/// and apostrophes. Names that start with the query come first, then names whose words
/// start with the query's words, then names holding them anywhere, then the rest; ties
/// keep catalog order.
///
/// # Arguments
///
/// * `query` - What the player typed; blank finds nothing.
///
/// # Returns
///
/// The matching games, best first.
///
/// # Examples
///
/// ```
/// use gameforge_core::{GameId, search};
///
/// let found: Vec<GameId> = search("chess").iter().map(|game| game.id()).collect();
/// assert_eq!(found[0], GameId::Chess);
/// assert!(found.contains(&GameId::ChessPuzzles));
/// assert!(search("   ").is_empty());
/// ```
#[must_use]
pub fn search(query: &str) -> Vec<&'static GameInfo> {
    let query = searchable(query.trim());
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut ranked: Vec<(u8, &'static GameInfo)> = CATALOG
        .iter()
        .zip(SEARCH_TEXT.iter())
        .filter_map(|(game, (name, everywhere))| {
            if !words.iter().all(|word| everywhere.contains(word)) {
                return None;
            }
            let rank = if name.starts_with(&query) {
                0
            } else if words.iter().all(|word| {
                name.split(|c: char| !c.is_alphanumeric())
                    .any(|part| part.starts_with(word))
            }) {
                1
            } else if words.iter().all(|word| name.contains(word)) {
                2
            } else {
                3
            };
            Some((rank, game))
        })
        .collect();
    // A stable sort keeps catalog order among games of the same rank.
    ranked.sort_by_key(|&(rank, _)| rank);
    ranked.into_iter().map(|(_, game)| game).collect()
}

/// Shorthand for building catalog entries.
const fn game(
    id: GameId,
    name: &'static str,
    category: Category,
    players: &'static str,
    summary: &'static str,
    help: &'static HelpContent,
) -> GameInfo {
    GameInfo {
        id,
        name,
        category,
        players,
        summary,
        help,
    }
}

const SOLO: &str = "1 player";
/// Two-player games that can also be played between two computers on the local network.
const NETWORK: &str = "1 vs computer, 2 players or LAN";
/// The players lines of the card games whose seats people on other computers can take.
const TABLE_GAMES: [&str; 3] = [
    "1 vs 3 computer players, or people over LAN",
    "1 vs 1-5 computer players, or people over LAN",
    "1 vs 1-8 computer players, or people over LAN",
];

/// Every game, ordered by [`GameId`] discriminant.
pub static CATALOG: [GameInfo; 59] = {
    use Category::{Arcade, Board, Brain, Card, LogicPuzzles, Word};
    use GameId as G;
    [
        game(
            G::Klondike,
            "Solitaire",
            Card,
            SOLO,
            "Klondike: build four suits from Ace to King",
            &help::KLONDIKE,
        ),
        game(
            G::CrazyEights,
            "Crazy Eights",
            Card,
            "1 vs 1-3 computer players",
            "Match suit or rank; eights are wild",
            &help::CRAZY_EIGHTS,
        ),
        game(
            G::GoFish,
            "Go Fish",
            Card,
            "1 vs 1-3 computer players",
            "Ask for cards and collect books of four",
            &help::GO_FISH,
        ),
        game(
            G::FiveCardDraw,
            "Poker",
            Card,
            TABLE_GAMES[1],
            "Five-card draw: bet, swap cards, show down",
            &help::FIVE_CARD_DRAW,
        ),
        game(
            G::TexasHoldem,
            "Texas Hold 'em",
            Card,
            TABLE_GAMES[2],
            "Two hole cards, five shared cards, four betting rounds",
            &help::TEXAS_HOLDEM,
        ),
        game(
            G::FreeCell,
            "FreeCell",
            Card,
            SOLO,
            "Open solitaire with four free cells",
            &help::FREECELL,
        ),
        game(
            G::Spider,
            "Spider Solitaire",
            Card,
            SOLO,
            "Two decks, ten columns, runs in suit",
            &help::SPIDER,
        ),
        game(
            G::Pyramid,
            "Pyramid",
            Card,
            SOLO,
            "Clear a pyramid of cards in pairs that make 13",
            &help::PYRAMID,
        ),
        game(
            G::ThreePeaks,
            "Three Peaks",
            Card,
            SOLO,
            "Play cards one rank up or down to clear three peaks",
            &help::THREE_PEAKS,
        ),
        game(
            G::Hearts,
            "Hearts",
            Card,
            TABLE_GAMES[0],
            "Avoid hearts and the queen of spades",
            &help::HEARTS,
        ),
        game(
            G::Spades,
            "Spades",
            Card,
            "1 and a computer partner vs 2 computers",
            "Bid your tricks with a partner; spades are trump",
            &help::SPADES,
        ),
        game(
            G::Euchre,
            "Euchre",
            Card,
            "1 and a computer partner vs 2 computers",
            "Call trump with a partner and take three of five tricks",
            &help::EUCHRE,
        ),
        game(
            G::GinRummy,
            "Gin Rummy",
            Card,
            "1 vs computer",
            "Meld sets and runs, then knock with low deadwood",
            &help::GIN_RUMMY,
        ),
        game(
            G::Cribbage,
            "Cribbage",
            Card,
            "1 vs computer",
            "Count to 31, then score fifteens, pairs and runs",
            &help::CRIBBAGE,
        ),
        game(
            G::Blackjack,
            "Blackjack",
            Card,
            "1 vs the dealer",
            "Get closer to 21 than the dealer",
            &help::BLACKJACK,
        ),
        game(
            G::War,
            "War",
            Card,
            "1 vs computer",
            "Higher card wins; ties go to war",
            &help::WAR,
        ),
        game(
            G::Chess,
            "Chess",
            Board,
            NETWORK,
            "Checkmate the opposing king",
            &help::CHESS,
        ),
        game(
            G::ChessLessons,
            "Chess Lessons",
            Board,
            SOLO,
            "Learn to play chess one move at a time",
            &help::CHESS_LESSONS,
        ),
        game(
            G::Shogi,
            "Shogi",
            Board,
            NETWORK,
            "Japanese chess: captured pieces return as your own",
            &help::SHOGI,
        ),
        game(
            G::Checkers,
            "Checkers",
            Board,
            NETWORK,
            "Jump and capture every opposing piece",
            &help::CHECKERS,
        ),
        game(
            G::Reversi,
            "Reversi",
            Board,
            NETWORK,
            "Outflank and flip your opponent's discs",
            &help::REVERSI,
        ),
        game(
            G::ConnectFour,
            "Connect Four",
            Board,
            NETWORK,
            "Drop discs to make four in a row",
            &help::CONNECT_FOUR,
        ),
        game(
            G::Backgammon,
            "Backgammon",
            Board,
            NETWORK,
            "Race your checkers home with the dice",
            &help::BACKGAMMON,
        ),
        game(
            G::Mancala,
            "Mancala",
            Board,
            NETWORK,
            "Kalah: sow seeds and capture into your store",
            &help::MANCALA,
        ),
        game(
            G::NineMensMorris,
            "Nine Men's Morris",
            Board,
            NETWORK,
            "Form mills of three to capture pieces",
            &help::NINE_MENS_MORRIS,
        ),
        game(
            G::Gomoku,
            "Gomoku",
            Board,
            NETWORK,
            "Five in a row on a 15 x 15 grid",
            &help::GOMOKU,
        ),
        game(
            G::Hex,
            "Hex",
            Board,
            NETWORK,
            "Join your two edges of the board with a chain",
            &help::HEX,
        ),
        game(
            G::Dominoes,
            "Dominoes",
            Board,
            "1 vs computer",
            "Match the ends of the line; first out scores",
            &help::DOMINOES,
        ),
        game(
            G::TicTacToe,
            "Tic-Tac-Toe",
            Board,
            NETWORK,
            "Three in a row on a 3x3 grid",
            &help::TIC_TAC_TOE,
        ),
        game(
            G::DotsAndBoxes,
            "Dots and Boxes",
            Board,
            NETWORK,
            "Draw lines and claim the most boxes",
            &help::DOTS_AND_BOXES,
        ),
        game(
            G::Minesweeper,
            "Minesweeper",
            Brain,
            SOLO,
            "Clear the field without touching a mine",
            &help::MINESWEEPER,
        ),
        game(
            G::Sudoku,
            "Sudoku",
            Brain,
            SOLO,
            "Place 1 to 9 in every row, column and box",
            &help::SUDOKU,
        ),
        game(
            G::MathSudoku,
            "Math Sudoku",
            Brain,
            SOLO,
            "Sudoku with arithmetic cages",
            &help::MATH_SUDOKU,
        ),
        game(
            G::KillerSudoku,
            "Killer Sudoku",
            Brain,
            SOLO,
            "Sudoku with sum cages and almost no givens",
            &help::KILLER_SUDOKU,
        ),
        game(
            G::Kakuro,
            "Kakuro",
            Brain,
            SOLO,
            "A crossword of digits: runs add up to their clues",
            &help::KAKURO,
        ),
        game(
            G::MemoryMatch,
            "Memory Match",
            Brain,
            "1 player, or 2 players",
            "Flip cards and find the pairs",
            &help::MEMORY_MATCH,
        ),
        game(
            G::CodeBreaker,
            "Code Breaker",
            Brain,
            SOLO,
            "Deduce a hidden code of colored pegs",
            &help::CODE_BREAKER,
        ),
        game(
            G::ChessPuzzles,
            "Chess Puzzles",
            Brain,
            SOLO,
            "Find the move that forces checkmate in two",
            &help::CHESS_PUZZLES,
        ),
        game(
            G::GoProblems,
            "Go Problems",
            Brain,
            SOLO,
            "Kill a group or make one live in a corner of a Go board",
            &help::GO_PROBLEMS,
        ),
        game(
            G::Nonograms,
            "Nonograms",
            LogicPuzzles,
            SOLO,
            "Fill the grid from number clues to reveal a picture",
            &help::NONOGRAMS,
        ),
        game(
            G::Slitherlink,
            "Slitherlink",
            LogicPuzzles,
            SOLO,
            "Draw one loop that touches each number that many times",
            &help::SLITHERLINK,
        ),
        game(
            G::LightsOut,
            "Lights Out",
            LogicPuzzles,
            SOLO,
            "Switch every light off",
            &help::LIGHTS_OUT,
        ),
        game(
            G::FifteenPuzzle,
            "15 Puzzle",
            LogicPuzzles,
            SOLO,
            "Slide the numbered tiles into order",
            &help::FIFTEEN_PUZZLE,
        ),
        game(
            G::NumberMerge,
            "Number Merge",
            LogicPuzzles,
            SOLO,
            "Slide and join matching tiles to reach 2048",
            &help::NUMBER_MERGE,
        ),
        game(
            G::TowerOfHanoi,
            "Tower of Hanoi",
            LogicPuzzles,
            SOLO,
            "Move the tower one disk at a time",
            &help::TOWER_OF_HANOI,
        ),
        game(
            G::Hangman,
            "Hangman",
            Word,
            "1 player, or 2 players",
            "Guess the word letter by letter",
            &help::HANGMAN,
        ),
        game(
            G::WordSearch,
            "Word Search",
            Word,
            SOLO,
            "Find the hidden words in the grid",
            &help::WORD_SEARCH,
        ),
        game(
            G::WordGuess,
            "Word Guess",
            Word,
            SOLO,
            "Find the five-letter word in six guesses",
            &help::WORD_GUESS,
        ),
        game(
            G::Anagram,
            "Anagram",
            Word,
            SOLO,
            "Spell words from seven letters and find the one using all",
            &help::ANAGRAM,
        ),
        game(
            G::LetterGrid,
            "Letter Grid",
            Word,
            SOLO,
            "Trace words through a grid of letters against the clock",
            &help::LETTER_GRID,
        ),
        game(
            G::FiveDice,
            "Five Dice",
            Board,
            "1 vs computer",
            "Roll for the best scoring combinations",
            &help::FIVE_DICE,
        ),
        game(
            G::SeaBattle,
            "Sea Battle",
            Board,
            "1 vs computer",
            "Find and sink the hidden enemy fleet",
            &help::SEA_BATTLE,
        ),
        game(
            G::Go,
            "Go",
            Board,
            NETWORK,
            "Surround territory on a 9 x 9 board",
            &help::GO,
        ),
        game(
            G::GoLessons,
            "Go Lessons",
            Board,
            SOLO,
            "Learn to play Go one stone at a time",
            &help::GO_LESSONS,
        ),
        game(
            G::TilePairs,
            "Tile Pairs",
            LogicPuzzles,
            SOLO,
            "Clear the stacked tiles in matching pairs",
            &help::TILE_PAIRS,
        ),
        game(
            G::Snake,
            "Snake",
            Arcade,
            SOLO,
            "Eat 30 apples without hitting a wall or yourself",
            &help::SNAKE,
        ),
        game(
            G::BrickBreaker,
            "Brick Breaker",
            Arcade,
            SOLO,
            "Bounce the ball to knock out every brick",
            &help::BRICK_BREAKER,
        ),
        game(
            G::BlockDrop,
            "Block Drop",
            Arcade,
            SOLO,
            "Fill rows with falling shapes to clear 40 lines",
            &help::BLOCK_DROP,
        ),
        game(
            G::ShogiLessons,
            "Shogi Lessons",
            Board,
            SOLO,
            "Learn shogi one piece and one rule at a time",
            &help::SHOGI_LESSONS,
        ),
    ]
};

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::help::HelpSection;

    #[test]
    fn catalog_order_matches_game_id_discriminants() {
        for (index, game) in CATALOG.iter().enumerate() {
            assert_eq!(game.id() as usize, index, "{} is out of order", game.name());
            assert_eq!(game.id().info(), game);
        }
    }

    #[test]
    fn every_category_has_games_and_every_game_has_a_category_in_all() {
        let counts: Vec<usize> = Category::ALL.iter().map(|c| c.games().count()).collect();

        assert_eq!(counts, [16, 19, 9, 7, 5, 3]);
        assert_eq!(counts.iter().sum::<usize>(), CATALOG.len());
    }

    #[test]
    fn search_ranks_names_first_and_needs_every_word() {
        let ids = |query: &str| -> Vec<GameId> { search(query).iter().map(|g| g.id()).collect() };

        assert_eq!(ids("hold em"), [GameId::TexasHoldem]);
        assert_eq!(ids("SUDOKU")[0], GameId::Sudoku);
        assert_eq!(
            ids("sudoku"),
            [GameId::Sudoku, GameId::MathSudoku, GameId::KillerSudoku],
            "Sudoku starts with the query; the others have it as a whole word"
        );
        assert!(
            ids("arcade").contains(&GameId::Snake),
            "categories match too"
        );
        assert!(ids("snake").starts_with(&[GameId::Snake]));
        assert_eq!(ids("chess zebra"), []);
        assert_eq!(ids(""), []);
    }

    #[test]
    fn game_names_are_unique_and_non_empty() {
        let names: HashSet<&str> = CATALOG.iter().map(GameInfo::name).collect();

        assert_eq!(names.len(), CATALOG.len());
        assert!(CATALOG.iter().all(|game| !game.summary().is_empty()));
    }

    #[test]
    fn every_game_has_goal_rules_and_tips() {
        for game in &CATALOG {
            let help = game.help();
            let titles: Vec<&str> = help.sections().map(|section| section.title).collect();

            assert!(!help.goal().is_empty(), "{} has no goal", game.name());
            assert!(
                titles.contains(&"How to play"),
                "{} has no rules",
                game.name()
            );
            assert!(titles.contains(&"Tips"), "{} has no tips", game.name());
        }
    }

    #[test]
    fn help_sections_skip_empty_lists_and_number_only_rules() {
        // Tic-Tac-Toe has no scoring rules, so that section is left out.
        let help = GameId::TicTacToe.info().help();

        let sections: Vec<HelpSection> = help.sections().collect();

        let titles: Vec<&str> = sections.iter().map(|section| section.title).collect();
        assert_eq!(titles, ["Setup", "How to play", "Controls", "Tips"]);
        assert!(
            sections
                .iter()
                .all(|s| s.numbered == (s.title == "How to play"))
        );
    }

    #[test]
    fn every_two_player_board_game_plays_over_the_network() {
        let networked: Vec<GameId> = CATALOG
            .iter()
            .filter(|info| info.network_play())
            .map(GameInfo::id)
            .collect();
        assert_eq!(networked.len(), 13);
        assert!(GameId::Backgammon.info().network_play());
        assert!(GameId::Go.info().network_play());
        assert!(GameId::Hearts.info().table_play());
        assert!(GameId::TexasHoldem.info().table_play());
        assert!(!GameId::Spades.info().table_play());
        assert!(!GameId::Hearts.info().network_play());
    }
}
