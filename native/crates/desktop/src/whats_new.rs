//! The release notes the app ships with, and what Electron saves about updates: automatic checks and the last version seen.

use crate::update_check::is_newer;
use serde_json::{Map, Value};

const CHANGELOG: &str = include_str!("../../../../CHANGELOG.md");

/// One release's notes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub version: String,
    pub date: String,
    /// The headings ("Added", "Fixed") with their points.
    pub sections: Vec<(String, Vec<String>)>,
}

/// Bold marks and code ticks are dropped: the notes are shown as plain text.
fn plain(text: &str) -> String {
    text.replace("**", "").replace('`', "")
}

/// Reads "## [1.2.3] - date", "### Heading" and "- point" lines; wrapped points are joined.
pub fn parse_changelog(text: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            let version = head
                .strip_prefix('[')
                .and_then(|rest| rest.split_once(']'))
                .filter(|(version, _)| version.starts_with(|c: char| c.is_ascii_digit()));
            open = version.is_some();
            if let Some((version, rest)) = version {
                entries.push(Entry {
                    version: version.into(),
                    date: rest.trim().trim_start_matches('-').trim().into(),
                    sections: Vec::new(),
                });
            }
            continue;
        }
        let Some(entry) = entries.last_mut().filter(|_| open) else {
            continue;
        };
        if let Some(heading) = line.strip_prefix("### ") {
            entry.sections.push((heading.trim().into(), Vec::new()));
        } else if let Some((_, points)) = entry.sections.last_mut() {
            if let Some(point) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                points.push(plain(point.trim()));
            } else if line.starts_with(' ') && !line.trim().is_empty() {
                if let Some(last) = points.last_mut() {
                    last.push(' ');
                    last.push_str(&plain(line.trim()));
                }
            }
        }
    }
    entries
}

/// The releases up to the running version, newest first.
pub fn entries_up_to(current: &str) -> Vec<Entry> {
    parse_changelog(CHANGELOG)
        .into_iter()
        .filter(|entry| !is_newer(&entry.version, current))
        .collect()
}

/// Checks are on unless turned off, as in Electron.
pub(crate) fn parse(obj: &Map<String, Value>) -> (bool, Option<String>) {
    let checks = obj.get("autoUpdateCheck").and_then(Value::as_bool) != Some(false);
    let seen = obj
        .get("lastSeenVersion")
        .and_then(Value::as_str)
        .filter(|version| !version.is_empty())
        .map(str::to_string);
    (checks, seen)
}

pub(crate) fn write(checks: bool, seen: Option<&str>, obj: &mut Map<String, Value>) {
    obj.insert("autoUpdateCheck".into(), checks.into());
    if let Some(seen) = seen {
        obj.insert("lastSeenVersion".into(), seen.into());
    }
}
