//! What a release is made of before anything goes out: versions, the drafted notes, the version a project writes in its
//! own manifest, and what its workflows do with a tag.

use crate::watch::{Bucket, WatchCheck};

/// The most characters drafted or suggested notes hold.
pub const NOTES_LIMIT: usize = 8_000;
/// The files a project writes its version in, at its top folder.
pub const MANIFESTS: [&str; 3] = ["package.json", "Cargo.toml", "pyproject.toml"];
const RELEASE_WORKFLOW_MARKS: [&str; 6] = [
    "gh release",
    "softprops/action-gh-release",
    "actions/create-release",
    "ncipollo/release-action",
    "tauri-action",
    "goreleaser",
];

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// `1.2.3` or `v1.2.3`; anything else, a pre-release included, is not a release version.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.').map(|part| {
            let digits =
                !part.is_empty() && part.len() <= 9 && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse::<u32>().ok()).flatten()
        });
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    pub fn words(self) -> String {
        format!("{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The newest version tag, as it is written.
pub fn newest_tag<'a>(tags: impl IntoIterator<Item = &'a str>) -> Option<String> {
    tags.into_iter()
        .filter_map(|tag| Version::parse(tag).map(|version| (version, tag)))
        .max_by_key(|(version, _)| *version)
        .map(|(_, tag)| tag.to_owned())
}

/// The next patch and the next minor after the newest tag, or the two usual first versions.
pub fn proposals(newest: Option<&str>) -> Vec<String> {
    match newest.and_then(Version::parse) {
        Some(Version(major, minor, patch)) => vec![
            Version(major, minor, patch.saturating_add(1)).words(),
            Version(major, minor.saturating_add(1), 0).words(),
        ],
        None => vec!["0.1.0".to_owned(), "1.0.0".to_owned()],
    }
}

/// The tag of a version, written the way the newest one is. `v` leads when there is none.
pub fn tag_of(version: &str, newest: Option<&str>) -> String {
    match newest {
        Some(tag) if !tag.starts_with('v') => version.to_owned(),
        _ => format!("v{version}"),
    }
}

/// The version written in one manifest.
pub fn manifest_version(file: &str, text: &str) -> Option<String> {
    if file.ends_with(".json") {
        let value: serde_json::Value = serde_json::from_str(text).ok()?;
        return value.get("version")?.as_str().map(str::to_owned);
    }
    let sections: &[&str] = if file.ends_with("Cargo.toml") {
        &["[package]", "[workspace.package]"]
    } else {
        &["[project]", "[tool.poetry]"]
    };
    let mut inside = false;
    text.lines().map(str::trim).find_map(|line| {
        if line.starts_with('[') {
            inside = sections.contains(&line);
            return None;
        }
        let (key, value) = line.split_once('=')?;
        let quoted = value.trim().strip_prefix('"')?.split('"').next()?;
        (inside && key.trim() == "version").then(|| quoted.to_owned())
    })
}

/// Whether this workflow makes the release when a tag is pushed.
pub fn releases_on_tag(workflow: &str) -> bool {
    workflow
        .lines()
        .any(|line| line.trim() == "tags:" || line.trim().starts_with("tags: "))
        && RELEASE_WORKFLOW_MARKS
            .iter()
            .any(|mark| workflow.contains(mark))
}

/// Whether this workflow puts checks on a pull request.
pub fn checks_pull_requests(workflow: &str) -> bool {
    workflow.lines().any(|line| {
        let line = line.trim();
        line.starts_with("pull_request:")
            || (line.starts_with("on:") && line.contains("pull_request"))
            || line == "- pull_request"
    })
}

/// Notes written from the merged work, and how many fixes it holds.
pub fn draft_notes<'a>(
    messages: impl IntoIterator<Item = &'a str>,
    title: &str,
) -> (String, usize) {
    let (mut new, mut fixed, mut also) = (Vec::new(), Vec::new(), Vec::new());
    for message in messages {
        let subject = message.lines().next().unwrap_or("").trim();
        if subject.is_empty() || subject.starts_with("Merge ") {
            continue;
        }
        let (kind, words) = split_subject(subject);
        let list = match kind {
            "feat" => &mut new,
            "fix" => &mut fixed,
            "chore" | "ci" | "test" | "docs" | "build" | "style" => continue,
            _ => &mut also,
        };
        let line = sentence(words);
        if !line.is_empty() && !list.contains(&line) {
            list.push(line);
        }
    }
    let fixes = fixed.len();
    let mut groups: Vec<String> = [("New", new), ("Fixed", fixed), ("Also", also)]
        .into_iter()
        .filter(|(_, lines)| !lines.is_empty())
        .map(|(head, lines)| format!("{head}\n{}", lines.join("\n")))
        .collect();
    if groups.is_empty() {
        groups.push(sentence(title));
    }
    let notes = groups.join("\n\n").chars().take(NOTES_LIMIT).collect();
    (notes, fixes)
}

fn split_subject(subject: &str) -> (&str, &str) {
    let Some((head, words)) = subject.split_once(": ") else {
        return ("", subject);
    };
    let kind = head.split(['(', '!']).next().unwrap_or("");
    if kind.is_empty() || !kind.bytes().all(|b| b.is_ascii_lowercase()) {
        return ("", subject);
    }
    (kind, words)
}

fn sentence(words: &str) -> String {
    let words = match words.rsplit_once(" (#") {
        Some((before, number)) if number.ends_with(')') => before,
        _ => words,
    };
    let mut letters = words.trim().chars();
    let Some(first) = letters.next() else {
        return String::new();
    };
    let mut line: String = first.to_uppercase().chain(letters).collect();
    if !line.ends_with(['.', '!', '?']) {
        line.push('.');
    }
    line
}

/// Passed, running and failed checks; skipped ones count in none.
pub fn check_counts(checks: &[WatchCheck]) -> (usize, usize, usize) {
    let count = |bucket| checks.iter().filter(|c| c.bucket == bucket).count();
    (
        count(Bucket::Pass),
        count(Bucket::Pending),
        count(Bucket::Fail),
    )
}
