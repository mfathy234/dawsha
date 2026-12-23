//! Rows with Arabic, by the released app's rules: one glyph per cell, the program's layout kept for text it
//! already wrote in visual order, and each Arabic stretch of such a row put back into reading order so the shaper
//! can join its letters.

use dawsha_terminal::bidi::has_arabic;

/// A stretch of a row's cells: `rtl` stretches are drawn right to left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub cells: std::ops::Range<usize>,
    pub rtl: bool,
}

fn is_mark(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036F}' | '\u{0610}'..='\u{061A}' | '\u{064B}'..='\u{065F}' | '\u{0670}'
        | '\u{06D6}'..='\u{06DC}' | '\u{06DF}'..='\u{06E4}' | '\u{06E7}' | '\u{06E8}' | '\u{06EA}'..='\u{06ED}'
        | '\u{08D3}'..='\u{08FF}' | '\u{200C}' | '\u{200D}')
}

/// One entry per cell: the character with the marks written on it.
pub fn glyphs(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in line.chars() {
        match out.last_mut() {
            Some(last) if is_mark(c) => last.push(c),
            _ => out.push(c.to_string()),
        }
    }
    out
}

/// Arabic-Indic digits and number signs are weak, so they never set a direction.
fn is_weak(c: char) -> bool {
    matches!(c, '\u{0600}'..='\u{0605}' | '\u{0660}'..='\u{066C}' | '\u{06DD}' | '\u{06F0}'..='\u{06F9}' | '\u{08E2}')
}

fn strong_arabic(c: char) -> bool {
    !is_weak(c) && has_arabic(c.encode_utf8(&mut [0; 4]))
}

/// Whether a row in reading order runs right to left: its first strong character decides.
pub fn is_rtl(line: &str) -> bool {
    line.chars()
        .find_map(|c| {
            if strong_arabic(c) {
                Some(true)
            } else if c.is_alphabetic() && !is_weak(c) {
                Some(false)
            } else {
                None
            }
        })
        .unwrap_or(false)
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Arabic,
    Neutral,
    Other,
}

fn glyph_kind(glyph: &str) -> Glyph {
    let first = glyph.chars().next().unwrap_or(' ');
    // Brackets are left out: the program already mirrored them.
    if strong_arabic(first) {
        Glyph::Arabic
    } else if first.is_whitespace() || ".,!?:;'\"-_*/\\|~@#&=+%^…".contains(first) {
        Glyph::Neutral
    } else {
        Glyph::Other
    }
}

/// The stretches of a row written in visual order: Arabic ones, with the neutrals between their letters, and the rest.
pub fn visual_pieces(glyphs: &[String]) -> Vec<Piece> {
    let kinds: Vec<Glyph> = glyphs.iter().map(|g| glyph_kind(g)).collect();
    let mut pieces = Vec::new();
    let mut at = 0;
    while at < kinds.len() {
        let mut end = at + 1;
        let rtl = kinds[at] == Glyph::Arabic;
        if rtl {
            let mut last = at;
            while end < kinds.len() && kinds[end] != Glyph::Other {
                if kinds[end] == Glyph::Arabic {
                    last = end;
                }
                end += 1;
            }
            end = last + 1;
        } else {
            while end < kinds.len() && kinds[end] != Glyph::Arabic {
                end += 1;
            }
        }
        pieces.push(Piece {
            cells: at..end,
            rtl,
        });
        at = end;
    }
    pieces
}

/// Keeps a font's ligatures from joining two symbols. A zero-width space between them makes the shaper take each
/// on its own; rows never wrap, so it is never broken at. `previous` is the character drawn before `text`.
pub fn unjoined(previous: char, text: &str) -> std::borrow::Cow<'_, str> {
    let symbol = |c: char| c.is_ascii_punctuation();
    let mut last = previous;
    if !text.chars().any(|c| {
        let pair = symbol(last) && symbol(c);
        last = c;
        pair
    }) {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() * 4);
    let mut last = previous;
    for c in text.chars() {
        if symbol(last) && symbol(c) {
            out.push('\u{200B}');
        }
        out.push(c);
        last = c;
    }
    out.into()
}
