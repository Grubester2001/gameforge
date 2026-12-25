//! Cosmetic choices from Settings: the card back, the board theme and the Shogi pieces.
//!
//! The chosen [`Look`] is kept in egui's context (its shared data store), so any painter
//! can read it, much like egui's own visuals, without passing it through every game.

use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};

/// The design on the back of face-down cards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardBack {
    #[default]
    Navy,
    Crimson,
    Forest,
    Charcoal,
}

impl CardBack {
    /// Every card back, in the order Settings lists them.
    pub const ALL: [Self; 4] = [Self::Navy, Self::Crimson, Self::Forest, Self::Charcoal];

    /// Display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Navy => "Navy",
            Self::Crimson => "Crimson",
            Self::Forest => "Forest",
            Self::Charcoal => "Charcoal",
        }
    }

    /// The panel color and the lattice color drawn over it.
    #[must_use]
    pub const fn colors(self) -> (Color32, Color32) {
        match self {
            Self::Navy => (
                Color32::from_rgb(34, 64, 128),
                Color32::from_rgb(70, 104, 176),
            ),
            Self::Crimson => (
                Color32::from_rgb(130, 30, 40),
                Color32::from_rgb(180, 70, 80),
            ),
            Self::Forest => (
                Color32::from_rgb(28, 96, 60),
                Color32::from_rgb(70, 146, 104),
            ),
            Self::Charcoal => (
                Color32::from_rgb(44, 44, 50),
                Color32::from_rgb(96, 96, 108),
            ),
        }
    }
}

/// The square colors of the Chess and Checkers boards.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardTheme {
    /// Each game's own wood tones.
    #[default]
    Wood,
    /// Cream and green, as on tournament boards.
    Tournament,
    Slate,
    Stone,
}

impl BoardTheme {
    /// Every board theme, in the order Settings lists them.
    pub const ALL: [Self; 4] = [Self::Wood, Self::Tournament, Self::Slate, Self::Stone];

    /// Display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Wood => "Wood",
            Self::Tournament => "Tournament",
            Self::Slate => "Slate",
            Self::Stone => "Stone",
        }
    }

    /// The light and dark square colors, given the game's own wood colors.
    #[must_use]
    pub const fn squares(self, wood: (Color32, Color32)) -> (Color32, Color32) {
        match self {
            Self::Wood => wood,
            Self::Tournament => (
                Color32::from_rgb(238, 238, 210),
                Color32::from_rgb(118, 150, 86),
            ),
            Self::Slate => (
                Color32::from_rgb(222, 227, 230),
                Color32::from_rgb(120, 150, 176),
            ),
            Self::Stone => (
                Color32::from_rgb(210, 210, 210),
                Color32::from_rgb(128, 128, 132),
            ),
        }
    }
}

/// What is written on the Shogi pieces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShogiPieces {
    /// The kanji of a traditional set with a small English name below, for learning.
    #[default]
    Both,
    /// The kanji alone, as on a traditional set.
    Japanese,
    /// The notation letter alone (P, L, N, S, G, B, R, K).
    English,
}

impl ShogiPieces {
    /// Every choice, in the order Settings lists them.
    pub const ALL: [Self; 3] = [Self::English, Self::Japanese, Self::Both];

    /// Display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::English => "English",
            Self::Japanese => "Japanese",
            Self::Both => "Japanese with English",
        }
    }
}

/// Okabe and Ito's colors, chosen to stay distinct under the common kinds of color
/// blindness; used in place of the usual colors when [`Look::color_blind`] is on.
pub mod okabe_ito {
    use eframe::egui::Color32;

    /// Orange.
    pub const ORANGE: Color32 = Color32::from_rgb(230, 159, 0);
    /// Sky blue.
    pub const SKY_BLUE: Color32 = Color32::from_rgb(86, 180, 233);
    /// Bluish green.
    pub const BLUISH_GREEN: Color32 = Color32::from_rgb(0, 158, 115);
    /// Yellow.
    pub const YELLOW: Color32 = Color32::from_rgb(240, 228, 66);
    /// Blue.
    pub const BLUE: Color32 = Color32::from_rgb(0, 114, 178);
    /// Vermilion, a red leaning to orange.
    pub const VERMILION: Color32 = Color32::from_rgb(213, 94, 0);
    /// Reddish purple.
    pub const REDDISH_PURPLE: Color32 = Color32::from_rgb(204, 121, 167);
}

/// The cosmetic choices in effect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
// Settings saved before a field existed read it as its default.
#[serde(default)]
pub struct Look {
    /// The back of face-down cards.
    pub card_back: CardBack,
    /// The Chess and Checkers square colors.
    pub board: BoardTheme,
    /// What is written on the Shogi pieces.
    pub shogi: ShogiPieces,
    /// Colors that people with color blindness can tell apart: a four-color deck, and
    /// [`okabe_ito`] colors for Code Breaker pegs and Minesweeper numbers.
    pub color_blind: bool,
}

impl Look {
    /// The key of the look in egui's data store.
    fn id() -> egui::Id {
        egui::Id::unique("gameforge_look")
    }

    /// The look in effect in `ctx`; the default until [`Self::install`] is called.
    #[must_use]
    pub fn of(ctx: &egui::Context) -> Self {
        ctx.data(|data| data.get_temp(Self::id()))
            .unwrap_or_default()
    }

    /// Put this look into effect in `ctx`.
    pub fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|data| data.insert_temp(Self::id(), self));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_look_is_read_back_and_defaults_before() {
        let ctx = egui::Context::default();
        assert_eq!(Look::of(&ctx), Look::default());
        let look = Look {
            card_back: CardBack::Crimson,
            board: BoardTheme::Slate,
            shogi: ShogiPieces::English,
            color_blind: true,
        };

        look.install(&ctx);

        assert_eq!(Look::of(&ctx), look);
    }

    #[test]
    fn looks_saved_before_shogi_pieces_read_the_kanji_with_english() -> anyhow::Result<()> {
        let old: Look = ron::from_str("(card_back: Forest, board: Stone, color_blind: false)")?;

        assert_eq!(old.shogi, ShogiPieces::Both);
        assert_eq!(old.card_back, CardBack::Forest);
        Ok(())
    }

    #[test]
    fn wood_keeps_the_games_own_colors() {
        let wood = (Color32::WHITE, Color32::BLACK);

        assert_eq!(BoardTheme::Wood.squares(wood), wood);
        assert_ne!(BoardTheme::Tournament.squares(wood), wood);
    }
}
