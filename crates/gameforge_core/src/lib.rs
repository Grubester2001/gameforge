//! Shared engines for GameForge.
//!
//! This crate holds everything that is independent of the user interface: the game catalog,
//! help text, and later the card decks, boards, puzzle grids and AI search. Keeping it free
//! of GUI code lets the game rules be unit-tested and benchmarked on their own.

mod catalog;
mod help;

// `pub use` re-exports these so callers write `gameforge_core::GameId`
// instead of `gameforge_core::catalog::GameId`.
pub use catalog::{CATALOG, Category, GameId, GameInfo};
pub use help::{HelpContent, HelpSection};

/// Display name of the application, used for the window title and headings.
pub const APP_NAME: &str = "GameForge";

/// Application version, read from `Cargo.toml` at compile time.
///
/// `env!` is a compile-time macro (no runtime lookup), so this is a plain `&'static str`.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
