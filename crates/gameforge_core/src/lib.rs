//! Shared engines for GameForge.
//!
//! This crate holds everything that is independent of the user interface: card decks,
//! board representations, puzzle grids and AI search. Keeping it free of GUI code lets
//! the game rules be unit-tested and benchmarked on their own.

/// Display name of the application, used for the window title and headings.
pub const APP_NAME: &str = "GameForge";

/// Application version, read from `Cargo.toml` at compile time.
///
/// `env!` is a compile-time macro (no runtime lookup), so this is a plain `&'static str`.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
