//! GameForge executable entry point.

// In release builds on Windows, use the GUI subsystem so no console window opens beside
// the app. `cfg_attr` applies the attribute only when the condition holds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Context as _;
use gameforge::{GameForgeApp, native_options};
use gameforge_core::APP_NAME;

fn main() -> anyhow::Result<()> {
    eframe::run_native(
        APP_NAME,
        native_options()?,
        // The closure builds the app once the window exists. `Box<dyn App>` is a
        // heap-allocated trait object, similar to passing any object with the right methods.
        Box::new(|creation_context| Ok(Box::new(GameForgeApp::new(creation_context)))),
    )
    // `.context()` wraps the error with a message; `?`-style propagation then reports both.
    .context("running the GameForge window")
}
