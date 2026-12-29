//! The interface every playable game implements, and the factory that creates games.

use std::borrow::Cow;

use eframe::egui;
use gameforge_core::hanoi::Hanoi;
use gameforge_core::klondike::DrawMode;
use gameforge_core::memory::BoardSize;
use gameforge_core::minesweeper::BoardConfig;
use gameforge_core::spider::SuitCount;
use gameforge_core::sudoku::Level;
use gameforge_core::word_search::Size;
use gameforge_core::{GameId, random_seed};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::games::Opponent;
use crate::games::anagram::AnagramGame;
use crate::games::backgammon::BackgammonGame;
use crate::games::blackjack::BlackjackGame;
use crate::games::block_drop::BlockDropGame;
use crate::games::brick_breaker::BrickBreakerGame;
use crate::games::checkers::CheckersGame;
use crate::games::chess::ChessGame;
use crate::games::chess_lessons::ChessLessonsGame;
use crate::games::chess_puzzles::ChessPuzzlesGame;
use crate::games::code_breaker::CodeBreakerGame;
use crate::games::connect_four::ConnectFourGame;
use crate::games::crazy_eights::CrazyEightsGame;
use crate::games::cribbage::CribbageGame;
use crate::games::dominoes::DominoesGame;
use crate::games::dots_and_boxes::{self, DotsAndBoxesGame};
use crate::games::euchre::EuchreGame;
use crate::games::five_dice::FiveDiceGame;
use crate::games::freecell::FreeCellGame;
use crate::games::gin::GinGame;
use crate::games::go::GoGame;
use crate::games::go_fish::GoFishGame;
use crate::games::go_lessons::GoLessonsGame;
use crate::games::go_problems::GoProblemsGame;
use crate::games::gomoku::GomokuGame;
use crate::games::hangman::HangmanGame;
use crate::games::hanoi::HanoiGame;
use crate::games::hearts::HeartsGame;
use crate::games::hex::HexGame;
use crate::games::kakuro::KakuroGame;
use crate::games::killer::KillerGame;
use crate::games::klondike::KlondikeGame;
use crate::games::letter_grid::LetterGridGame;
use crate::games::lights_out::LightsOutGame;
use crate::games::mancala::MancalaGame;
use crate::games::math_sudoku::MathSudokuGame;
use crate::games::memory::MemoryGame;
use crate::games::merge::MergeGame;
use crate::games::minesweeper::MinesweeperGame;
use crate::games::morris::MorrisGame;
use crate::games::nonogram::NonogramGame;
use crate::games::peaks::PeaksGame;
use crate::games::poker::{DrawPokerGame, HoldEmGame};
use crate::games::pyramid::PyramidGame;
use crate::games::reversi::ReversiGame;
use crate::games::sea_battle::SeaBattleGame;
use crate::games::shogi::ShogiGame;
use crate::games::shogi_lessons::ShogiLessonsGame;
use crate::games::sliding::SlidingGame;
use crate::games::slitherlink::SlitherlinkGame;
use crate::games::snake::SnakeGame;
use crate::games::spades::SpadesGame;
use crate::games::spider::SpiderGame;
use crate::games::sudoku::SudokuGame;
use crate::games::tictactoe::TicTacToeGame;
use crate::games::tile_pairs::TilePairsGame;
use crate::games::war::WarGame;
use crate::games::word_guess::WordGuessGame;
use crate::games::word_search::WordSearchGame;
use crate::stats::Outcome;

/// Writing a game out, so it can be resumed after the app closes.
///
/// Every `Serialize` type gets this for free through the blanket `impl` below, so each game
/// only derives `Serialize` (in Python terms, a mixin added to every serializable class).
pub trait Snapshot {
    /// The game's state as text, or `None` when this game cannot be saved right now (a
    /// network game, whose other half lives on another computer).
    fn snapshot(&self) -> Option<String>;
}

impl<T: Serialize> Snapshot for T {
    fn snapshot(&self) -> Option<String> {
        ron::to_string(self).ok()
    }
}

/// A game the launcher can host inside its game screen.
///
/// The launcher draws the toolbar (Back, New game, Undo, Help) and the status bar; the game
/// draws only its own board or table. In Python terms this is an abstract base class: the
/// methods with bodies are defaults that a game may override. `Snapshot` is a supertrait:
/// every game must also be able to save itself.
pub trait Game: std::fmt::Debug + Snapshot {
    /// Throw away the current game and start a fresh one.
    fn new_game(&mut self);

