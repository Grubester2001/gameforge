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

use crate::games::Opponent;
use crate::games::backgammon::BackgammonGame;
use crate::games::blackjack::BlackjackGame;
use crate::games::checkers::CheckersGame;
use crate::games::chess::ChessGame;
use crate::games::code_breaker::CodeBreakerGame;
use crate::games::connect_four::ConnectFourGame;
use crate::games::crazy_eights::CrazyEightsGame;
use crate::games::dots_and_boxes::{self, DotsAndBoxesGame};
use crate::games::five_dice::FiveDiceGame;
use crate::games::freecell::FreeCellGame;
use crate::games::go::GoGame;
use crate::games::go_fish::GoFishGame;
use crate::games::hangman::HangmanGame;
use crate::games::hanoi::HanoiGame;
use crate::games::hearts::HeartsGame;
use crate::games::klondike::KlondikeGame;
use crate::games::lights_out::LightsOutGame;
use crate::games::mancala::MancalaGame;
use crate::games::math_sudoku::MathSudokuGame;
use crate::games::memory::MemoryGame;
use crate::games::minesweeper::MinesweeperGame;
use crate::games::nonogram::NonogramGame;
use crate::games::poker::{DrawPokerGame, HoldEmGame};
use crate::games::reversi::ReversiGame;
use crate::games::sea_battle::SeaBattleGame;
use crate::games::shogi::ShogiGame;
use crate::games::sliding::SlidingGame;
use crate::games::spider::SpiderGame;
use crate::games::sudoku::SudokuGame;
use crate::games::tictactoe::TicTacToeGame;
use crate::games::tile_pairs::TilePairsGame;
use crate::games::war::WarGame;
use crate::games::word_guess::WordGuessGame;
use crate::games::word_search::WordSearchGame;
use crate::stats::Outcome;

/// A game the launcher can host inside its game screen.
///
/// The launcher draws the toolbar (Back, New game, Undo, Help) and the status bar; the game
/// draws only its own board or table. In Python terms this is an abstract base class: the
/// methods with bodies are defaults that a game may override.
pub trait Game: std::fmt::Debug {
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
        GameId::War => Box::new(WarGame::new(random_seed())),
        GameId::GoFish => Box::new(GoFishGame::new(random_seed(), 2)),
        GameId::CrazyEights => Box::new(CrazyEightsGame::new(random_seed(), 2)),
        GameId::Blackjack => Box::new(BlackjackGame::new(random_seed())),
        GameId::Hearts => Box::new(HeartsGame::new(random_seed())),
        GameId::Hangman => Box::new(HangmanGame::new(random_seed())),
        GameId::FiveCardDraw => Box::new(DrawPokerGame::new(random_seed(), 2)),
        GameId::TexasHoldem => Box::new(HoldEmGame::new(random_seed(), 4)),
        GameId::Minesweeper => Box::new(MinesweeperGame::new(random_seed(), BoardConfig::BEGINNER)),
        GameId::TicTacToe => Box::new(TicTacToeGame::new(random_seed(), Opponent::default())),
        GameId::Sudoku => Box::new(SudokuGame::new(Level::Easy, random_seed())),
        GameId::MathSudoku => Box::new(MathSudokuGame::new(6, random_seed())),
        GameId::MemoryMatch => Box::new(MemoryGame::new(BoardSize::Small, 1, random_seed())),
        GameId::CodeBreaker => Box::new(CodeBreakerGame::new(random_seed())),
        GameId::Nonograms => Box::new(NonogramGame::new(0)),
        GameId::ConnectFour => Box::new(ConnectFourGame::new(random_seed(), Opponent::default())),
        GameId::Reversi => Box::new(ReversiGame::new(random_seed(), Opponent::default())),
        GameId::Shogi => Box::new(ShogiGame::new(random_seed(), Opponent::default())),
        GameId::Chess => Box::new(ChessGame::new(random_seed(), Opponent::default())),
        GameId::Checkers => Box::new(CheckersGame::new(random_seed(), Opponent::default())),
        GameId::Backgammon => Box::new(BackgammonGame::new(
            random_seed(),
            Opponent::default(),
            false,
        )),
        GameId::Mancala => Box::new(MancalaGame::new(random_seed(), Opponent::default())),
        GameId::DotsAndBoxes => Box::new(DotsAndBoxesGame::new(
            dots_and_boxes::DEFAULT_SIZE,
            random_seed(),
            Opponent::default(),
        )),
        GameId::LightsOut => Box::new(LightsOutGame::new(random_seed())),
        GameId::FifteenPuzzle => Box::new(SlidingGame::new(4, random_seed())),
        GameId::TowerOfHanoi => Box::new(HanoiGame::new(Hanoi::MIN_DISKS)),
        GameId::WordSearch => Box::new(WordSearchGame::new(Size::default(), random_seed())),
        GameId::WordGuess => Box::new(WordGuessGame::new(random_seed())),
        GameId::FiveDice => Box::new(FiveDiceGame::new(random_seed())),
        GameId::SeaBattle => Box::new(SeaBattleGame::new(random_seed())),
        GameId::Go => Box::new(GoGame::new(random_seed(), Opponent::default())),
        GameId::TilePairs => Box::new(TilePairsGame::new(random_seed())),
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
}
