//! Replace in files, preview side: the edits each matching file would get, before anything is written.

use crate::search::{matcher_for, search_files, validate_search, Matcher, SearchRequest};
use dawsha_workspace::{read_project_file, resolve_project_file, MAX_READ_BYTES};
use regex::Regex;

const MAX_PREVIEW_MULTIPLIER: usize = 16;
const MAX_EDITS: usize = 10_000;

fn max_read() -> usize {
    usize::try_from(MAX_READ_BYTES).unwrap_or(usize::MAX)
}

/// One replacement: a 1-based range of one line with the text that takes its place (columns count UTF-16 units, as the editor does).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub line: usize,
    pub column: usize,
    pub end_line: usize,
    pub end_column: usize,
    pub new_text: String,
}

/// What one file would change: its real project path, the modified time it was read with, its edits, and its text as it is now.
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewFile {
    pub path: String,
    pub expected_mtime: f64,
    pub edits: Vec<TextEdit>,
    pub matches: usize,
    pub original: String,
}

/// The preview of a replace-in-files request: every changed file, and whether the search stopped at a limit.
#[derive(Debug, Clone, PartialEq)]
pub struct ReplacePreview {
    pub files: Vec<PreviewFile>,
    pub truncated: bool,
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn group_text<'t>(caps: &regex::Captures<'t>, index: usize) -> &'t str {
    caps.get(index).map_or("", |found| found.as_str())
}

/// Expands one `$` token of a replacement the way JavaScript does: `$$`, `$&`, `` $` ``, `$'`, `$<name>`, `$n` and `$nn`.
fn expand_token(
    token: &str,
    key: &str,
    caps: &regex::Captures<'_>,
    line: &str,
    has_names: bool,
) -> String {
    let whole = caps.get(0);
    match key {
        "$" => "$".to_string(),
        "&" => whole.map_or(String::new(), |found| found.as_str().to_string()),
        "`" => whole.map_or(String::new(), |found| line[..found.start()].to_string()),
        "'" => whole.map_or(String::new(), |found| line[found.end()..].to_string()),
        _ if key.starts_with('<') => {
            if !has_names {
                return token.to_string();
            }
            let name = &key[1..key.len() - 1];
            caps.name(name)
                .map_or(String::new(), |found| found.as_str().to_string())
        }
        _ => {
            let groups = caps.len();
            if let Ok(number) = key.parse::<usize>() {
                if number > 0 && number < groups {
                    return group_text(caps, number).to_string();
                }
            }
            let first = key
                .chars()
                .next()
                .and_then(|c| c.to_digit(10))
                .and_then(|digit| usize::try_from(digit).ok())
                .unwrap_or(0);
            if key.len() == 2 && first > 0 && first < groups {
                format!("{}{}", group_text(caps, first), &key[1..])
            } else {
                token.to_string()
            }
        }
    }
}

/// The replacement text for one match, with `$` patterns expanded in regex mode.
fn substitution(
    template: &str,
    caps: &regex::Captures<'_>,
    line: &str,
    has_names: bool,
) -> Result<String, String> {
    let token_pattern =
        Regex::new(r"\$(\$|&|`|'|<[^>]*>|\d{1,2})").map_err(|error| error.to_string())?;
    let mut out = String::new();
    let mut from = 0;
    for token in token_pattern.captures_iter(template) {
        let Some(whole) = token.get(0) else {
            continue;
        };
        out.push_str(&template[from..whole.start()]);
        let key = token.get(1).map_or("", |found| found.as_str());
        out.push_str(&expand_token(whole.as_str(), key, caps, line, has_names));
        from = whole.end();
        if out.len() > max_read() {
            return Err("Replacement expansion is too large to save.".to_string());
        }
    }
    out.push_str(&template[from..]);
    Ok(out)
}

/// The edits for every match in a text, in line order. Stops with an error past `room` edits or when the output gets too big.
pub fn line_edits(
    text: &str,
    matcher: &Matcher,
    replacement: &str,
    regex_mode: bool,
    room: usize,
) -> Result<Vec<TextEdit>, String> {
    let breaks = Regex::new(r"\r\n|\r|\n").map_err(|error| error.to_string())?;
    let has_names = matcher.has_named_groups();
    let mut edits = Vec::new();
    let mut bytes = text.len();
    for (index, line) in breaks.split(text).enumerate() {
        for caps in matcher.captures(line) {
            let Some(whole) = caps.get(0) else {
                continue;
            };
            if edits.len() >= room {
                return Err("Too many replacement matches. Narrow the search.".to_string());
            }
            let new_text = if regex_mode {
                substitution(replacement, &caps, line, has_names)?
            } else {
                replacement.to_string()
            };
            bytes = bytes
                .saturating_add(new_text.len())
                .saturating_sub(whole.as_str().len());
            if bytes > max_read() {
                return Err("Replacement output is too large to save.".to_string());
            }
            edits.push(TextEdit {
                line: index + 1,
                column: utf16_len(&line[..whole.start()]) + 1,
                end_line: index + 1,
                end_column: utf16_len(&line[..whole.end()]) + 1,
                new_text,
            });
        }
    }
    Ok(edits)
}

/// Previews a replace-in-files request. The request is searched, and each matching file is read and turned into its edits;
/// nothing is written.
pub fn replace_preview(
    folder: &str,
    request: SearchRequest,
    replacement: &str,
) -> Result<ReplacePreview, String> {
    let checked = validate_search(request)?;
    if replacement.len() > max_read() {
        return Err("Invalid replacement.".to_string());
    }
    let found = search_files(folder, checked.clone())?;
    let matcher =
        matcher_for(&checked).ok_or_else(|| "Not a valid regular expression.".to_string())?;
    let mut files: Vec<PreviewFile> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut remaining = MAX_EDITS;
    let mut total_bytes = 0usize;
    for file in &found.files {
        let target = resolve_project_file(folder, &file.path)
            .map_err(|_| format!("Could not preview {}. Search again.", file.path))?;
        if seen.contains(&target.real_rel) {
            continue;
        }
        let read = read_project_file(folder, &target.real_rel)
            .map_err(|_| format!("Could not preview {}. Search again.", file.path))?;
        let Some(text) = read.text.clone() else {
            return Err(format!("Could not preview {}. Search again.", file.path));
        };
        let edits = line_edits(&text, &matcher, replacement, checked.regex, remaining)?;
        remaining = remaining.saturating_sub(edits.len());
        total_bytes += text.len() + edits.iter().map(|edit| edit.new_text.len()).sum::<usize>();
        if total_bytes > MAX_PREVIEW_MULTIPLIER * max_read() {
            return Err(
                "Replacement preview exceeds its byte budget. Narrow the search.".to_string(),
            );
        }
        if edits.is_empty() {
            continue;
        }
        let matches = edits.len();
        seen.push(target.real_rel.clone());
        files.push(PreviewFile {
            path: target.real_rel,
            expected_mtime: read.mtime_ms,
            edits,
            matches,
            original: text,
        });
    }
    Ok(ReplacePreview {
        files,
        truncated: found.truncated,
    })
}
