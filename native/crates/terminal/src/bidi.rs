//! Converts Claude Code's visual-order Arabic lines back to reading (logical) order,
//! and reading order to visual order, following the reference algorithm exactly.

use unicode_bidi::{Level, ParagraphBidiInfo};
use unicode_segmentation::UnicodeSegmentation;

/// Checks if a string contains any Arabic characters.
pub fn has_arabic(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(c,
            '\u{0600}'..='\u{06FF}' |
            '\u{0750}'..='\u{077F}' |
            '\u{08A0}'..='\u{08FF}' |
            '\u{FB50}'..='\u{FDFF}' |
            '\u{FE70}'..='\u{FEFF}'
        )
    })
}

fn is_strong_arabic(c: char) -> bool {
    matches!(c,
        '\u{0600}'..='\u{0608}' |
        '\u{060B}' |
        '\u{060D}' |
        '\u{061B}'..='\u{064A}' |
        '\u{066D}'..='\u{066F}' |
        '\u{0671}'..='\u{06D5}' |
        '\u{06E5}' |
        '\u{06E6}' |
        '\u{06EE}' |
        '\u{06EF}' |
        '\u{06FA}'..='\u{06FF}' |
        '\u{0750}'..='\u{077F}' |
        '\u{08A0}'..='\u{08FF}' |
        '\u{FB50}'..='\u{FDFF}' |
        '\u{FE70}'..='\u{FEFF}'
    )
}

fn is_strong_ltr(c: char) -> bool {
    c.is_alphabetic() && !is_strong_arabic(c)
}

fn is_gutter(c: char) -> bool {
    c.is_whitespace()
        || matches!(c,
            '\u{2500}'..='\u{25FF}' |
            '\u{2190}'..='\u{21FF}' |
            '\u{2700}'..='\u{27BF}' |
            '\u{23BF}' |
            '•' | '›' | '>' | '*' | '|'
        )
}

fn reorder(text: &str, rtl: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let info = ParagraphBidiInfo::new(text, Some(if rtl { Level::rtl() } else { Level::ltr() }));
    let (levels, runs) = info.visual_runs(0..text.len());
    let mut result = String::with_capacity(text.len());
    for run in runs {
        let run_text = &text[run.clone()];
        if levels[run.start].is_rtl() {
            let reversed: String = run_text.graphemes(true).rev().collect();
            result.push_str(&reversed);
        } else {
            result.push_str(run_text);
        }
    }
    result
}

fn paragraph_direction(visual: &str) -> bool {
    for c in visual.chars().rev() {
        if is_strong_arabic(c) {
            return true;
        }
        if is_strong_ltr(c) {
            return false;
        }
    }
    false
}

/// Converts a line from visual order to reading (logical) order.
pub fn logical_from_visual(line: &str) -> String {
    if !has_arabic(line) {
        return line.to_string();
    }

    let mut prefix_len = 0;
    for c in line.chars() {
        if is_gutter(c) {
            prefix_len += c.len_utf8();
        } else {
            break;
        }
    }

    let prefix = &line[..prefix_len];
    let remainder = &line[prefix_len..];

    let mut suffix_len = 0;
    for c in remainder.chars().rev() {
        if is_gutter(c) {
            suffix_len += c.len_utf8();
        } else {
            break;
        }
    }

    let body = if suffix_len > 0 {
        &remainder[..remainder.len() - suffix_len]
    } else {
        remainder
    };

    let suffix = if suffix_len > 0 {
        &remainder[remainder.len() - suffix_len..]
    } else {
        ""
    };

    if body.is_empty() {
        return line.to_string();
    }

    let reordered_body = reorder(body, paragraph_direction(body));
    format!("{}{}{}", prefix, reordered_body, suffix)
}

/// Converts a string from reading (logical) order to visual order.
pub fn visual_from_logical(text: &str) -> String {
    if !has_arabic(text) {
        return text.to_string();
    }

    let mut rtl = false;
    for c in text.chars() {
        if is_strong_arabic(c) {
            rtl = true;
            break;
        } else if is_strong_ltr(c) {
            rtl = false;
            break;
        }
    }

    reorder(text, rtl)
}
