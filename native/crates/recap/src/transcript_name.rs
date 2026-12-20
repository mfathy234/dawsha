//! Names transcript files: the project, the title or the agent, and the local date, with the characters Windows rejects removed.

use crate::transcript::{clean_text, Format};
use chrono::{DateTime, Local};
use dawsha_usage::time::date_key;

const PROJECT_MAX: usize = 40;
const TITLE_MAX: usize = 50;
const AGENT_MAX: usize = 20;
const ILLEGAL: [char; 9] = ['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

fn is_separator(c: char) -> bool {
    ILLEGAL.contains(&c) || c <= '\u{1f}' || c.is_whitespace()
}

/// One part of a file name: runs of spaces and rejected characters become one dash, and the result is cut to `limit` characters.
pub fn sanitize_name_part(text: &str, limit: usize) -> String {
    let mut dashed = String::new();
    for c in clean_text(text).chars() {
        if is_separator(c) {
            if !dashed.ends_with('-') {
                dashed.push('-');
            }
        } else {
            dashed.push(c);
        }
    }
    let trimmed = dashed.trim_matches(|c| c == '-' || c == '.');
    let head: String = trimmed.chars().take(limit).collect();
    head.trim_end_matches(['-', '.']).to_string()
}

/// `project-title-YYYY-MM-DD.md`, with the agent in place of an empty title and the extension from the format.
pub fn transcript_file_name(
    project: &str,
    title: Option<&str>,
    agent: &str,
    now: DateTime<Local>,
    format: Format,
) -> String {
    let extension = match format {
        Format::Markdown => "md",
        Format::Html => "html",
    };
    let title_part = sanitize_name_part(title.unwrap_or(""), TITLE_MAX);
    let title_part = if title_part.is_empty() {
        sanitize_name_part(agent, AGENT_MAX)
    } else {
        title_part
    };
    let parts = [
        sanitize_name_part(project, PROJECT_MAX),
        title_part,
        date_key(now.date_naive()),
    ];
    let name = parts
        .iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join("-");
    format!("{name}.{extension}")
}

/// The format a path asks for: HTML for `.html` and `.htm` in any case, Markdown otherwise.
pub fn format_from_path(path: &str) -> Format {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".html") || lower.ends_with(".htm") {
        Format::Html
    } else {
        Format::Markdown
    }
}
