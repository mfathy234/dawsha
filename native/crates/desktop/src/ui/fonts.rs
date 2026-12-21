//! The typefaces the Electron app uses, bundled as static weights: Geist for the interface,
//! JetBrains Mono for code and terminals, and Dawsha Arabic (IBM Plex Sans Arabic) for Arabic text.

use iced::font::{Family, Weight};
use iced::Font;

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
];

/// Interface text, regular weight. The window's default font.
pub const UI: Font = Font::with_name("Geist");
/// Interface text, medium weight (labels, active tabs, buttons).
pub const UI_MEDIUM: Font = Font {
    weight: Weight::Medium,
    ..UI
};
/// Interface text, semibold (titles).
pub const UI_SEMI: Font = Font {
    weight: Weight::Semibold,
    ..UI
};
/// Code, paths, numbers and terminals.
pub const MONO: Font = Font {
    family: Family::Name("JetBrains Mono"),
    ..Font::MONOSPACE
};
/// The terminal grid. The cell size is measured with this font, so the grid and its painted runs
/// (`paint.rs`) must both use it.
pub const TERMINAL: Font = Font::MONOSPACE;
/// Arabic interface text.
pub const ARABIC: Font = Font::with_name("Dawsha Arabic");
