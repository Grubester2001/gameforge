//! Shared engines for GameForge.
//!
//! This crate holds everything that is independent of the user interface: the game catalog,
//! help text, card decks, poker hand evaluation and the rules of each game. Keeping it free
//! of GUI code lets the game rules be unit-tested and benchmarked on their own.

pub mod ai;
pub mod anagram;
pub mod backgammon;
pub mod betting;
pub mod blackjack;
pub mod block_drop;
pub mod bricks;
pub mod cards;
mod catalog;
pub mod checkers;
pub mod chess;
pub mod chess_puzzles;
pub mod code_breaker;
pub mod connect_four;
pub mod crazy_eights;
pub mod cribbage;
mod deep_search;
pub mod dictionary;
pub mod dominoes;
pub mod dots_and_boxes;
pub mod draw_poker;
pub mod entry;
pub mod euchre;
pub mod five_dice;
pub mod freecell;
pub mod gin;
pub mod go;
pub mod go_fish;
pub mod go_problems;
pub mod gomoku;
mod guessing;
pub mod hangman;
pub mod hanoi;
pub mod hearts;
mod help;
pub mod hex;
pub mod holdem;
pub mod kakuro;
pub mod killer;
pub mod klondike;
pub mod lessons;
pub mod letter_grid;
pub mod lights_out;
pub mod mancala;
pub mod math_sudoku;
pub mod memory;
pub mod merge;
pub mod minesweeper;
pub mod morris;
pub mod nonogram;
pub mod peaks;
pub mod plan;
pub mod poker;
pub mod poker_table;
pub mod pyramid;
pub mod reversi;
pub mod sea_battle;
pub mod shogi;
pub mod sliding;
pub mod slitherlink;
pub mod snake;
pub mod spades;
pub mod spider;
pub mod sudoku;
pub(crate) mod sum_groups;
pub mod table;
pub mod tictactoe;
pub mod tile_pairs;
pub mod tricks;
pub mod war;
pub mod word_guess;
pub mod word_hunt;
pub mod word_search;

// `pub use` re-exports these so callers write `gameforge_core::GameId`
// instead of `gameforge_core::catalog::GameId`.
pub use catalog::{CATALOG, Category, GameId, GameInfo, search};
pub use help::{HelpContent, HelpSection};

/// Display name of the application, used for the window title and headings.
pub const APP_NAME: &str = "GameForge";

/// Application version, read from `Cargo.toml` at compile time.
///
/// `env!` is a compile-time macro (no runtime lookup), so this is a plain `&'static str`.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A fresh random seed for dealing a new game, from the operating system's entropy.
///
/// Games take a seed instead of creating their own random generator, so tests and numbered
/// deals can pass a fixed seed and always get the same layout.
#[must_use]
pub fn random_seed() -> u64 {
    // `RngExt` adds `.random()` to any generator, like `random.getrandbits(64)` in Python.
    rand::RngExt::random(&mut rand::rng())
}

/// A freshly seeded random generator.
///
/// Saved games leave their generator out (its state cannot be written down), so a resumed
/// game deals and rolls from a new one: serde calls this through `#[serde(default = ...)]`.
#[must_use]
pub fn fresh_rng() -> rand::rngs::StdRng {
    rand::SeedableRng::seed_from_u64(random_seed())
}
