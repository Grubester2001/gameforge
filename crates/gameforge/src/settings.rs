//! User settings: color theme, zoom, animations, card back and board theme, saved between
//! runs.
//!
//! eframe's `persistence` feature stores them as RON text in the operating system's app data
//! folder (for example `%APPDATA%\GameForge` on Windows, `~/.local/share/gameforge` on Linux).

use eframe::egui::{self, Color32, Theme, Visuals};
use serde::{Deserialize, Serialize};

use crate::look::Look;

/// Smallest allowed zoom factor (50%).
pub const MIN_ZOOM: f32 = 0.5;

/// Largest allowed zoom factor (300%).
pub const MAX_ZOOM: f32 = 3.0;

/// Key under which settings are stored.
const STORAGE_KEY: &str = "settings";

/// Clamp a zoom factor into the supported range; a non-finite value becomes 100%.
#[must_use]
pub fn clamp_zoom(zoom: f32) -> f32 {
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    }
}

/// Color theme for the whole application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppTheme {
    /// egui's standard dark theme.
    #[default]
    Dark,
    /// egui's standard light theme.
    Light,
    /// Dark theme tinted navy blue.
    DarkBlue,
    /// Dark theme in neutral mid grays.
    Gray,
}

impl AppTheme {
    /// Every theme, in the order shown in Settings.
    pub const ALL: [Self; 4] = [Self::Dark, Self::Light, Self::DarkBlue, Self::Gray];

    /// Display name, such as "Dark Blue".
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::DarkBlue => "Dark Blue",
            Self::Gray => "Gray",
        }
    }

    /// Make this theme the active one for every window and widget.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The egui context to restyle.
    pub fn apply(self, ctx: &egui::Context) {
        let (base, visuals) = self.visuals();
        // Pin egui to the base theme so it stops following the OS light/dark setting.
        ctx.set_theme(base);
        ctx.set_visuals_of(base, visuals);
    }

    /// The egui base theme and the full visuals for this theme.
    fn visuals(self) -> (Theme, Visuals) {
        match self {
            Self::Dark => (Theme::Dark, Visuals::dark()),
            Self::Light => (Theme::Light, Visuals::light()),
            Self::DarkBlue => (
                Theme::Dark,
                tinted_dark(&Palette {
                    panel: Color32::from_rgb(20, 28, 46),
                    window: Color32::from_rgb(26, 36, 60),
                    extreme: Color32::from_rgb(12, 18, 32),
                    widget: Color32::from_rgb(36, 50, 82),
                    hovered: Color32::from_rgb(50, 68, 110),
                }),
            ),
            Self::Gray => (
                Theme::Dark,
                tinted_dark(&Palette {
                    panel: Color32::from_rgb(58, 58, 60),
                    window: Color32::from_rgb(66, 66, 68),
                    extreme: Color32::from_rgb(40, 40, 42),
                    widget: Color32::from_rgb(82, 82, 86),
                    hovered: Color32::from_rgb(100, 100, 106),
                }),
            ),
        }
    }
}

/// Background colors that distinguish one dark theme from another.
struct Palette {
    panel: Color32,
    window: Color32,
    extreme: Color32,
    widget: Color32,
    hovered: Color32,
}

/// egui's dark visuals with the backgrounds replaced by `palette`.
fn tinted_dark(palette: &Palette) -> Visuals {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = palette.panel;
    visuals.window_fill = palette.window;
    visuals.extreme_bg_color = palette.extreme;
    visuals.faint_bg_color = palette.window;
    visuals.widgets.noninteractive.bg_fill = palette.window;
    visuals.widgets.inactive.bg_fill = palette.widget;
    visuals.widgets.inactive.weak_bg_fill = palette.widget;
    visuals.widgets.hovered.bg_fill = palette.hovered;
    visuals.widgets.hovered.weak_bg_fill = palette.hovered;
    visuals
}

/// Everything the user can change in the Settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
// `serde(default)` fills fields missing from older saved files with their default values.
#[serde(default)]
pub struct Settings {
    theme: AppTheme,
    zoom: f32,
    animations: bool,
    sound: bool,
    look: Look,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: AppTheme::default(),
            zoom: 1.0,
            animations: true,
            sound: true,
            look: Look::default(),
        }
    }
}

