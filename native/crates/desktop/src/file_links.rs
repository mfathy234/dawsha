//! Existing project-file references found in terminal and chat text.

use dawsha_core::local_path::{is_local, stays_local};
use dawsha_core::snapshot::LinkRun;
use std::path::{Path, PathBuf};
use std::time::Instant;

type CachedRows = std::collections::HashMap<String, (Instant, Vec<Segment>, bool)>;
type ProjectCache = std::collections::HashMap<String, CachedRows>;

/// A file reference and its optional one-based editor location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRef {
    /// The path with forward slashes: relative to the project root, or a full one for a file elsewhere on this PC.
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

/// Cached verified rows, grouped by project root and exact displayed text.
#[derive(Debug, Default)]
pub struct LinkSegmentCache {
    entries: ProjectCache,
}

impl LinkSegmentCache {
    /// Creates an empty link cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether one displayed row is already cached for this project.
    pub fn contains(&self, root: &str, text: &str) -> bool {
        self.entries
            .get(root)
            .and_then(|rows| rows.get(text))
            .is_some_and(|(_, _, stale)| !stale)
    }

    /// Inserts verified segments without replacing the project map.
    pub fn insert(&mut self, root: String, text: String, segments: Vec<Segment>, at: Instant) {
        self.entries
            .entry(root)
            .or_default()
            .insert(text, (at, segments, false));
    }

    /// Drops cached rows older than the given duration.
    pub fn expire(&mut self, now: Instant, age: std::time::Duration) {
        self.entries.retain(|_, rows| {
            rows.retain(|_, (at, _, _)| now.duration_since(*at) < age);
            !rows.is_empty()
        });
    }

    /// Returns the oldest cache key when the cache exceeds its limit.
    pub fn oldest(&self) -> Option<(String, String)> {
        self.entries
            .iter()
            .flat_map(|(root, rows)| rows.iter().map(move |(text, (at, _, _))| (at, root, text)))
            .min_by_key(|(at, _, _)| *at)
            .map(|(_, root, text)| (root.clone(), text.clone()))
    }

    /// Removes one cached row by project root and displayed text.
    pub fn remove(&mut self, root: &str, text: &str) {
        if let Some(rows) = self.entries.get_mut(root) {
            rows.remove(text);
            if rows.is_empty() {
                self.entries.remove(root);
            }
        }
    }

    /// Marks a project's rows stale so they can refresh while their current links remain visible.
    pub fn invalidate_root(&mut self, root: &str) {
        if let Some(rows) = self.entries.get_mut(root) {
            for (_, _, stale) in rows.values_mut() {
                *stale = true;
            }
        }
    }

    /// The number of cached displayed rows.
    pub fn len(&self) -> usize {
        self.entries
            .values()
            .map(std::collections::HashMap::len)
            .sum()
    }

    /// Whether no displayed rows are cached.
    pub fn is_empty(&self) -> bool {
        self.entries
            .values()
            .all(std::collections::HashMap::is_empty)
    }
}

/// Returns already verified segments without probing the filesystem.
pub fn cached_segments<'a>(
    cache: &'a LinkSegmentCache,
    root: &str,
    text: &str,
) -> Option<&'a [Segment]> {
    cache
        .entries
        .get(root)
        .and_then(|rows| rows.get(text))
        .map(|(_, segments, _)| segments.as_slice())
}

/// The row under which a hyperlink's file is looked up and cached: its whole path in quotes.
pub fn hyperlink_row(address: &str) -> Option<String> {
    let path = dawsha_terminal::osc::file_path(address)?;
    (!path.contains(['"', '\''])).then(|| format!("\"{path}\""))
}

/// The most rows one path is followed across.
const PATH_ROWS: usize = 4;

/// A path an agent broke over several rows: the row it is looked up under and the characters it has in each row.
struct Broken {
    asked: String,
    parts: Vec<(usize, usize, usize)>,
}

/// The paths that may start at the end of row `first` and go on in the rows under it, which agents indent.
fn broken_from(lines: &[String], first: usize) -> Vec<Broken> {
    let chars = |text: &str| text.chars().count();
    let part = |row: usize, (start, end): (usize, usize)| {
        let line = &lines[row];
        (row, chars(&line[..start]), chars(&line[..end]))
    };
    let Some(line) = lines.get(first) else {
        return Vec::new();
    };
    let Some(last) = tokens(line).pop().filter(|(start, end)| {
        *end == line.trim_end().len() && line[*start..*end].contains(['/', '\\'])
    }) else {
        return Vec::new();
    };
    let mut joined = line[last.0..last.1].to_string();
    let mut parts = vec![part(first, last)];
    let mut found = Vec::new();
    for (row, line) in lines.iter().enumerate().skip(first + 1).take(PATH_ROWS - 1) {
        let Some(&(start, end)) = tokens(line).first() else {
            break;
        };
        if !line[..start].trim().is_empty() {
            break;
        }
        joined.push_str(&line[start..end]);
        parts.push(part(row, (start, end)));
        let path = split_location(&joined).map(|(path, _, _)| path);
        if let Some(path) = path.filter(|path| Path::new(path).extension().is_some()) {
            if !path.contains(['"', '\'']) {
                found.push(Broken {
                    asked: format!("\"{joined}\""),
                    parts: parts.clone(),
                });
            }
        }
        if end != line.trim_end().len() {
            break;
        }
    }
    found
}