    /// Whether [`Self::undo`] would do anything right now.
    fn can_undo(&self) -> bool {
        false
    }

    /// Take back the last move. Does nothing when [`Self::can_undo`] is `false`.
    fn undo(&mut self) {}

    /// One-line status for the bottom bar, such as "White to move".
    ///
    /// `Cow` lets a game return either a fixed `&'static str` or a freshly built `String`.
    fn status(&self) -> Cow<'_, str>;

    /// Draw the game and handle input inside the screen's central area.
    fn ui(&mut self, ui: &mut egui::Ui);

    /// How the game (or the hand, in games played hand by hand) ended for the player at the
    /// screen, or `None` while it is still going. Games between two people at the screen
    /// return `None`, since there is no single player to credit.
    ///
    /// The launcher records each result once in the stats.
    fn outcome(&self) -> Option<Outcome> {
        None
    }

    /// Who the player faces, for two-player games with a choice of opponent; `None` for
    /// other games. The launcher uses it to credit tournament wins and show the round.
    fn opponent(&self) -> Option<Opponent> {
        None
    }

    /// The seed that dealt the current game, for games offered as a daily challenge, so the
    /// launcher can tell today's deal from one started afresh. `None` for other games.
    fn seed(&self) -> Option<u64> {
        None
    }

    /// Whether the game wants the launcher to start a new one, as when the opponent on
    /// the network started a new game. The launcher then calls [`Game::new_game`].
    fn wants_restart(&self) -> bool {
        false
    }
}

/// Create a new game of the given kind.
///
/// # Arguments
///
/// * `id` - Which game to create.
///
/// # Returns
///
/// The game, ready to play.
#[must_use]
pub fn create_game(id: GameId) -> Box<dyn Game> {
    match id {
        GameId::Klondike => Box::new(KlondikeGame::new(random_seed(), DrawMode::One)),
        GameId::FreeCell => Box::new(FreeCellGame::new(FreeCellGame::random_deal())),
        GameId::Spider => Box::new(SpiderGame::new(random_seed(), SuitCount::default())),
        GameId::Pyramid => Box::new(PyramidGame::new(random_seed())),
        GameId::ThreePeaks => Box::new(PeaksGame::new(random_seed())),
        GameId::GinRummy => Box::new(GinGame::new(random_seed())),
        GameId::Cribbage => Box::new(CribbageGame::new(random_seed())),
        GameId::War => Box::new(WarGame::new(random_seed())),
        GameId::GoFish => Box::new(GoFishGame::new(random_seed(), 2)),
        GameId::CrazyEights => Box::new(CrazyEightsGame::new(random_seed(), 2)),
        GameId::Blackjack => Box::new(BlackjackGame::new(random_seed())),
        GameId::Hearts => Box::new(HeartsGame::new(random_seed())),
        GameId::Spades => Box::new(SpadesGame::new(random_seed())),
        GameId::Euchre => Box::new(EuchreGame::new(random_seed())),
        GameId::Hangman => Box::new(HangmanGame::new(random_seed())),
        GameId::FiveCardDraw => Box::new(DrawPokerGame::new(random_seed(), 2)),
        GameId::TexasHoldem => Box::new(HoldEmGame::new(random_seed(), 4)),
        GameId::Minesweeper => Box::new(MinesweeperGame::new(random_seed(), BoardConfig::BEGINNER)),
        GameId::TicTacToe => Box::new(TicTacToeGame::new(random_seed(), Opponent::default())),
        GameId::Sudoku => Box::new(SudokuGame::new(Level::Easy, random_seed())),
        GameId::MathSudoku => Box::new(MathSudokuGame::new(6, random_seed())),
        GameId::KillerSudoku => Box::new(KillerGame::new(random_seed())),
        GameId::Kakuro => Box::new(KakuroGame::new(8, random_seed())),
        GameId::MemoryMatch => Box::new(MemoryGame::new(BoardSize::Small, 1, random_seed())),
        GameId::CodeBreaker => Box::new(CodeBreakerGame::new(random_seed())),
        GameId::ChessPuzzles => Box::new(ChessPuzzlesGame::new(random_seed())),
        GameId::GoProblems => Box::new(GoProblemsGame::new(random_seed())),
        GameId::Nonograms => Box::new(NonogramGame::new(0)),
        GameId::Slitherlink => Box::new(SlitherlinkGame::new(7, random_seed())),
        GameId::ConnectFour => Box::new(ConnectFourGame::new(random_seed(), Opponent::default())),
        GameId::Reversi => Box::new(ReversiGame::new(random_seed(), Opponent::default())),
        GameId::Shogi => Box::new(ShogiGame::new(random_seed(), Opponent::default())),
        GameId::Chess => Box::new(ChessGame::new(random_seed(), Opponent::default())),
        GameId::ChessLessons => Box::<ChessLessonsGame>::default(),
        GameId::Checkers => Box::new(CheckersGame::new(random_seed(), Opponent::default())),
        GameId::Backgammon => Box::new(BackgammonGame::new(
            random_seed(),
            Opponent::default(),
            false,
        )),
        GameId::Mancala => Box::new(MancalaGame::new(random_seed(), Opponent::default())),
        GameId::NineMensMorris => Box::new(MorrisGame::new(random_seed(), Opponent::default())),
        GameId::Gomoku => Box::new(GomokuGame::new(random_seed(), Opponent::default())),
        GameId::Hex => Box::new(HexGame::new(random_seed(), Opponent::default())),
        GameId::Dominoes => Box::new(DominoesGame::new(random_seed())),
        GameId::DotsAndBoxes => Box::new(DotsAndBoxesGame::new(
            dots_and_boxes::DEFAULT_SIZE,
            random_seed(),
            Opponent::default(),
        )),
        GameId::LightsOut => Box::new(LightsOutGame::new(random_seed())),
        GameId::FifteenPuzzle => Box::new(SlidingGame::new(4, random_seed())),
        GameId::NumberMerge => Box::new(MergeGame::new(4, random_seed())),
        GameId::TowerOfHanoi => Box::new(HanoiGame::new(Hanoi::MIN_DISKS)),
        GameId::WordSearch => Box::new(WordSearchGame::new(Size::default(), random_seed())),
        GameId::WordGuess => Box::new(WordGuessGame::new(random_seed())),
        GameId::Anagram => Box::new(AnagramGame::new(random_seed())),
        GameId::LetterGrid => Box::new(LetterGridGame::new(4, random_seed())),
        GameId::FiveDice => Box::new(FiveDiceGame::new(random_seed())),
        GameId::SeaBattle => Box::new(SeaBattleGame::new(random_seed())),
        GameId::Go => Box::new(GoGame::new(random_seed(), Opponent::default())),
        GameId::GoLessons => Box::<GoLessonsGame>::default(),
        GameId::TilePairs => Box::new(TilePairsGame::new(random_seed())),
        GameId::Snake => Box::new(SnakeGame::new(random_seed())),
        GameId::BrickBreaker => Box::new(BrickBreakerGame::new(random_seed())),
        GameId::BlockDrop => Box::new(BlockDropGame::new(random_seed())),
        GameId::ShogiLessons => Box::<ShogiLessonsGame>::default(),
    }
}

