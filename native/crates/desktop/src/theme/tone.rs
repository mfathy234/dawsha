//! Dawsha 1's warm tone: a theme's surfaces, borders and greys move toward a warm grey of the same lightness.

use super::Palette;
use crate::settings::{Accent, Settings, Theme};
use crate::ui::look::mix;
use iced::Color;
use serde_json::{Map, Value};

const WARM_HUE: f32 = 60.0;
const MIN_TEXT_CONTRAST: f32 = 4.5;
const BORDER: f32 = 0.03;
const MUTED: f32 = 0.05;

/// The palette the window draws with: the theme and accent, in the chosen tone.
pub fn palette_of(settings: &Settings) -> Palette {
    if super::lantern::is_lantern(settings.theme) {
        return super::lantern::palette_of(settings);
    }
    let mut p = super::palette(settings.theme, settings.accent);
    // Ember paints over any swatch, as in Dawsha 1.
    if settings.accent == Accent::Emerald {
        p = super::swatched(p, settings.theme, &settings.theme_accent);
    }
    if settings.warm_tone {
        warm(p, settings.theme)
    } else {
        p
    }
}

/// Lightness kept, almost no colour; `keep` of the theme's own tint stays and so does the opacity.
fn warmed(color: Color, saturation: f32, keep: f32) -> Color {
    let max = color.r.max(color.g).max(color.b);
    let min = color.r.min(color.g).min(color.b);
    let l = (max + min) / 2.0;
    let chroma = (1.0 - (2.0 * l - 1.0).abs()) * saturation;
    let x = chroma * (1.0 - ((WARM_HUE / 60.0) % 2.0 - 1.0).abs());
    let base = l - chroma / 2.0;
    // Hue 60 sits where the second sector starts: red is `x`, green the full chroma.
    let neutral = Color::from_rgba(x + base, chroma + base, base, color.a);
    Color {
        a: color.a,
        ..mix(color, neutral, keep * 100.0)
    }
}

fn luminance(color: Color) -> f32 {
    let channel = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Moves text toward black or white until it reads on every surface.
fn readable(color: Color, surfaces: &[Color], light: bool) -> Color {
    let target = if light { Color::BLACK } else { Color::WHITE };
    (0..=10)
        .map(|step| mix(target, color, step as f32 * 10.0))
        .find(|candidate| {
            surfaces
                .iter()
                .all(|surface| contrast(*candidate, *surface) >= MIN_TEXT_CONTRAST)
        })
        .unwrap_or(target)
}

fn warm(mut p: Palette, theme: Theme) -> Palette {
    // Dawsha's own theme goes all the way to neutral; the others keep part of their character.
    let keep = if theme == Theme::GridDark { 0.0 } else { 0.45 };
    let light = theme.is_light();
    let (surface, text) = if light { (0.03, 0.05) } else { (0.015, 0.09) };
    for color in [
        &mut p.bg,
        &mut p.chrome,
        &mut p.surface,
        &mut p.raised,
        &mut p.pop,
        &mut p.well,
        &mut p.terminal.background,
        &mut p.terminal.cursor_accent,
    ] {
        *color = warmed(*color, surface, keep);
    }
    p.line = warmed(p.line, BORDER, keep);
    p.line2 = warmed(p.line2, BORDER, keep);
    let surfaces = [p.bg, p.chrome, p.surface, p.raised, p.pop, p.well];
    p.text = readable(warmed(p.text, text, keep), &surfaces, light);
    p.term_fg = warmed(p.term_fg, text, keep);
    p.text2 = readable(warmed(p.text2, MUTED, keep), &surfaces, light);
    p.text3 = readable(warmed(p.text3, MUTED, keep), &surfaces, light);
    p
}

pub(crate) fn parse(obj: &Map<String, Value>) -> bool {
    obj.get("appearance")
        .and_then(|v| v.get("tone"))
        .and_then(Value::as_str)
        == Some("warm")
}
