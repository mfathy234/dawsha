//! The readable text of recorded output: escape codes removed, searched by line, and read for
//! permission questions the way the released player does.

use dawsha_status::rules::detect_permission_prompt_with;

pub(crate) const SEARCH_LIMIT: usize = 300;
const SNIPPET_CHARS: usize = 160;
const MARKER_GAP_MS: f64 = 5_000.0;
const PROMPT_TAIL_CHARS: usize = 3_000;

#[derive(Debug, Clone, Copy, Default)]
enum Mode {
    #[default]
    Text,
    Escape,
    Csi,
    Str,
    StrEscape,
    Skip,
    Return,
}

/// Removes escape codes from output that may be cut anywhere between two writes.
#[derive(Debug, Default)]
pub(crate) struct Stripper {
    mode: Mode,
}

impl Stripper {
    pub(crate) fn feed(&mut self, chunk: &str, out: &mut String) {
        for ch in chunk.chars() {
            self.take(ch, out);
        }
    }

    fn take(&mut self, ch: char, out: &mut String) {
        match self.mode {
            Mode::Return => {
                self.mode = Mode::Text;
                out.push('\n');
                if ch != '\n' {
                    self.take(ch, out);
                }
            }
            Mode::Text => match ch {
                '\u{1b}' => self.mode = Mode::Escape,
                '\r' => self.mode = Mode::Return,
                '\n' | '\t' => out.push(ch),
                _ if ch >= ' ' && ch != '\u{7f}' => out.push(ch),
                _ => {}
            },
            Mode::Escape => {
                self.mode = match ch {
                    '[' => Mode::Csi,
                    ']' | 'P' | 'X' | '^' | '_' => Mode::Str,
                    '(' | ')' | '*' | '+' | '#' => Mode::Skip,
                    _ => Mode::Text,
                }
            }
            Mode::Skip => self.mode = Mode::Text,
            Mode::Csi => {
                if ('\u{40}'..='\u{7e}').contains(&ch) {
                    self.mode = Mode::Text;
                    match ch {
                        'A' | 'B' | 'E' | 'F' | 'H' | 'f' | 'd' => out.push('\n'),
                        'C' | 'G' => out.push(' '),
                        _ => {}
                    }
                }
            }
            Mode::Str => match ch {
                '\u{7}' => self.mode = Mode::Text,
                '\u{1b}' => self.mode = Mode::StrEscape,
                _ => {}
            },
            Mode::StrEscape => {
                if ch == '\\' {
                    self.mode = Mode::Text;
                } else {
                    self.mode = Mode::Escape;
                    self.take(ch, out);
                }
            }
        }
    }
}

/// The lines of the output that hold `query`, each with the time of the write that completed the
/// match. `outputs` are the writes in order with their playback times.
pub(crate) fn search<'a>(
    outputs: impl Iterator<Item = (f64, &'a str)>,
    query: &str,
) -> Vec<(f64, String)> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let (mut text, mut starts) = (String::new(), Vec::new());
    let mut stripper = Stripper::default();
    for (at, data) in outputs {
        let start = text.len();
        stripper.feed(data, &mut text);
        if text.len() > start {
            starts.push((start, at));
        }
    }
    let mut hits: Vec<(f64, String)> = Vec::new();
    let mut offset = 0;
    for line in text.split('\n') {
        let start = offset;
        offset += line.len() + 1;
        let Some(found) = line.to_lowercase().find(&needle) else {
            continue;
        };
        let end = start + (found + needle.len()).min(line.len()).saturating_sub(1);
        let slot = starts.partition_point(|(from, _)| *from <= end);
        let Some((_, at)) = slot.checked_sub(1).and_then(|slot| starts.get(slot)) else {
            continue;
        };
        let shown = snippet(line.trim());
        if hits.last().is_some_and(|(_, last)| *last == shown) {
            continue;
        }
        hits.push((*at, shown));
        if hits.len() == SEARCH_LIMIT {
            break;
        }
    }
    hits
}

fn snippet(line: &str) -> String {
    match line.char_indices().nth(SNIPPET_CHARS) {
        None => line.to_string(),
        Some(_) => {
            let cut: String = line.chars().take(SNIPPET_CHARS - 1).collect();
            format!("{cut}…")
        }
    }
}

/// Watches the output for permission questions, as the released player finds them. Only what the
/// program printed is read.
#[derive(Debug, Default)]
pub(crate) struct Permissions {
    stripper: Stripper,
    tail: String,
    last_ms: Option<f64>,
}

impl Permissions {
    /// Whether this write brings up a question that gets a marker.
    pub(crate) fn asked(&mut self, recorded_ms: f64, data: &str) -> bool {
        let start = self.tail.len();
        self.stripper.feed(data, &mut self.tail);
        let chunk = &self.tail[start..];
        let may_ask = chunk.contains("Yes") || chunk.contains("Do you want to");
        if self.tail.len() > PROMPT_TAIL_CHARS * 4 {
            let mut cut = self.tail.len() - PROMPT_TAIL_CHARS * 4;
            while !self.tail.is_char_boundary(cut) {
                cut += 1;
            }
            self.tail.drain(..cut);
        }
        if !may_ask
            || self
                .last_ms
                .is_some_and(|last| recorded_ms - last < MARKER_GAP_MS)
        {
            return false;
        }
        let from = self
            .tail
            .char_indices()
            .rev()
            .nth(PROMPT_TAIL_CHARS - 1)
            .map_or(0, |(at, _)| at);
        let asked = detect_permission_prompt_with(&self.tail[from..], None, &Default::default());
        if asked {
            self.last_ms = Some(recorded_ms);
        }
        asked
    }
}