/// Bring back a game saved with [`Snapshot::snapshot`].
///
/// # Arguments
///
/// * `id` - Which game the text holds.
/// * `saved` - The text the game was saved as.
///
/// # Returns
///
/// The game as it was saved, or `None` when the text does not hold a game of this kind (a
/// save from an older version, for one).
#[must_use]
pub fn restore_game(id: GameId, saved: &str) -> Option<Box<dyn Game>> {
    /// `T` read back from `saved`, boxed as a game. `'static` means the game owns its data.
    fn load<T: Game + DeserializeOwned + 'static>(saved: &str) -> Option<Box<dyn Game>> {
        ron::from_str::<T>(saved)
            .ok()
            .map(|game| Box::new(game) as Box<dyn Game>)
    }
    match id {
        GameId::Klondike => load::<KlondikeGame>(saved),
        GameId::FreeCell => load::<FreeCellGame>(saved),
        GameId::Spider => load::<SpiderGame>(saved),
        GameId::Pyramid => load::<PyramidGame>(saved),
        GameId::ThreePeaks => load::<PeaksGame>(saved),
        GameId::GinRummy => load::<GinGame>(saved),
        GameId::Cribbage => load::<CribbageGame>(saved),
        GameId::War => load::<WarGame>(saved),
        GameId::GoFish => load::<GoFishGame>(saved),
        GameId::CrazyEights => load::<CrazyEightsGame>(saved),
        GameId::Blackjack => load::<BlackjackGame>(saved),
        GameId::Hearts => load::<HeartsGame>(saved),
        GameId::Spades => load::<SpadesGame>(saved),
        GameId::Euchre => load::<EuchreGame>(saved),
        GameId::Hangman => load::<HangmanGame>(saved),
        GameId::FiveCardDraw => load::<DrawPokerGame>(saved),
        GameId::TexasHoldem => load::<HoldEmGame>(saved),
        GameId::Minesweeper => load::<MinesweeperGame>(saved),
        GameId::TicTacToe => load::<TicTacToeGame>(saved),
        GameId::Sudoku => load::<SudokuGame>(saved),
        GameId::MathSudoku => load::<MathSudokuGame>(saved),
        GameId::KillerSudoku => load::<KillerGame>(saved),
        GameId::Kakuro => load::<KakuroGame>(saved),
        GameId::MemoryMatch => load::<MemoryGame>(saved),
        GameId::CodeBreaker => load::<CodeBreakerGame>(saved),
        GameId::ChessPuzzles => load::<ChessPuzzlesGame>(saved),
        GameId::GoProblems => load::<GoProblemsGame>(saved),
        GameId::Nonograms => load::<NonogramGame>(saved),
        GameId::Slitherlink => load::<SlitherlinkGame>(saved),
        GameId::ConnectFour => load::<ConnectFourGame>(saved),
        GameId::Reversi => load::<ReversiGame>(saved),
        GameId::Shogi => load::<ShogiGame>(saved),
        GameId::Chess => load::<ChessGame>(saved),
        GameId::ChessLessons => load::<ChessLessonsGame>(saved),
        GameId::Checkers => load::<CheckersGame>(saved),
        GameId::Backgammon => load::<BackgammonGame>(saved),
        GameId::Mancala => load::<MancalaGame>(saved),
        GameId::NineMensMorris => load::<MorrisGame>(saved),
        GameId::Gomoku => load::<GomokuGame>(saved),
        GameId::Hex => load::<HexGame>(saved),
        GameId::Dominoes => load::<DominoesGame>(saved),
        GameId::DotsAndBoxes => load::<DotsAndBoxesGame>(saved),
        GameId::LightsOut => load::<LightsOutGame>(saved),
        GameId::FifteenPuzzle => load::<SlidingGame>(saved),
        GameId::NumberMerge => load::<MergeGame>(saved),
        GameId::TowerOfHanoi => load::<HanoiGame>(saved),
        GameId::WordSearch => load::<WordSearchGame>(saved),
        GameId::WordGuess => load::<WordGuessGame>(saved),
        GameId::Anagram => load::<AnagramGame>(saved),
        GameId::LetterGrid => load::<LetterGridGame>(saved),
        GameId::FiveDice => load::<FiveDiceGame>(saved),
        GameId::SeaBattle => load::<SeaBattleGame>(saved),
        GameId::Go => load::<GoGame>(saved),
        GameId::GoLessons => load::<GoLessonsGame>(saved),
        GameId::TilePairs => load::<TilePairsGame>(saved),
        GameId::Snake => load::<SnakeGame>(saved),
        GameId::BrickBreaker => load::<BrickBreakerGame>(saved),
        GameId::BlockDrop => load::<BlockDropGame>(saved),
        GameId::ShogiLessons => load::<ShogiLessonsGame>(saved),
    }
}

#[cfg(test)]
mod tests {
    use gameforge_core::CATALOG;

    use super::*;

    #[test]
    fn every_catalog_game_can_be_created() {
        for info in &CATALOG {
            let mut game = create_game(info.id());

            game.new_game();
            game.undo();

            assert!(
                !game.can_undo(),
                "{} starts with nothing to undo",
                info.name()
            );
            assert!(!game.status().is_empty());
        }
    }

    #[test]
    fn every_catalog_game_saves_and_resumes() {
        for info in &CATALOG {
            let game = create_game(info.id());
            let saved = game.snapshot().expect("a new game can be saved");

            let resumed = restore_game(info.id(), &saved)
                .unwrap_or_else(|| panic!("{} loads back from its save", info.name()));

            assert_eq!(resumed.status(), game.status(), "{}", info.name());
            assert_eq!(resumed.snapshot().as_deref(), Some(saved.as_str()));
        }
    }

    #[test]
    fn a_save_of_another_game_is_refused() {
        let saved = create_game(GameId::Sudoku)
            .snapshot()
            .expect("Sudoku saves");

        assert!(restore_game(GameId::Chess, &saved).is_none());
        assert!(restore_game(GameId::Chess, "not a game").is_none());
    }
}
