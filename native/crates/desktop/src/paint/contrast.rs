//! Keeps terminal text readable on its ground. Programs choose colours for a dark terminal more often than not, and on
//! a light one their pale yellows and greens cannot be read.

use iced::Color;
use std::cell::RefCell;
use std::collections::HashMap;

/// The least contrast of text with its ground.
const ON_DARK: f32 = 4.5;
const ON_LIGHT: f32 = 9.0;
/// Dim text is meant to stand back, so it needs half.
const DIM_SHARE: f32 = 0.5;
/// The pairs kept, so a colour is worked out once and not for every cell of every frame.
const KEPT_MAX: usize = 4096;

type Pair = ([u8; 3], [u8; 3], bool, bool);

thread_local! {
    static KEPT: RefCell<HashMap<Pair, [u8; 3]>> = RefCell::new(HashMap::new());
}

/// `ink`, moved towards black or white until it can be read on `ground`.
pub fn readable(ink: Color, ground: Color, dark: bool, dim: bool) -> Color {
    let [r, g, b, _] = ink.into_rgba8();
    let [gr, gg, gb, _] = ground.into_rgba8();
    let pair = ([r, g, b], [gr, gg, gb], dark, dim);
    let [r, g, b] = KEPT.with_borrow_mut(|kept| {
        if let Some(found) = kept.get(&pair) {
            return *found;
        }
        if kept.len() >= KEPT_MAX {
            kept.clear();
        }
        let least = if dark { ON_DARK } else { ON_LIGHT } * if dim { DIM_SHARE } else { 1.0 };
        let found = reach(pair.0, pair.1, least);
        kept.insert(pair, found);
        found
    });
    Color {
        a: ink.a,
        ..Color::from_rgb8(r, g, b)
    }
}

/// Lines, blocks and prompt shapes are drawn, not read: they keep the colour the program chose.
pub fn drawn(text: &str) -> bool {
    text.chars()
        .all(|c| matches!(c, ' ' | '\u{2500}'..='\u{259f}' | '\u{e0a4}'..='\u{e0d6}'))
}

fn reach(ink: [u8; 3], ground: [u8; 3], least: f32) -> [u8; 3] {
    if ratio(ink, ground) >= least {
        return ink;
    }
    let darker = walk(ink, ground, least, |c| c - c.div_ceil(10));
    let lighter = walk(ink, ground, least, |c| c + (255 - c).div_ceil(10));
    // Away from the ground first; the other way only when it reads better.
    let (first, second) = if light(ink) < light(ground) {
        (darker, lighter)
    } else {
        (lighter, darker)
    };
    if ratio(first, ground) >= least || ratio(first, ground) >= ratio(second, ground) {
        first
    } else {
        second
    }
}

fn walk(mut ink: [u8; 3], ground: [u8; 3], least: f32, step: impl Fn(u8) -> u8) -> [u8; 3] {
    while ratio(ink, ground) < least {
        let next = ink.map(&step);
        if next == ink {
            break;
        }
        ink = next;
    }
    ink
}

fn light(color: [u8; 3]) -> f32 {
    let [r, g, b] = color.map(|value| {
        let value = f32::from(value) / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
