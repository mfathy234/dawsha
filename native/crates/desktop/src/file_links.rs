//! Existing project-file references found in terminal and chat text.

use std::path::{Path, PathBuf};
use std::time::Instant;

/// A project-relative file reference and its optional one-based editor location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRef {
    /// The path relative to the project root, with forward slashes.
    pub path: String,
    /// The one-based line in terminal or chat output.
    pub line: Option<usize>,
    /// The one-based column when the output gives one.
    pub column: Option<usize>,
}

/// One display segment; file references contain a link only when the path exists in the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    /// The exact text to draw.
    pub text: String,
    /// The project file to open, when this segment is a verified file reference.
    pub link: Option<FileRef>,
}

/// Cached verified rows, keyed by project root and exact displayed text.
pub type LinkSegmentCache = std::collections::HashMap<(String, String), (Instant, Vec<Segment>)>;

/// Returns already verified segments without probing the filesystem.
pub fn cached_segments<'a>(
    cache: &'a LinkSegmentCache,
    root: &str,
    text: &str,
) -> Option<&'a [Segment]> {
    cache
        .get(&(root.to_string(), text.to_string()))
        .map(|(_, segments)| segments.as_slice())
}

/// Whether a terminal link should be underlined in the current input state.
pub fn link_should_underline(
    control: bool,
    hovered_column: Option<usize>,
    range: std::ops::Range<usize>,
) -> bool {
    control || hovered_column.is_some_and(|column| range.contains(&column))
}

/// Whether text contains a possible filesystem location worth checking in the background.
pub fn has_path_candidate(text: &str) -> bool {
    text.contains('/') || text.contains('\\') || text.contains(':')
}

/// Finds bounded references to existing project files in one line of terminal or chat output.
pub fn existing_file_segments(root: &Path, text: &str) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut cursor = 0;
    for (start, end) in tokens(text).into_iter().take(40) {
        if start > cursor {
            segments.push(Segment {
                text: text[cursor..start].to_string(),
                link: None,
            });
        }
        let token = &text[start..end];
        if let Some((path, line, column)) = split_location(token) {
            if let Some(relative) = existing_project_file(root, path) {
                segments.push(Segment {
                    text: token.to_string(),
                    link: Some(FileRef {
                        path: relative,
                        line,
                        column,
                    }),
                });
                cursor = end;
                continue;
            }
        }
        segments.push(Segment {
            text: token.to_string(),
            link: None,
        });
        cursor = end;
    }
    if cursor < text.len() {
        segments.push(Segment {
            text: text[cursor..].to_string(),
            link: None,
        });
    }
    if segments.is_empty() {
        segments.push(Segment {
            text: text.to_string(),
            link: None,
        });
    }
    segments
}

fn tokens(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    let mut quote = None;
    for (index, character) in text.char_indices() {
        if start.is_none() {
            if character.is_whitespace() {
                continue;
            }
            start = Some(index);
        }
        if matches!(character, '\'' | '"') {
            if quote == Some(character) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(character);
            }
        } else if character.is_whitespace() && quote.is_none() {
            let left = match start.take() {
                Some(left) => left,
                None => index,
            };
            let right = trim_end(text, left, index);
            if right > left {
                found.push((trim_start(text, left, right), right));
            }
        }
    }
    if let Some(left) = start {
        let right = trim_end(text, left, text.len());
        if right > left {
            found.push((trim_start(text, left, right), right));
        }
    }
    found
}

fn trim_start(text: &str, start: usize, end: usize) -> usize {
    let token = &text[start..end];
    token
        .char_indices()
        .find(|(_, character)| !matches!(character, '\'' | '"' | '(' | '[' | '{'))
        .map_or(end, |(offset, _)| start + offset)
}

fn trim_end(text: &str, start: usize, mut end: usize) -> usize {
    if end > start && text[..end].ends_with(['\'', '"']) {
        end = end.saturating_sub(1);
    }
    while end > start {
        let Some((offset, character)) = text[start..end].char_indices().next_back() else {
            break;
        };
        let location_close = character == ')'
            && text[start..end].rfind('(').is_some_and(|open| {
                let location = &text[start + open + 1..end - character.len_utf8()];
                let values: Vec<&str> = location.split(',').collect();
                (1..=2).contains(&values.len())
                    && values.iter().all(|value| {
                        !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
                    })
            });
        if matches!(
            character,
            '\'' | '"' | ')' | ']' | '}' | ',' | ';' | '.' | '!'
        ) && !location_close
        {
            end = start + offset;
        } else {
            break;
        }
    }
    end
}

fn split_location(token: &str) -> Option<(&str, Option<usize>, Option<usize>)> {
    if token.contains("://") || token.encode_utf16().count() > 400 {
        return None;
    }
    if let Some(open) = token.rfind('(') {
        if token.ends_with(')') {
            let values: Vec<&str> = token[open + 1..token.len() - 1].split(',').collect();
            if values.len() <= 2 {
                if let Some(line) = positive(values.first().copied()) {
                    return Some((
                        &token[..open],
                        Some(line),
                        values.get(1).and_then(|value| positive(Some(value.trim()))),
                    ));
                }
            }
        }
    }
    let mut suffix = token.rsplitn(3, ':');
    let last = suffix.next()?;
    let middle = suffix.next()?;
    let prefix = suffix.next()?;
    if let (Some(line), Some(column)) = (positive(Some(middle)), positive(Some(last))) {
        return Some((prefix, Some(line), Some(column)));
    }
    if let Some((prefix, value)) = token.rsplit_once(':') {
        if let Some(line) = positive(Some(value)) {
            return Some((prefix, Some(line), None));
        }
    }
    Some((token, None, None))
}

fn positive(value: Option<&str>) -> Option<usize> {
    let value = value?;
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<usize>().ok().filter(|number| *number > 0)
}

fn existing_project_file(root: &Path, candidate: &str) -> Option<String> {
    let root = root.canonicalize().ok()?;
    let path = PathBuf::from(candidate);
    let full = if path.is_absolute() {
        path.canonicalize().ok()?
    } else {
        root.join(path).canonicalize().ok()?
    };
    if !full.starts_with(&root) || !full.is_file() {
        return None;
    }
    full.strip_prefix(root)
        .ok()
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
}
