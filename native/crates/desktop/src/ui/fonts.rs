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
    include_bytes!("../../assets/fonts/dawsha-news-400.ttf"),
    include_bytes!("../../assets/fonts/dawsha-news-500.ttf"),
    include_bytes!("../../assets/fonts/dawsha-news-600.ttf"),
    include_bytes!("../../assets/fonts/dawsha-news-400-italic.ttf"),
    include_bytes!("../../assets/fonts/dawsha-news-caps.ttf"),
    include_bytes!("../../assets/fonts/dawsha-headline.ttf"),
    include_bytes!("../../assets/fonts/dawsha-pixel.ttf"),
    include_bytes!("../../assets/fonts/dawsha-pixel-caps.ttf"),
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
    let hand = small()?;
    Some(named(match face(hand) {
        // The marker is too heavy for small words.
        MARKER => NEAT,
        HEADLINE => NEWS,
        face => face,
    }))
}

/// The pen of small words: none where a family was picked in Settings.
fn small() -> Option<(super::paper::Stuff, crate::theme::lantern::Pen)> {
    super::paper::pen().filter(|_| choice().ui.is_none())
}

const NEWS: &str = "Dawsha News";
const HEADLINE: &str = "Dawsha Headline";
const PIXEL: &str = "Dawsha Pixel";

/// Size, line height and font of `role` where a theme sets its own type.
pub(super) fn set_type(role: super::typo::Role) -> Option<(f32, f32, Font)> {
    use super::paper::Stuff;
    let (stuff, _) = super::paper::pen()?;
    let large = match stuff {
        Stuff::News => headline(role),
        Stuff::Pixel => pixel_title(role),
        _ => return None,
    };
    if large.is_some() || small().is_none() {
        return large;
    }
    match stuff {
        Stuff::News => news(role),
        _ => pixel(role),
    }
}

fn headline(role: super::typo::Role) -> Option<(f32, f32, Font)> {
    use super::typo::Role;
    let (size, line) = match role {
        Role::MetricXl => (42.0, 40.0),
        Role::Hero => (36.0, 40.0),
        Role::Display => (32.0, 40.0),
        Role::PageTitle => (26.0, 28.0),
        Role::DialogTitle => (21.0, 24.0),
        Role::Head | Role::SectionTitle => (20.0, 20.0),
        _ => return None,
    };
    Some((size, line, named(HEADLINE)))
}

fn news(role: super::typo::Role) -> Option<(f32, f32, Font)> {
    use super::typo::Role;
    let weighed = |weight| Font {
        weight,
        ..named(NEWS)
    };
    let caps = named("Dawsha News Caps");
    Some(match role {
        Role::Body | Role::Nav => (15.0, 20.0, named(NEWS)),
        Role::Label => (15.0, 20.0, weighed(Weight::Medium)),
        Role::CardTitle | Role::Name => (16.0, 20.0, weighed(Weight::Semibold)),
        Role::Secondary => (14.0, 16.0, named(NEWS)),
        Role::Caption => (12.0, 14.0, weighed(Weight::Medium)),
        Role::Action => (15.0, 20.0, caps),
        Role::Tab => (12.0, 14.0, caps),
        _ => return None,
    })
}

/// The pixel face is sharp at 17 and 34 px only.
fn pixel_title(role: super::typo::Role) -> Option<(f32, f32, Font)> {
    use super::typo::Role;
    let caps = named("Dawsha Pixel Caps");
    Some(match role {
        Role::MetricXl | Role::Hero => (34.0, 40.0, named(PIXEL)),
        Role::Display => (34.0, 32.0, named(PIXEL)),
        Role::PageTitle => (34.0, 28.0, named(PIXEL)),
        Role::DialogTitle => (17.0, 24.0, caps),
        Role::Head | Role::SectionTitle => (17.0, 20.0, caps),
        _ => return None,
    })
}

fn pixel(role: super::typo::Role) -> Option<(f32, f32, Font)> {
    use super::typo::Role;
    let line = match role {
        Role::Mono | Role::MonoSm => return None,
        Role::Secondary => 16.0,
        Role::Caption | Role::Tab => 14.0,
        _ => 20.0,
    };
    Some((17.0, line, named(PIXEL)))
}

/// The slanted face for `words` on Front page; Arabic has no slanted letters.
pub fn slanted_for(words: &str) -> Option<Font> {
    slanted().filter(|_| words.chars().all(|c| c < '\u{370}'))
}

/// The slanted face of Front page.
pub fn slanted() -> Option<Font> {
    use super::paper::Stuff;
    small().filter(|(stuff, _)| *stuff == Stuff::News)?;
    Some(Font {
        style: iced::font::Style::Italic,
        ..named(NEWS)
    })
}

const NEAT: &str = "Patrick Hand";
const ROUND: &str = "Gochi Hand";
const MARKER: &str = "Permanent Marker";

/// The face titles are written in.
fn face((stuff, pen): (super::paper::Stuff, crate::theme::lantern::Pen)) -> &'static str {
    use super::paper::Stuff;
    use crate::theme::lantern::Pen;
    match (pen, stuff) {
        (_, Stuff::News) => HEADLINE,
        (_, Stuff::Pixel) => PIXEL,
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
        None => size,
        Some(_) => match super::paper::stuff() {
            Some(super::paper::Stuff::News) => (size * 1.12).round(),
            Some(super::paper::Stuff::Pixel) if size < 24.0 => 17.0,
            Some(super::paper::Stuff::Pixel) => 34.0,
            _ => (size * PEN).round(),
        },
    }
}

const PEN: f32 = 1.2;

/// Interface text, medium weight, using the selected family or Geist.
pub fn ui_medium() -> Font {
    weighed(Weight::Medium)
}

/// Interface text, semibold weight, using the selected family or Geist.
pub fn ui_semi() -> Font {
    weighed(Weight::Semibold)
}

/// A pen has one weight; print and Front page have all.
fn weighed(weight: Weight) -> Font {
    let print = |font: Font| Font { weight, ..font };
    match pen() {
        Some(font) if font.family == Family::Name(NEWS) => print(font),
        Some(font) => font,
        None => print(printed()),
    }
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
