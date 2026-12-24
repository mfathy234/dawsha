//! Turns a cell's look (protocol colours and attributes) into what Iced draws.

pub mod contrast;

use crate::theme::Palette;
use crate::xterm::cube_or_grey;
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
/// the theme's ANSI colours, 16-255 from the xterm table. `text` is what is drawn in it, kept readable on its ground.
pub fn paint(look: Look, p: &Palette, dark: bool, text: &str) -> Paint {
    let fg = resolve(look.fg, p).unwrap_or(p.term_fg);
    let bg = resolve(look.bg, p);
    let (fg, bg) = if look.flags & INVERSE != 0 {
        (bg.unwrap_or(p.well), Some(fg))
    } else {
        (fg, bg.map(|bg| quieted(bg, p, dark)))
    };
    let fg = if contrast::drawn(text) {
        fg
    } else {
        let ground = bg.unwrap_or(p.terminal.background);
        contrast::readable(fg, ground, dark, look.flags & DIM != 0)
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
        ..crate::ui::fonts::terminal()
    };
    Paint {
        fg,
        bg,
        font,
        underline: look.flags & UNDERLINE != 0,
        strike: look.flags & STRIKE != 0,
    }
}

/// A program that cannot tell the theme is light prints its blocks on a near-grey dark ground, which shows as a slab;
/// they sit on the quiet surface instead. Coloured grounds, such as a diff's, keep their meaning.
fn quieted(bg: Color, p: &Palette, dark: bool) -> Color {
    let high = bg.r.max(bg.g).max(bg.b);
    let low = bg.r.min(bg.g).min(bg.b);
    if !dark && high <= 96.0 / 255.0 && high - low <= 20.0 / 255.0 {
        p.well
    } else {
        bg
    }
}

fn resolve(color: Term, p: &Palette) -> Option<Color> {
    let rgb = match color {
        Term::Default => return None,
        Term::Rgb(r, g, b) => (r, g, b),
        Term::Indexed(i @ 0..=15) => {
            let colors = [
                p.terminal.black,
                p.terminal.red,
                p.terminal.green,
                p.terminal.yellow,
                p.terminal.blue,
                p.terminal.magenta,
                p.terminal.cyan,
                p.terminal.white,
                p.terminal.bright_black,
                p.terminal.bright_red,
                p.terminal.bright_green,
                p.terminal.bright_yellow,
                p.terminal.bright_blue,
                p.terminal.bright_magenta,
                p.terminal.bright_cyan,
                p.terminal.bright_white,
            ];
            let color = colors[usize::from(i)];
            return Some(color);
        }
        Term::Indexed(i) => cube_or_grey(i)?,
    };
    Some(Color::from_rgb8(rgb.0, rgb.1, rgb.2))
}

/// The ground behind a find hit; the one being stepped on is the stronger.
pub fn found(dark: bool, current: bool) -> Color {
    let (r, g, b) = match (dark, current) {
        (true, false) => (0x4a, 0x3f, 0x1c),
        (true, true) => (0x9a, 0x7b, 0x1f),
        (false, false) => (0xf5, 0xe6, 0xb0),
        (false, true) => (0xf2, 0xc9, 0x4c),
    };
    Color::from_rgb8(r, g, b)
}
