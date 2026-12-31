//! Which installed typeface draws each terminal character. The text library searches every installed font again
//! each time a row with a missing symbol or weight changes, so the answers are found once here and kept.

use dawsha_terminal::screen::is_wide;
use iced::advanced::graphics::text::{cosmic_text::fontdb, font_system, Version};
use iced::font::{Family, Style, Weight};
use iced::Font;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// The terminal's families, the first installed one wins; the second is bundled.
const TERMINAL: [&str; 2] = ["JetBrainsMono Nerd Font", "JetBrains Mono"];
/// Where a symbol the terminal's font lacks is looked for first, then in any fixed-width font.
const FIXED: [&str; 5] = [
    TERMINAL[0],
    TERMINAL[1],
    "Cascadia Mono",
    "Consolas",
    "Menlo",
];
/// Where it is looked for after that. Only STIX has the media symbols on macOS.
const SYMBOLS: [&str; 5] = [
    "Segoe UI Symbol",
    "Segoe UI Emoji",
    "Apple Symbols",
    "STIX Two Math",
    "Apple Color Emoji",
];
/// The fonts that draw pictures.
const EMOJI: [&str; 2] = [SYMBOLS[1], SYMBOLS[4]];
/// From here on characters are pictures, which the emoji font draws best.
const PICTURES: char = '\u{1F000}';

#[derive(Default)]
struct Known {
    /// The state of the font list the answers belong to.
    version: Option<Version>,
    terminal: Option<&'static str>,
    settled: HashMap<Font, Font>,
    /// The font for a character another font lacks; `None` when that font has it, or none does.
    borrowed: HashMap<(Font, char), Option<(Font, f32)>>,
}

static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

/// The answers so far, emptied when a font was loaded since.
fn known() -> MutexGuard<'static, Known> {
    let version = font_system()
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .version();
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if known.version != Some(version) {
        *known = Known {
            version: Some(version),
            ..Known::default()
        };
    }
    known
}

fn with_fonts<T>(read: impl FnOnce(&fontdb::Database) -> T) -> T {
    let mut system = font_system()
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    read(system.raw().db())
}

fn is_named(face: &fontdb::FaceInfo, family: &str) -> bool {
    face.families.iter().any(|(name, _)| name == family)
}

/// The family terminals use when none is chosen in Settings.
pub fn terminal_family() -> &'static str {
    let mut known = known();
    known.terminal.get_or_insert_with(|| {
        with_fonts(|fonts| {
            TERMINAL
                .into_iter()
                .find(|family| fonts.faces().any(|face| is_named(face, family)))
                .unwrap_or(TERMINAL[1])
        })
    })
}

/// `font` with the nearest weight its family really has.
pub fn settled(font: Font) -> Font {
    let Family::Name(family) = font.family else {
        return font;
    };
    *known().settled.entry(font).or_insert_with(|| {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            weight: fontdb::Weight(number(font.weight)),
            stretch: fontdb::Stretch::Normal,
            style: match font.style {
                Style::Normal => fontdb::Style::Normal,
                Style::Italic => fontdb::Style::Italic,
                Style::Oblique => fontdb::Style::Oblique,
            },
        };
        let weight = with_fonts(|fonts| Some(fonts.face(fonts.query(&query)?)?.weight.0));
        Font {
            weight: weight.map_or(font.weight, named),
            ..font
        }
    })
}

/// Cuts `text` into the parts drawn with `base` and those that need another font, each with the share of the text's
/// size it is drawn at: a borrowed symbol wider than its cells is made smaller, or it would push the rest of its row. One before a space
/// keeps its size and takes the room from that space.
pub fn parts(text: &str, base: Font) -> Vec<(String, Font, f32)> {
    let base = settled(base);
    if text.is_ascii() {
        return vec![(text.to_string(), base, 1.0)];
    }
    let mut known = known();
    let mut parts: Vec<(String, Font, f32)> = Vec::new();
    let mut letters = text.chars().peekable();
    // What the symbol before leaves of the space after it.
    let mut left: Option<f32> = None;
    while let Some(c) = letters.next() {
        let (font, share) = if c.is_ascii() {
            (base, left.take().unwrap_or(1.0))
        } else if joins(c) {
            parts
                .last()
                .map_or((base, 1.0), |(_, font, share)| (*font, *share))
        } else {
            known
                .borrowed
                .entry((base, c))
                .or_insert_with(|| borrow(c, base))
                .unwrap_or((base, 1.0))
        };
        // Up to one more cell can be spilled into: a share of a half is two cells wide.
        let spills = share > 0.55 && share < 1.0 && !c.is_ascii() && !joins(c);
        let share = if spills && letters.peek() == Some(&' ') && !is_wide(c) {
            left = Some(2.0 - 1.0 / share);
            1.0
        } else {
            share
        };
        match parts.last_mut() {
            Some((part, last, size)) if *last == font && *size == share => part.push(c),
            _ => parts.push((c.to_string(), font, share)),
        }
    }
    parts
}