/// Everything a pane's screen asks to be looked up besides its rows: hyperlinks, and paths broken over rows.
pub fn screen_rows(pane: &crate::pane::Pane) -> Vec<String> {
    let lines = &pane.snapshot.lines;
    let broken = (0..lines.len()).flat_map(|row| broken_from(lines, row));
    let links = pane.links.iter();
    links
        .filter_map(|link| hyperlink_row(&link.url))
        .chain(broken.map(|broken| broken.asked))
        .collect()
}

/// The part of a broken path in row `row`, when the whole path names a file.
fn broken_in(
    cache: &LinkSegmentCache,
    folder: &str,
    lines: &[String],
    row: usize,
) -> Vec<(usize, usize, FileRef)> {
    (row.saturating_sub(PATH_ROWS - 1)..=row)
        .flat_map(|first| broken_from(lines, first))
        .filter_map(|broken| {
            let (_, start, end) = *broken.parts.iter().find(|(at, _, _)| *at == row)?;
            let found = cached_segments(cache, folder, &broken.asked)?;
            let file = found.iter().find_map(|segment| segment.link.clone())?;
            Some((start, end, file))
        })
        .collect()
}

/// The files that hyperlinks and broken paths lead to in screen row `row`, by their characters. Only files that were found
/// are given, and the line comes from the words, which may go on in the next row.
pub fn hyperlinked(
    cache: &LinkSegmentCache,
    folder: &str,
    pane: &crate::pane::Pane,
    row: usize,
) -> Vec<(usize, usize, FileRef)> {
    let here = |link: &LinkRun| usize::from(link.row) == row;
    let lines = &pane.snapshot.lines;
    // A reordered row no longer lines up with the columns the links name.
    if lines
        .get(row)
        .is_none_or(|raw| pane.display_line(raw) != *raw)
    {
        return Vec::new();
    }
    let links = pane.links.iter().enumerate();
    let mut files: Vec<_> = links
        .filter(|(_, link)| here(link))
        .filter_map(|(at, link)| {
            let asked = hyperlink_row(&link.url)?;
            let found = cached_segments(cache, folder, &asked)?;
            let file = found.iter().find_map(|segment| segment.link.clone())?;
            let words = words_of(pane, at);
            let (line, column) =
                split_location(&words).map_or((None, None), |(_, line, column)| (line, column));
            let start = usize::from(link.col);
            let end = start + usize::from(link.len);
            Some((
                start,
                end,
                FileRef {
                    line,
                    column,
                    ..file
                },
            ))
        })
        .collect();
    files.extend(broken_in(cache, folder, lines, row));
    files
}

/// The words of link `at`, with the parts of it in the rows before and after.
fn words_of(pane: &crate::pane::Pane, at: usize) -> String {
    let links = &pane.links;
    let goes_on = |one: &LinkRun, next: &LinkRun| one.url == next.url && one.row + 1 == next.row;
    let mut first = at;
    while first > 0 && goes_on(&links[first - 1], &links[first]) {
        first -= 1;
    }
    let mut last = at;
    while last + 1 < links.len() && goes_on(&links[last], &links[last + 1]) {
        last += 1;
    }
    links[first..=last]
        .iter()
        .filter_map(|link| {
            let line = pane.snapshot.lines.get(usize::from(link.row))?;
            let words = line.chars().skip(usize::from(link.col));
            Some(words.take(usize::from(link.len)).collect::<String>())
        })
        .collect()
}

/// The file a text names at its start. Nothing is looked at here; opening it checks the path.
pub fn first_ref(text: &str) -> Option<FileRef> {
    let line = text.trim().lines().next()?;
    let (start, end) = tokens(line).into_iter().next()?;
    let (path, at, column) = split_location(line.get(start..end)?)?;
    // Stricter than a link's test: a word that only ends in a colon offers nothing to open.
    let named = path.contains(['/', '\\']) || Path::new(path).extension().is_some();
    (start == 0 && named).then(|| FileRef {
        path: path.replace('\\', "/"),
        line: at,
        column,
    })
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
    existing_file_segments_for_rows(root, &[text.to_string()])
        .0
        .into_iter()
        .next()
        .unwrap_or_else(|| {
            vec![Segment {
                text: text.to_string(),
                link: None,
            }]
        })
}

