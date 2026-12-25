//! How words are compared: without case, without Arabic marks, with the forms of alef, ya and ta marbuta as one, and
//! with or without the Arabic article.

use std::ops::Range;

/// The Arabic article and the joined words in front of it.
const ARTICLES: [&str; 5] = ["وال", "بال", "كال", "فال", "ال"];
/// A word keeps at least this many letters once the article is taken off.
const STEM_LETTERS: usize = 3;

fn mark(c: char) -> bool {
    matches!(c,
        '\u{0610}'..='\u{061a}' | '\u{064b}'..='\u{065f}' | '\u{0670}' | '\u{06d6}'..='\u{06ed}' | '\u{0640}'
        | '\u{200c}'..='\u{200f}')
}

fn one(c: char) -> char {
    match c {
        'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
        'ى' | 'ئ' => 'ي',
        'ؤ' => 'و',
        'ة' => 'ه',
        _ if c.is_ascii() => c.to_ascii_lowercase(),
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

/// `text` as it is compared.
pub fn fold(text: &str) -> String {
    text.chars().filter(|c| !mark(*c)).map(one).collect()
}

fn part_of_word(c: char) -> bool {
    c.is_alphanumeric() || mark(c)
}

/// The words of a search, as they are compared.
pub fn terms(query: &str) -> Vec<String> {
    fold(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

fn stem(word: &str) -> Option<&str> {
    ARTICLES
        .iter()
        .find_map(|article| word.strip_prefix(article))
        .filter(|rest| rest.chars().count() >= STEM_LETTERS)
}

/// What the index holds for a message: its folded text, then each word that carries an article once more without it.
pub fn indexed(text: &str) -> String {
    let mut body = fold(text);
    let stems: Vec<&str> = body
        .split(|c: char| !c.is_alphanumeric())
        .filter_map(stem)
        .collect();
    if !stems.is_empty() {
        let more = format!("\n{}", stems.join(" "));
        body.push_str(&more);
    }
    body
}

/// The byte ranges of `text` that match one of `terms` at the start of a word.
pub fn marks(text: &str, terms: &[String]) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = None;
    let ends = text.char_indices().chain([(text.len(), ' ')]);
    for (at, c) in ends {
        if part_of_word(c) {
            start.get_or_insert(at);
            continue;
        }
        let Some(from) = start.take() else {
            continue;
        };
        if let Some(range) = mark_word(&text[from..at], terms) {
            found.push(from + range.start..from + range.end);
        }
    }
    found
}

/// The part of one word the longest matching term covers.
fn mark_word(word: &str, terms: &[String]) -> Option<Range<usize>> {
    let folded = fold(word);
    let skipped = stem(&folded).map(|rest| folded.chars().count() - rest.chars().count());
    let (skip, length) = terms
        .iter()
        .filter_map(|term| {
            let length = term.chars().count();
            if folded.starts_with(term.as_str()) {
                return Some((0, length));
            }
            let skip = skipped?;
            stem(&folded)?
                .starts_with(term.as_str())
                .then_some((skip, length))
        })
        .max_by_key(|(_, length)| *length)?;
    // Marks take no place among the compared letters, so they are stepped over.
    let mut letters = word
        .char_indices()
        .filter(|(_, c)| !mark(*c))
        .map(|(at, c)| (at, at + c.len_utf8()))
        .skip(skip)
        .take(length);
    let first = letters.next()?;
    let mut end = letters.last().map_or(first.1, |(_, end)| end);
    end += word[end..]
        .chars()
        .take_while(|c| mark(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    Some(first.0..end)
}

/// One line of at most `width` letters around the first match, with the matched ranges inside it.
pub fn snippet(text: &str, terms: &[String], width: usize) -> (String, Vec<Range<usize>>) {
    let first = marks(text, terms).first().map_or(0, |range| range.start);
    let before = width / 3;
    let from = text[..first]
        .char_indices()
        .rev()
        .take(before)
        .last()
        .map_or(first, |(at, _)| at);
    let mut line = String::new();
    if from > 0 {
        line.push('…');
    }
    let mut taken = 0;
    let mut space = false;
    for c in text[from..].chars() {
        if taken == width {
            line.push('…');
            break;
        }
        if c.is_whitespace() {
            space = !line.is_empty();
            continue;
        }
        if std::mem::take(&mut space) {
            line.push(' ');
            taken += 1;
        }
        line.push(c);
        taken += 1;
    }
    let found = marks(&line, terms);
    (line, found)
}
