//! Accent resolution for theme and terminal colors.

use super::{data::base, hex, Palette, TerminalPalette};
use crate::settings::{Accent, Theme};
use iced::Color;

/// The palette for a theme after the selected accent has been applied.
pub fn palette(theme: Theme, accent: Accent) -> Palette {
    if super::lantern::is_lantern(theme) {
        return super::lantern::palette(theme, super::lantern::Prefs::default(), false);
    }
    let mut p = base(theme);
    foundation(&mut p, theme);
    if accent == Accent::Ember {
        p.accent = hex(if theme.is_light() { 0xd9622b } else { 0xe2713a });
        let term_light = luminance(p.terminal.background) > 0.4;
        let cursor = hex(if term_light { 0xd9622b } else { 0xe2713a });
        paint_accent(&mut p, theme, cursor);
    }
    p
}

/// The released accent swatches: the id, the colour on dark themes and the one on light themes.
const SWATCHES: [(&str, u32, u32); 6] = [
    ("mint", 0x34d399, 0x007451),
    ("sky", 0x74b6ff, 0x1266ac),
    ("violet", 0xb59aff, 0x6947ae),
    ("amber", 0xf9b765, 0x915500),
    ("rose", 0xff859c, 0xac3452),
    ("teal", 0x54d5dc, 0x00727b),
];

/// `id` when it names a swatch, otherwise empty: the theme's own accent.
pub fn swatch_id(id: &str) -> &'static str {
    SWATCHES
        .iter()
        .find(|swatch| swatch.0 == id)
        .map_or("", |swatch| swatch.0)
}

/// `p` with the swatch `id` over the theme's accent, moved until it reads on every surface.
pub fn swatched(mut p: Palette, theme: Theme, id: &str) -> Palette {
    let Some(&(_, dark, light)) = SWATCHES.iter().find(|swatch| swatch.0 == id) else {
        return p;
    };
    let is_light = theme.is_light();
    let surfaces = [p.bg, p.chrome, p.surface, p.raised, p.pop, p.well];
    p.accent = readable(
        hex(if is_light { light } else { dark }),
        is_light,
        &surfaces,
    );
    let term_light = luminance(p.terminal.background) > 0.4;
    let cursor = hex(if term_light { light } else { dark });
    paint_accent(&mut p, theme, cursor);
    p
}

/// Carries a changed accent to the label over it, the done state and the terminal.
fn paint_accent(p: &mut Palette, theme: Theme, cursor: Color) {
    p.on_accent = ink_on(p.accent);
    if theme != Theme::DawshaCards {
        p.done = p.accent;
    }
    let term_light = luminance(p.terminal.background) > 0.4;
    p.terminal.cursor = readable(cursor, term_light, &[p.terminal.background]);
    p.selection = selection_for(p.terminal.cursor, p.terminal);
    p.terminal.selection = p.selection;
}