impl Settings {
    /// Read saved settings, falling back to defaults when none are saved or they are
    /// unreadable.
    ///
    /// # Arguments
    ///
    /// * `storage` - eframe's persistent storage, or `None` when persistence is unavailable.
    #[must_use]
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let mut settings: Self = storage
            .and_then(|storage| eframe::get_value(storage, STORAGE_KEY))
            .unwrap_or_default();
        settings.zoom = clamp_zoom(settings.zoom);
        settings
    }

    /// Write these settings to persistent storage.
    ///
    /// # Arguments
    ///
    /// * `storage` - eframe's persistent storage.
    pub fn save(self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, STORAGE_KEY, &self);
    }

    /// Apply the theme, zoom and animation setting to `ctx`.
    pub fn apply(self, ctx: &egui::Context) {
        self.theme.apply(ctx);
        ctx.set_zoom_factor(self.zoom);
        self.apply_animations(ctx);
        self.look.install(ctx);
    }

    /// Turn animations on or off in `ctx`: egui's own (fades, scrolling) and, because games
    /// read the same style value through [`crate::games::animation_seconds`], theirs too.
    pub fn apply_animations(self, ctx: &egui::Context) {
        let time = if self.animations {
            egui::Style::default().animation_time
        } else {
            0.0
        };
        ctx.all_styles_mut(|style| style.animation_time = time);
    }

    /// Whether animations such as falling discs and turning pieces play.
    #[must_use]
    pub const fn animations(self) -> bool {
        self.animations
    }

    /// Whether sound effects play.
    #[must_use]
    pub const fn sound(self) -> bool {
        self.sound
    }

    /// Turn sound effects on or off.
    pub fn set_sound(&mut self, on: bool) {
        self.sound = on;
    }

    /// The card back and board theme.
    #[must_use]
    pub const fn look(self) -> Look {
        self.look
    }

    /// Choose the card back and board theme, putting them into effect in `ctx`.
    pub fn set_look(&mut self, look: Look, ctx: &egui::Context) {
        self.look = look;
        look.install(ctx);
    }

    /// Turn animations on or off. Call [`Self::apply_animations`] to take effect.
    pub fn set_animations(&mut self, on: bool) {
        self.animations = on;
    }

    /// The selected color theme.
    #[must_use]
    pub const fn theme(self) -> AppTheme {
        self.theme
    }

    /// Select a color theme. Call [`Self::apply`] to show it.
    pub fn set_theme(&mut self, theme: AppTheme) {
        self.theme = theme;
    }

    /// The zoom factor, where 1.0 is 100%.
    #[must_use]
    pub const fn zoom(self) -> f32 {
        self.zoom
    }

    /// Set the zoom factor, clamped to [`MIN_ZOOM`]..=[`MAX_ZOOM`].
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = clamp_zoom(zoom);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;

    use super::*;

    /// In-memory stand-in for eframe's on-disk storage, shared with other modules' tests.
    #[derive(Default)]
    pub(crate) struct MemoryStorage(HashMap<String, String>);

    impl eframe::Storage for MemoryStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }

        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_owned(), value);
        }

        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }

        fn flush(&mut self) {}
    }

    #[test]
    fn saved_settings_load_back_unchanged() {
        let mut storage = MemoryStorage::default();
        let mut settings = Settings::default();
        settings.set_theme(AppTheme::DarkBlue);
        settings.set_zoom(1.5);
        settings.set_animations(false);

        settings.save(&mut storage);
        let loaded = Settings::load(Some(&storage));

        assert_eq!(loaded, settings);
    }

    #[test]
    fn missing_or_corrupt_settings_fall_back_to_defaults() {
        let mut corrupt = MemoryStorage::default();
        corrupt.set_string_value("not ron at all");

        assert_eq!(Settings::load(None), Settings::default());
        assert_eq!(
            Settings::load(Some(&MemoryStorage::default())),
            Settings::default()
        );
        assert_eq!(Settings::load(Some(&corrupt)), Settings::default());
    }

    #[test]
    fn out_of_range_saved_zoom_is_clamped() {
        let mut storage = MemoryStorage::default();
        storage.set_string_value("(theme: Gray, zoom: 40.0)");

        let loaded = Settings::load(Some(&storage));

        assert_eq!(loaded.theme(), AppTheme::Gray);
        assert!((loaded.zoom() - MAX_ZOOM).abs() < f32::EPSILON);
    }

    #[test]
    fn turning_animations_off_zeroes_the_animation_time() {
        let ctx = egui::Context::default();
        let mut settings = Settings::default();

        settings.set_animations(false);
        settings.apply_animations(&ctx);
        assert!(ctx.global_style().animation_time.abs() < f32::EPSILON);
        settings.set_animations(true);
        settings.apply_animations(&ctx);

        assert!(ctx.global_style().animation_time > 0.0);
    }

    #[test]
    fn clamp_zoom_handles_extremes_and_nan() {
        assert!((clamp_zoom(0.1) - MIN_ZOOM).abs() < f32::EPSILON);
        assert!((clamp_zoom(1.25) - 1.25).abs() < f32::EPSILON);
        assert!((clamp_zoom(f32::NAN) - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn each_theme_sets_matching_light_or_dark_mode() {
        let ctx = egui::Context::default();
        for theme in AppTheme::ALL {
            theme.apply(&ctx);

            let dark_mode = ctx.global_style().visuals.dark_mode;

            assert_eq!(dark_mode, theme != AppTheme::Light, "{}", theme.name());
        }
    }

    impl MemoryStorage {
        fn set_string_value(&mut self, value: &str) {
            eframe::Storage::set_string(self, STORAGE_KEY, value.to_owned());
        }
    }
}
