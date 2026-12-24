//! GameForge launcher: the window, screens and navigation between games.
//!
//! The binary in `main.rs` only starts the window; everything it shows lives here so it
//! can be exercised by `egui_kittest` tests without opening a real window.

use anyhow::Context as _;
use eframe::egui;
use gameforge_core::{APP_NAME, APP_VERSION};

/// PNG bytes of the application icon, embedded into the binary at compile time.
///
/// `include_bytes!` is resolved relative to this source file, like a C `#include`.
const ICON_PNG: &[u8] = include_bytes!("../../../assets/icon.png");

/// Initial window size in logical points (width, height).
const INITIAL_WINDOW_SIZE: [f32; 2] = [1024.0, 720.0];

/// Smallest window size that still fits a game board, in logical points.
const MIN_WINDOW_SIZE: [f32; 2] = [640.0, 480.0];

/// Root state of the GameForge window.
///
/// It is empty for now; screens, settings and the game registry are added in Phase 1.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct GameForgeApp;

impl eframe::App for GameForgeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.heading(APP_NAME);
                ui.label(format!("Version {APP_VERSION}"));
            });
        });
    }
}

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
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn window_shows_app_name_and_version() {
        // Arrange and act: build the app inside a headless harness and render a frame.
        let harness = Harness::new_eframe(|_creation_context| GameForgeApp);

        // Assert: `get_by_label` panics if no widget has exactly this text.
        harness.get_by_label(APP_NAME);
        harness.get_by_label(&format!("Version {APP_VERSION}"));
    }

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
