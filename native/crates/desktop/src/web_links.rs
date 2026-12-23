//! Web links in terminal and chat text: finding them, and opening one once per click.
//! Every address here comes from program output, so it is untrusted until
//! [`crate::external::is_web_url`] accepts it.

use crate::external::is_web_url;
use crate::pane::Pane;
use std::time::{Duration, Instant};

/// How long after opening a link another open counts as the same click.
pub const REPEAT: Duration = Duration::from_millis(500);

/// A link in one row of text: characters `start..end` lead to `url`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The first character.
    pub start: usize,
    /// One past the last character.
    pub end: usize,
    /// An accepted HTTP or HTTPS address.
    pub url: String,
    /// The text differs from the address (a hyperlink with words of its own), so hovering shows it.
    pub hidden_address: bool,
}

/// The plain `http://` and `https://` addresses written in `line`.
pub fn plain(line: &str) -> Vec<Found> {
    let chars: Vec<char> = line.chars().collect();
    let mut found = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let rest: String = chars[at..]
            .iter()
            .take(8)
            .collect::<String>()
            .to_lowercase();
        let starts = rest.starts_with("http://") || rest.starts_with("https://");
        if !starts {
            at += 1;
            continue;
        }
        let mut end = at;
        while end < chars.len() && !stops(chars[end]) {
            end += 1;
        }
        end = trimmed(&chars, at, end);
        let url: String = chars[at..end].iter().collect();
        if is_web_url(&url) {
            found.push(Found {
                start: at,
                end,
                url,
                hidden_address: false,
            });
        }
        at = end.max(at + 1);
    }
    found
}

fn stops(c: char) -> bool {
    c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | '<' | '>' | '`' | '│' | '|')
}

/// Leaves out the punctuation of the sentence around an address, and a closing bracket it never opened.
fn trimmed(chars: &[char], start: usize, mut end: usize) -> usize {
    while end > start {
        let last = chars[end - 1];
        let unopened = |open: char| {
            let part = &chars[start..end];
            part.iter().filter(|c| **c == last).count()
                > part.iter().filter(|c| **c == open).count()
        };
        let drop = matches!(last, '.' | ',' | ';' | ':' | '!' | '?')
            || (last == ')' && unopened('('))
            || (last == ']' && unopened('['))
            || (last == '}' && unopened('{'));
        if !drop {
            break;
        }
        end -= 1;
    }
    end
}

/// The link under character `col` of screen row `row`: the program's own hyperlink first, else an
/// address written there. One cell gives at most one link.
pub fn at(pane: &Pane, row: usize, col: usize) -> Option<Found> {
    let raw = pane.snapshot.lines.get(row)?;
    let line = pane.display_line(raw);
    // A reordered row no longer lines up with the columns the program's hyperlinks name.
    if line == *raw {
        let hit = pane.links.iter().find(|link| {
            let start = usize::from(link.col);
            usize::from(link.row) == row && (start..start + usize::from(link.len)).contains(&col)
        });
        if let Some(link) = hit {
            if !is_web_url(&link.url) {
                return None;
            }
            let (start, len) = (usize::from(link.col), usize::from(link.len));
            let words: String = line.chars().skip(start).take(len).collect();
            return Some(Found {
                start,
                end: start + len,
                url: link.url.clone(),
                hidden_address: words.trim_end() != link.url,
            });
        }
    }
    wrapped(pane, row, col).or_else(|| {
        plain(&line)
            .into_iter()
            .find(|found| (found.start..found.end).contains(&col))
    })
}

/// The most rows one address is followed across.
const ROWS: usize = 6;

/// An address that runs over rows filled to the last column, as one link. The screen does not say
/// which rows wrapped, so a full row is taken to go on in the next.
fn wrapped(pane: &Pane, row: usize, col: usize) -> Option<Found> {
    let width = usize::from(pane.snapshot.cols);
    let lines = &pane.snapshot.lines;
    let full = |at: usize| {
        lines[at].chars().count() >= width && pane.display_line(&lines[at]) == lines[at]
    };
    let mut first = row;
    while first > 0 && row - first < ROWS && full(first - 1) {
        first -= 1;
    }
    let mut last = row;
    while last + 1 < lines.len() && last - row < ROWS && full(last) {
        last += 1;
    }
    if first == last {
        return None;
    }
    let before: usize = lines[first..row].iter().map(|l| l.chars().count()).sum();
    let here = lines[row].chars().count();
    let joined = lines[first..=last].concat();
    let found = plain(&joined)
        .into_iter()
        .find(|found| (found.start..found.end).contains(&(before + col)))?;
    let spans = found.start < before || found.end > before + here;
    spans.then(|| Found {
        start: found.start.saturating_sub(before),
        end: (found.end - before).min(here),
        url: found.url,
        hidden_address: true,
    })
}

/// Lets one click open one link (Dawsha 1's `linkOnce`).
#[derive(Debug, Default)]
pub struct Once {
    last: Option<Instant>,
}

impl Once {
    /// Whether an open asked for at `now` goes through.
    pub fn allow(&mut self, now: Instant) -> bool {
        let repeat = self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) < REPEAT);
        if !repeat {
            self.last = Some(now);
        }
        !repeat
    }
}
