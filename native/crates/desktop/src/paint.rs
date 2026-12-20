//! Turns a cell's look (protocol colours and attributes) into what Iced draws.

use crate::theme::Palette;
use crate::xterm::{ansi16, cube_or_grey};
use dawsha_core::style::{Color as Term, Look, BOLD, DIM, INVERSE, ITALIC, STRIKE, UNDERLINE};
use iced::{font, Color, Font};

/// How one run of characters is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub fg: Color,
    /// None leaves the pane's own background showing.
    pub bg: Option<Color>,
    pub font: Font,
    pub underline: bool,
    pub strike: bool,
}

/// Resolves a look against the theme: default colours come from the palette, indexes 0-15 from
/// the theme's ANSI colours, 16-255 from the xterm table.
pub fn paint(look: Look, p: &Palette, dark: bool) -> Paint {
    let fg = resolve(look.fg, dark).unwrap_or(p.term_fg);
    let bg = resolve(look.bg, dark);
    let (fg, bg) = if look.flags & INVERSE != 0 {
        (bg.unwrap_or(p.well), Some(fg))
    } else {
        (fg, bg)
    };
    let fg = if look.flags & DIM != 0 {
        Color {
            a: fg.a * 0.6,
            ..fg
        }
    } else {
        fg
    };
    let font = Font {
        weight: if look.flags & BOLD != 0 {
            font::Weight::Bold
        } else {
            font::Weight::Normal
        },
        style: if look.flags & ITALIC != 0 {
            font::Style::Italic
        } else {
            font::Style::Normal
        },
        ..Font::MONOSPACE
    };
    Paint {
        fg,
        bg,
        font,
        underline: look.flags & UNDERLINE != 0,
        strike: look.flags & STRIKE != 0,
    }
}

fn resolve(color: Term, dark: bool) -> Option<Color> {
    let rgb = match color {
        Term::Default => return None,
        Term::Rgb(r, g, b) => (r, g, b),
        Term::Indexed(i) => ansi16(i, dark).or_else(|| cube_or_grey(i))?,
    };
    Some(Color::from_rgb8(rgb.0, rgb.1, rgb.2))
}
