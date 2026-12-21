//! Accent resolution for theme and terminal colors.

use super::{data::base, hex, Palette, TerminalPalette};
use crate::settings::{Accent, Theme};
use iced::Color;

/// The palette for a theme after the selected accent has been applied.
pub fn palette(theme: Theme, accent: Accent) -> Palette {
    let mut p = base(theme);
    if accent == Accent::Ember {
        p.accent = hex(if theme.is_light() { 0xd9622b } else { 0xe2713a });
        p.on_accent = ink_on(p.accent);
        if theme != Theme::DawshaCards {
            p.done = p.accent;
        }
        let term_light = luminance(p.terminal.background) > 0.4;
        let cursor_base = hex(if term_light { 0xd9622b } else { 0xe2713a });
        p.terminal.cursor = readable(cursor_base, term_light, &[p.terminal.background]);
        p.selection = selection_for(p.terminal.cursor, p.terminal);
        p.terminal.selection = p.selection;
    }
    p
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

fn contrast(a: Color, b: Color) -> f32 {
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

fn selection_for(cursor: Color, terminal: TerminalPalette) -> Color {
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