/// Checks each distinct path once while preparing the visible rows for one pane.
pub fn existing_file_segments_for_rows(root: &Path, rows: &[String]) -> (Vec<Vec<Segment>>, usize) {
    let home = dawsha_system::home_dir();
    let mut resolved = std::collections::HashMap::new();
    let mut found = |candidate: &str| {
        if let Some(known) = resolved.get(candidate) {
            return Option::is_some(known);
        }
        let result = existing_project_file(root, candidate)
            .or_else(|| existing_outside_file(home.as_deref(), candidate));
        let exists = result.is_some();
        resolved.insert(candidate.to_string(), result);
        exists
    };
    for text in rows {
        let words: Vec<(usize, usize)> = tokens(text).into_iter().take(MAX_WORDS).collect();
        for (at, (start, end)) in words.iter().enumerate() {
            let Some((candidate, _, _)) = split_location(&text[*start..*end]) else {
                continue;
            };
            if looks_like_file_path(candidate) && !found(candidate) {
                // Stops at the first name that exists.
                let _ = spaced(text, &words, at).any(|(_, _, longer)| found(longer));
            }
        }
    }
    let checks = resolved.len();
    (
        rows.iter()
            .map(|text| segments_from_lookup(text, &resolved))
            .collect(),
        checks,
    )
}

/// The most words of one row that are looked at, and the most a name with spaces may add to a path.
const MAX_WORDS: usize = 40;
const MAX_NAME_WORDS: usize = 8;

/// The longer paths a word may start when a name in it has spaces: `C:\\out\\Your` can be `C:\\out\\Your notes.png`.
/// Only a word that already names a folder is continued, and only up to a word that ends like a file name.
fn spaced<'a>(
    text: &'a str,
    words: &'a [(usize, usize)],
    at: usize,
) -> impl Iterator<Item = (usize, usize, &'a str)> {
    let start = words[at].0;
    let folder = text[start..words[at].1].contains(['/', '\\']);
    let more = if folder { MAX_NAME_WORDS } else { 0 };
    words
        .iter()
        .enumerate()
        .skip(at + 1)
        .take(more)
        .filter_map(move |(last, (_, end))| {
            let (path, _, _) = split_location(text.get(start..*end)?)?;
            Path::new(path).extension()?;
            Some((last, *end, path))
        })
}

fn looks_like_file_path(candidate: &str) -> bool {
    has_path_candidate(candidate) || Path::new(candidate).extension().is_some()
}

fn segments_from_lookup(
    text: &str,
    resolved: &std::collections::HashMap<String, Option<String>>,
) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut cursor = 0;
    let words: Vec<(usize, usize)> = tokens(text).into_iter().take(MAX_WORDS).collect();
    let exists = |path: &str| resolved.get(path).is_some_and(Option::is_some);
    let mut next = 0;
    while let Some(&(start, short_end)) = words.get(next) {
        let alone =
            split_location(&text[start..short_end]).is_some_and(|(path, _, _)| exists(path));
        let longer = (!alone)
            .then(|| spaced(text, &words, next).find(|(_, _, path)| exists(path)))
            .flatten();
        let (last, end) = longer.map_or((next, short_end), |(last, end, _)| (last, end));
        next = last + 1;
        if start > cursor {
            segments.push(Segment {
                text: text[cursor..start].to_string(),
                link: None,
            });
        }
        let token = &text[start..end];
        if let Some((path, line, column)) = split_location(token) {
            if let Some(relative) = resolved.get(path).and_then(Clone::clone) {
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
    if let (Some(middle), Some(prefix)) = (suffix.next(), suffix.next()) {
        if let (Some(line), Some(column)) = (positive(Some(middle)), positive(Some(last))) {
            return Some((prefix, Some(line), Some(column)));
        }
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

/// The full name of a file outside the project that the output names in full or from the home folder (`~`).
/// A path that only climbs out of the project is not one, and nothing that leads to a network share is followed.
pub fn existing_outside_file(home: Option<&Path>, candidate: &str) -> Option<String> {
    let path = match candidate.strip_prefix('~') {
        Some(rest) => home?.join(rest.strip_prefix(['/', '\\'])?),
        None => PathBuf::from(candidate),
    };
    if !path.is_absolute() || !is_local(Path::new(candidate)) || !stays_local(&path) {
        return None;
    }
    let full = path.canonicalize().ok()?;
    let full = full.is_file().then(|| full.to_string_lossy())?;
    let full = full.strip_prefix(r"\\?\").unwrap_or(&full);
    is_local(Path::new(full)).then(|| full.replace('\\', "/"))
}

fn existing_project_file(root: &Path, candidate: &str) -> Option<String> {
    existing_project_file_with(root, candidate, |path| path.canonicalize())
}

/// The project-relative name of a file a terminal or chat printed, with the resolving call supplied
/// by the caller. A network or device path is refused before it is made.
pub fn existing_project_file_with(
    root: &Path,
    candidate: &str,
    mut canonicalize: impl FnMut(&Path) -> std::io::Result<PathBuf>,
) -> Option<String> {
    // Joining keeps a share or device name the candidate brings, so one check covers both.
    let asked = root.join(candidate);
    if !is_local(root) || !is_local(Path::new(candidate)) || !is_local(&asked) {
        return None;
    }
    let root = canonicalize(root).ok().filter(|root| is_local(root))?;
    let path = PathBuf::from(candidate);
    let full = if path.is_absolute() {
        canonicalize(&path).ok()?
    } else {
        canonicalize(&root.join(path)).ok()?
    };
    if !full.starts_with(&root) || !full.is_file() {
        return None;
    }
    full.strip_prefix(root)
        .ok()
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
}
