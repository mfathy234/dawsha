//! Bundled typefaces and process-wide choices used by every design-system text component.

use iced::font::{Family, Weight};
use iced::Font;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};

/// Every bundled font file, loaded into the window at start.
pub const FILES: &[&[u8]] = &[
    include_bytes!("../../assets/fonts/geist-400.ttf"),
    include_bytes!("../../assets/fonts/geist-500.ttf"),
    include_bytes!("../../assets/fonts/geist-600.ttf"),
    include_bytes!("../../assets/fonts/jetbrains-mono-400.ttf"),
    include_bytes!("../../assets/fonts/jetbrains-mono-500.ttf"),
    include_bytes!("../../assets/fonts/jetbrains-mono-600.ttf"),
    include_bytes!("../../assets/fonts/dawsha-arabic-400.ttf"),
    include_bytes!("../../assets/fonts/dawsha-arabic-500.ttf"),
    include_bytes!("../../assets/fonts/dawsha-arabic-600.ttf"),
    include_bytes!("../../assets/fonts/patrick-hand-400.ttf"),
    include_bytes!("../../assets/fonts/gochi-hand-400.ttf"),
    include_bytes!("../../assets/fonts/permanent-marker-400.ttf"),
    include_bytes!("../../assets/fonts/dawsha-hand-mono-400.ttf"),
    include_bytes!("../../assets/fonts/dawsha-hand-mono-700.ttf"),
];

/// The optional family names selected in Settings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FontChoice {
    /// Interface family, with `None` selecting Geist.
    pub ui: Option<String>,
    /// Code and terminal family, with `None` selecting the shipped terminal default.
    pub code: Option<String>,
    /// Arabic family, with `None` selecting Dawsha Arabic.
    pub arabic: Option<String>,
}

/// The font setting targeted by a menu or update message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontSlot {
    /// Interface text.
    Interface,
    /// Code and terminal text.
    Code,
    /// Arabic text.
    Arabic,
}

impl FontSlot {
    /// The shipped family name for this setting.
    pub const fn default_name(self) -> &'static str {
        match self {
            Self::Interface => "Geist",
            Self::Code => "JetBrains Mono",
            Self::Arabic => "Dawsha Arabic",
        }
    }
}

/// The current choice as interned names, so reading it on every frame copies nothing.
#[derive(Debug, Clone, Copy, Default)]
struct Current {
    ui: Option<&'static str>,
    code: Option<&'static str>,
    arabic: Option<&'static str>,
}

static CHOICE: RwLock<Current> = RwLock::new(Current {
    ui: None,
    code: None,
    arabic: None,
});
static NAMES: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();

fn choice() -> Current {
    match CHOICE.read() {
        Ok(value) => *value,
        Err(poisoned) => *poisoned.into_inner(),
    }
}

/// Sets all three process-wide choices at once.
pub fn set_choice(choice: FontChoice) {
    let pick = |name: Option<String>| name.filter(|n| !n.trim().is_empty()).map(|n| intern(&n));
    let current = Current {
        ui: pick(choice.ui),
        code: pick(choice.code),
        arabic: pick(choice.arabic),
    };
    match CHOICE.write() {
        Ok(mut value) => *value = current,
        Err(poisoned) => *poisoned.into_inner() = current,
    }
}

/// Interns a family name so each distinct name is leaked at most once for iced's static API.
pub fn intern(name: &str) -> &'static str {
    let cache = NAMES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = match cache.lock() {
        Ok(value) => value,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(found) = cache.get(name) {
        return found;
    }
    let stored = Box::leak(name.to_string().into_boxed_str());
    cache.insert(name.to_string(), stored);
    stored
}

fn named(name: &str) -> Font {
    Font::with_name(intern(name))
}

/// Interface text, regular weight: the pen of a handwritten theme, the selected family, or Geist.
pub fn ui() -> Font {
    pen().unwrap_or_else(printed)
}

/// Interface text in print on every theme: long texts that are read, data, and what leaves the window.
pub fn printed() -> Font {
    named(choice().ui.unwrap_or("Geist"))
}

/// [`printed`] in the medium weight.
pub fn printed_medium() -> Font {
    Font {
        weight: Weight::Medium,
        ..printed()
    }
}

/// What small words are written with on Notebook, Chalkboard and Cork board. A family picked in Settings goes first.
/// The marker of Cork board's titles is too thick for them, so its notes are written with a pen.
fn pen() -> Option<Font> {
    let hand = super::paper::pen().filter(|_| choice().ui.is_none())?;
    Some(named(match face(hand) {
        // The marker is too heavy for small words.
        MARKER => NEAT,
        face => face,
    }))
}

const NEAT: &str = "Patrick Hand";
const ROUND: &str = "Gochi Hand";
const MARKER: &str = "Permanent Marker";

/// The face titles are written in.
fn face((stuff, pen): (super::paper::Stuff, crate::theme::lantern::Pen)) -> &'static str {
    use super::paper::Stuff;
    use crate::theme::lantern::Pen;
    match (pen, stuff) {
        (Pen::Neat, _) | (_, Stuff::Paper) if pen != Pen::Round => NEAT,
        (Pen::Round, _) | (_, Stuff::Slate) => ROUND,
        _ => MARKER,
    }
}

/// How large that face is written for its size: some are small and some are heavy.
pub fn hand_share() -> f32 {
    match super::paper::pen().map(face) {
        Some(ROUND) => 1.12,
        Some(MARKER) => 0.86,
        _ => 1.0,
    }
}

/// `size` for words in [`ui`]: a pen writes smaller than print of the same size.
pub fn penned(size: f32) -> f32 {
    match pen() {
        Some(_) => (size * PEN).round(),
        None => size,
    }
}

const PEN: f32 = 1.2;

/// Interface text, medium weight, using the selected family or Geist.
pub fn ui_medium() -> Font {
    // A pen has one weight.
    pen().unwrap_or_else(printed_medium)
}

/// Interface text, semibold weight, using the selected family or Geist.
pub fn ui_semi() -> Font {
    pen().unwrap_or(Font {
        weight: Weight::Semibold,
        ..printed()
    })
}

/// Code, paths and numbers using the selected family or JetBrains Mono.
pub fn mono() -> Font {
    named(choice().code.unwrap_or("JetBrains Mono"))
}

/// The handwritten titles of Notebook, Chalkboard and Cork board; each face has one weight.
pub fn hand() -> Font {
    super::paper::pen().map_or_else(ui_semi, |hand| named(face(hand)))
}

/// How wide a cell of the handwritten terminal face is, against its size.
pub const HAND_ADVANCE: f32 = 0.62;

/// Terminal grid font: Notebook's handwriting where it was asked for, the selected family, else Dawsha 1's own.
pub fn terminal() -> Font {
    if super::paper::handwritten() {
        return named("Dawsha Hand Mono");
    }
    named(
        choice()
            .code
            .unwrap_or_else(super::glyph_fonts::terminal_family),
    )
}

/// Arabic interface text using the selected family or Dawsha Arabic.
pub fn arabic() -> Font {
    // The bundled file's family name is "Dawsha Arabic".
    named(choice().arabic.unwrap_or("Dawsha Arabic"))
}

/// Turns a family name into an iced named font.
pub fn named_font(name: &str) -> Font {
    Font {
        family: Family::Name(intern(name)),
        ..Font::default()
    }
}

/// Keeps a font's weight and style while replacing its family.
pub fn with_family(font: Font, family: Font) -> Font {
    Font {
        family: family.family,
        ..font
    }
}
