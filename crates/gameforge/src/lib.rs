//! GameForge launcher: the window, screens and navigation between games.
//!
//! The binary in `main.rs` only starts the window; everything it shows lives here so it
//! can be exercised by `egui_kittest` tests without opening a real window.

mod achievements;
mod app;
mod card_painter;
mod card_table;
mod daily;
mod favorites;
mod fonts;
mod game;
mod gamepad;
mod games;
mod grid;
mod keyboard;
mod lan;
mod lan_table;
mod look;
mod saved_games;
mod seat_table;
mod settings;
mod sound;
mod stats;
mod stopwatch;
mod trick_table;
mod tutorial;
mod widgets;

use anyhow::Context as _;
use eframe::egui;
use gameforge_core::APP_NAME;

pub use app::GameForgeApp;

/// PNG bytes of the application icon, embedded into the binary at compile time.
///
/// `include_bytes!` is resolved relative to this source file, like a C `#include`.
const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

/// Initial window size in logical points (width, height).
const INITIAL_WINDOW_SIZE: [f32; 2] = [1024.0, 720.0];

/// Smallest window size that still fits a game board, in logical points.
const MIN_WINDOW_SIZE: [f32; 2] = [640.0, 480.0];

/// Build the native window options: title, size limits and window icon.
///
/// # Returns
///
/// Options ready to pass to [`eframe::run_native`].
///
/// # Errors
///
/// Returns an error if the embedded icon is not a valid PNG.
pub fn native_options() -> anyhow::Result<eframe::NativeOptions> {
    let icon = eframe::icon_data::from_png_bytes(ICON_PNG).context("decoding window icon")?;
    let viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_app_id("gameforge")
        .with_inner_size(INITIAL_WINDOW_SIZE)
        .with_min_inner_size(MIN_WINDOW_SIZE)
        .with_icon(icon);
    // `..Default::default()` fills every field not named, like keyword defaults in Python.
    Ok(eframe::NativeOptions {
        viewport,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_options_set_title_icon_and_sizes() {
        let options = native_options().expect("embedded icon must decode");

        let viewport = &options.viewport;
        assert_eq!(viewport.title.as_deref(), Some(APP_NAME));
        assert_eq!(viewport.inner_size, Some(INITIAL_WINDOW_SIZE.into()));
        assert_eq!(viewport.min_inner_size, Some(MIN_WINDOW_SIZE.into()));
        let icon = viewport.icon.as_ref().expect("icon must be set");
        assert_eq!((icon.width, icon.height), (256, 256));
    }
}