/// Marks and joiners that belong to the character before them.
fn joins(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36F}' | '\u{200B}'..='\u{200F}' | '\u{2060}'..='\u{2069}'
        | '\u{20D0}'..='\u{20FF}' | '\u{FE00}'..='\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}')
}

/// How wide a font draws `c`, against its size.
fn advance(fonts: &fontdb::Database, face: &fontdb::FaceInfo, c: char) -> Option<f32> {
    fonts.with_face_data(face.id, |data, index| {
        let font = ttf_parser::Face::parse(data, index).ok()?;
        let wide = font.glyph_hor_advance(font.glyph_index(c)?)?;
        Some(f32::from(wide) / f32::from(font.units_per_em()))
    })?
}

fn borrow(c: char, base: Font) -> Option<(Font, f32)> {
    let Family::Name(own) = base.family else {
        return None;
    };
    with_fonts(|fonts| {
        let has = |face: &fontdb::FaceInfo| {
            fonts
                .with_face_data(face.id, |data, index| {
                    ttf_parser::Face::parse(data, index)
                        .is_ok_and(|font| font.glyph_index(c).is_some())
                })
                .unwrap_or(false)
        };
        let upright = |face: &&fontdb::FaceInfo| {
            face.weight == fontdb::Weight::NORMAL
                && face.style == fontdb::Style::Normal
                && face.stretch == fontdb::Stretch::Normal
        };
        if fonts.faces().any(|face| is_named(face, own) && has(face)) {
            return None;
        }
        let of = |family: &str| {
            fonts
                .faces()
                .filter(upright)
                .find(|face| is_named(face, family) && has(face))
        };
        let picture = (c >= PICTURES)
            .then(|| EMOJI.into_iter().find_map(of))
            .flatten();
        let face = picture
            .or_else(|| FIXED.into_iter().find_map(of))
            .or_else(|| {
                fonts
                    .faces()
                    .filter(upright)
                    .find(|face| face.monospaced && has(face))
            })
            .or_else(|| SYMBOLS.into_iter().find_map(of))
            .or_else(|| fonts.faces().filter(upright).find(|face| has(face)))?;
        let (name, _) = face.families.first()?;
        let cell = fonts
            .faces()
            .find(|face| is_named(face, own))
            .and_then(|face| advance(fonts, face, 'M'));
        let cells = if is_wide(c) { 2.0 } else { 1.0 };
        let share = match (cell, advance(fonts, face, c)) {
            (Some(cell), Some(wide)) if wide > cell * cells => cell * cells / wide,
            _ => 1.0,
        };
        Some((Font::with_name(super::fonts::intern(name)), share))
    })
}

const WEIGHTS: [(Weight, u16); 9] = [
    (Weight::Thin, 100),
    (Weight::ExtraLight, 200),
    (Weight::Light, 300),
    (Weight::Normal, 400),
    (Weight::Medium, 500),
    (Weight::Semibold, 600),
    (Weight::Bold, 700),
    (Weight::ExtraBold, 800),
    (Weight::Black, 900),
];

fn number(weight: Weight) -> u16 {
    WEIGHTS
        .iter()
        .find(|(name, _)| *name == weight)
        .map_or(400, |(_, number)| *number)
}

fn named(number: u16) -> Weight {
    WEIGHTS
        .iter()
        .min_by_key(|(_, of)| of.abs_diff(number))
        .map_or(Weight::Normal, |(name, _)| *name)
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// The symbols Claude Code draws that the bundled font lacks.
    #[test]
    fn agent_symbols_come_from_a_mac_font_that_has_them() {
        for symbol in ['\u{23F5}', '\u{23FA}'] {
            let (font, _) = borrow(symbol, Font::with_name(TERMINAL[1])).expect("a font");
            assert_eq!(font.family, Family::Name("STIX Two Math"), "{symbol}");
        }
    }
}
