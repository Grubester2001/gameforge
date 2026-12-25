//! Fonts beyond egui's built-in ones: the kanji written on the Shogi pieces.
//!
//! egui's fonts cover Latin text only, so the sixteen kanji of a Shogi set come from a
//! subset of Noto Serif JP (SIL Open Font License; see `assets/fonts/OFL.txt`), a few
//! kilobytes embedded in the executable.

use std::sync::Arc;

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily};

/// The font's name among egui's fonts.
const SHOGI_KANJI: &str = "shogi-kanji";

/// The subset font file. `include_bytes!` copies the file into the program at compile
/// time, so nothing is read from disk at run time.
const SHOGI_KANJI_DATA: &[u8] = include_bytes!("../../../assets/fonts/shogi-kanji.otf");

/// egui's default fonts with the Shogi kanji added as a fallback for proportional text,
/// so any label or painter can write them.
#[must_use]
pub fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        SHOGI_KANJI.to_owned(),
        Arc::new(FontData::from_static(SHOGI_KANJI_DATA)),
    );
    // Fallbacks are tried in order, so the kanji font only supplies what the others lack.
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .push(SHOGI_KANJI.to_owned());
    fonts
}

/// Put [`definitions`] into effect in `ctx`.
pub fn install(ctx: &Context) {
    ctx.set_fonts(definitions());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kanji_font_is_a_proportional_fallback() {
        let fonts = definitions();

        let proportional = &fonts.families[&FontFamily::Proportional];
        assert_eq!(proportional.last().map(String::as_str), Some(SHOGI_KANJI));
        assert!(proportional.len() > 1, "the default fonts come first");
        assert!(fonts.font_data.contains_key(SHOGI_KANJI));
    }

    #[test]
    fn installed_fonts_lay_out_every_shogi_kanji() {
        use gameforge_core::shogi::{GOTE, Kind, SENTE};

        let mut harness = egui_kittest::Harness::new_ui(|_| {});
        install(&harness.ctx);
        // Fonts are loaded at the start of a frame.
        harness.run();
        let ctx = &harness.ctx;
        let kinds = [
            Kind::Pawn,
            Kind::Lance,
            Kind::Knight,
            Kind::Silver,
            Kind::Gold,
            Kind::Bishop,
            Kind::Rook,
            Kind::King,
            Kind::Tokin,
            Kind::PromotedLance,
            Kind::PromotedKnight,
            Kind::PromotedSilver,
            Kind::Horse,
            Kind::Dragon,
        ];
        let kanji: String = kinds
            .iter()
            .flat_map(|kind| [kind.kanji(SENTE), kind.kanji(GOTE)])
            .collect();
        let font = eframe::egui::FontId::proportional(20.0);

        let missing: Vec<char> = ctx.fonts_mut(|fonts| {
            kanji
                .chars()
                .filter(|&c| !fonts.has_glyph(&font, c))
                .collect()
        });

        assert!(missing.is_empty(), "no glyph for {missing:?}");
    }
}