fn luminance(color: Color) -> f32 {
    let channel = |value: f32| {
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// `top` as it looks over `under`.
#[cfg(test)]
pub(crate) fn over(top: Color, under: Color) -> Color {
    let part = |a: f32, b: f32| a * top.a + b * (1.0 - top.a);
    Color::from_rgb(
        part(top.r, under.r),
        part(top.g, under.g),
        part(top.b, under.b),
    )
}

pub(crate) fn contrast(a: Color, b: Color) -> f32 {
    let (high, low) = if luminance(a) >= luminance(b) {
        (a, b)
    } else {
        (b, a)
    };
    (luminance(high) + 0.05) / (luminance(low) + 0.05)
}

fn readable(color: Color, light: bool, surfaces: &[Color]) -> Color {
    let target = if light { hex(0x000000) } else { hex(0xffffff) };
    for step in 0..=20 {
        let candidate = mix(color, target, step as f32 * 0.05);
        if surfaces
            .iter()
            .all(|surface| contrast(candidate, *surface) >= 4.5)
        {
            return candidate;
        }
    }
    target
}

fn ink_on(fill: Color) -> Color {
    let dark_ink = hex(0x07130f);
    let light_ink = hex(0xffffff);
    if contrast(dark_ink, fill) >= contrast(light_ink, fill) {
        dark_ink
    } else {
        light_ink
    }
}

pub(super) fn selection_for(cursor: Color, terminal: TerminalPalette) -> Color {
    for step in 0..8 {
        let share = 0.32 - step as f32 * 0.04;
        if share <= 0.04 {
            break;
        }
        let candidate = mix(terminal.background, cursor, share);
        if contrast(terminal.foreground, candidate) >= 4.5 {
            return candidate;
        }
    }
    terminal.selection
}

fn mix(from: Color, to: Color, amount: f32) -> Color {
    Color::from_rgb(
        from.r + (to.r - from.r) * amount,
        from.g + (to.g - from.g) * amount,
        from.b + (to.b - from.b) * amount,
    )
}

fn alpha(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

/// The values Dawsha 1 applies at run time over its stylesheet: the default dark and
/// Daylight foundations, the border-derived lines, and secondary text used for tertiary text.
fn foundation(p: &mut Palette, theme: Theme) {
    let light = theme.is_light();
    let border = match theme {
        Theme::GridDark => {
            set_app(
                p,
                [
                    0x121419, 0x16191f, 0x1b1f26, 0x20252d, 0x272d37, 0x0f1115, 0xe8ebf1, 0xaab3c3,
                    0x34d399, 0x04261b, 0xff8080,
                ],
            );
            let t = &mut p.terminal;
            t.background = hex(0x0f1115);
            t.foreground = hex(0xd9dee8);
            t.cursor = hex(0x34d399);
            t.cursor_accent = hex(0x0f1115);
            t.red = hex(0xff8f8f);
            t.green = hex(0x4ade9f);
            t.yellow = hex(0xf5b54a);
            t.blue = hex(0x86bdff);
            t.white = hex(0xd9dee8);
            t.bright_black = hex(0x8e98aa);
            t.bright_red = hex(0xff8f8f);
            t.bright_green = hex(0x4ade9f);
            t.bright_yellow = hex(0xf5b54a);
            t.bright_blue = hex(0x86bdff);
            p.term_fg = t.foreground;
            Some(hex(0x343b48))
        }
        Theme::DawshaDaylight | Theme::DawshaDaylightDark => {
            set_app(
                p,
                [
                    0xdde2e9, 0xeaedf2, 0xf8f9fb, 0xedf0f4, 0xfdfdfe, 0xf1f4f8, 0x141a22, 0x414c5c,
                    0x0b7a52, 0xffffff, 0xa8231b,
                ],
            );
            if theme == Theme::DawshaDaylight {
                let t = &mut p.terminal;
                t.background = hex(0xf1f4f8);
                t.foreground = hex(0x1a212b);
                t.cursor = hex(0x0b7a52);
                t.cursor_accent = hex(0xf1f4f8);
                t.red = hex(0xa8231b);
                t.green = hex(0x0a6a40);
                t.yellow = hex(0x765000);
                t.blue = hex(0x1a5cb0);
                t.white = hex(0x1a212b);
                p.term_fg = t.foreground;
            }
            Some(hex(0xaeb8c5))
        }
        _ => None,
    };
    if let Some(border) = border {
        p.line = alpha(border, if light { 0.75 } else { 0.82 });
        p.line2 = border;
        p.done = p.accent;
    }
    p.working = hex(if light { 0x1a5cb0 } else { 0x72b4ff });
    let surfaces = [p.bg, p.chrome, p.surface, p.raised, p.pop];
    let text2 = if surfaces.iter().all(|s| contrast(p.text2, *s) >= 4.5) {
        p.text2
    } else {
        p.text
    };
    p.text2 = text2;
    p.text3 = text2;
}

fn set_app(p: &mut Palette, c: [u32; 11]) {
    p.bg = hex(c[0]);
    p.chrome = hex(c[1]);
    p.surface = hex(c[2]);
    p.raised = hex(c[3]);
    p.pop = hex(c[4]);
    p.well = hex(c[5]);
    p.text = hex(c[6]);
    p.text2 = hex(c[7]);
    p.accent = hex(c[8]);
    p.on_accent = hex(c[9]);
    p.err = hex(c[10]);
}
