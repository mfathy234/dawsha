//! Coverage reports: Cobertura (coverlet) and lcov, merged per file and looked up by a project-relative path.

use crate::model::TestCoverageLine;
use crate::pattern::{is_match, Pattern};
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// Lines of each file, in the order the files were first seen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoverageMap {
    files: Vec<(String, BTreeMap<u32, TestCoverageLine>)>,
}

static SOURCE: Pattern = LazyLock::new(|| Regex::new(r"<source>([^<]*)</source>").ok());
static CLASS: Pattern = LazyLock::new(|| Regex::new(r"(?s)<class\b([^>]*?)>(.*?)</class>").ok());
static CLASS_FILENAME: Pattern = LazyLock::new(|| Regex::new(r#"\bfilename="([^"]*)""#).ok());
static LINE: Pattern = LazyLock::new(|| Regex::new(r"<line\b([^>]*?)/?>").ok());
static LINE_NUMBER: Pattern = LazyLock::new(|| Regex::new(r#"\bnumber="(\d+)""#).ok());
static LINE_HITS: Pattern = LazyLock::new(|| Regex::new(r#"\bhits="(\d+)""#).ok());
static LINE_BRANCH: Pattern = LazyLock::new(|| Regex::new(r#"condition-coverage="(\d+)%"#).ok());
static ABSOLUTE: Pattern = LazyLock::new(|| Regex::new(r"^(?:[A-Za-z]:)?[\\/]").ok());

fn norm(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    slashed
        .strip_prefix("./")
        .map(str::to_owned)
        .unwrap_or(slashed)
}

/// The first capture group of a pattern in `text`, as text.
fn group(pattern: &Pattern, text: &str, index: usize) -> Option<String> {
    pattern
        .as_ref()?
        .captures(text)?
        .get(index)
        .map(|m| m.as_str().to_owned())
}

impl CoverageMap {
    /// An empty map.
    pub fn new() -> Self {
        Self::default()
    }

    fn put(&mut self, file: &str, line: u32, hits: u64, partial: bool) {
        let key = norm(file);
        let index = match self.files.iter().position(|(name, _)| *name == key) {
            Some(index) => index,
            None => {
                self.files.push((key, BTreeMap::new()));
                self.files.len() - 1
            }
        };
        let lines = &mut self.files[index].1;
        let known = lines.get(&line).copied();
        let total = known.map_or(0, |row| row.hits).saturating_add(hits);
        let partial = partial || known.is_some_and(|row| row.partial);
        lines.insert(
            line,
            TestCoverageLine {
                line,
                hits: total,
                partial,
            },
        );
    }

    /// The files in this map, in the order they were first seen.
    pub fn files(&self) -> impl Iterator<Item = (&str, Vec<TestCoverageLine>)> {
        self.files
            .iter()
            .map(|(name, lines)| (name.as_str(), lines.values().copied().collect()))
    }
}

fn attr_number(attrs: &str, pattern: &Pattern) -> Option<u64> {
    group(pattern, attrs, 1)?.parse::<u64>().ok()
}

/// Reads a Cobertura report: each class's file and its lines, partial when a branch was not fully covered.
pub fn parse_cobertura(xml: &str) -> CoverageMap {
    let mut map = CoverageMap::new();
    let sources: Vec<String> = pattern_all(&SOURCE, xml)
        .into_iter()
        .map(|source| norm(&source).trim_end_matches('/').to_owned())
        .collect();
    let Some(classes) = re_of(&CLASS) else {
        return map;
    };
    for class in classes.captures_iter(xml) {
        let attrs = class.get(1).map_or("", |m| m.as_str());
        let body = class.get(2).map_or("", |m| m.as_str());
        let Some(filename) = group(&CLASS_FILENAME, attrs, 1) else {
            continue;
        };
        let absolute = is_match(&ABSOLUTE, &filename) || sources.is_empty();
        let file = match sources.first() {
            Some(source) if !absolute => format!("{source}/{filename}"),
            _ => filename,
        };
        let Some(lines) = re_of(&LINE) else {
            continue;
        };
        for line in lines.captures_iter(body) {
            let attrs = line.get(1).map_or("", |m| m.as_str());
            let Some(number) = attr_number(attrs, &LINE_NUMBER) else {
                continue;
            };
            let hits = attr_number(attrs, &LINE_HITS).unwrap_or(0);
            let branch = group(&LINE_BRANCH, attrs, 1).and_then(|value| value.parse::<u64>().ok());
            let partial = hits > 0 && branch.is_some_and(|percent| percent < 100);
            if let Ok(number) = u32::try_from(number) {
                map.put(&file, number, hits, partial);
            }
        }
    }
    map
}

fn re_of(pattern: &Pattern) -> Option<&Regex> {
    pattern.as_ref()
}

fn pattern_all(pattern_ref: &Pattern, text: &str) -> Vec<String> {
    match re_of(pattern_ref) {
        Some(re) => re
            .captures_iter(text)
            .filter_map(|captures| captures.get(1).map(|m| m.as_str().to_owned()))
            .collect(),
        None => Vec::new(),
    }
}

/// Reads an lcov file: a line is partial when one of its branches was never taken.
pub fn parse_lcov(text: &str) -> CoverageMap {
    let mut map = CoverageMap::new();
    let mut file = String::new();
    let mut missed: Vec<u32> = Vec::new();
    let mut lines: Vec<(u32, u64)> = Vec::new();
    for raw in text.lines() {
        if let Some(rest) = raw.strip_prefix("SF:") {
            file = rest.trim().to_owned();
        } else if let Some(rest) = raw.strip_prefix("DA:") {
            let mut cells = rest.split(',');
            let line = cells.next().and_then(|v| v.parse::<u32>().ok());
            let hits = cells
                .next()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            if let Some(line) = line {
                lines.push((line, hits));
            }
        } else if let Some(rest) = raw.strip_prefix("BRDA:") {
            let cells: Vec<&str> = rest.split(',').collect();
            let taken = cells.get(3).copied().unwrap_or("");
            let line = cells.first().and_then(|v| v.parse::<u32>().ok());
            if let Some(line) = line {
                if taken == "-" || taken.parse::<u64>().ok() == Some(0) {
                    missed.push(line);
                }
            }
        } else if raw == "end_of_record" {
            if !file.is_empty() {
                for (line, hits) in lines.drain(..) {
                    map.put(&file, line, hits, hits > 0 && missed.contains(&line));
                }
                missed.clear();
            }
            file.clear();
        }
    }
    map
}

/// The lines of a project-relative path, looked up in a map whose keys may be absolute or relative to another root.
pub fn coverage_for(map: &CoverageMap, rel: &str, folder: &str) -> Vec<TestCoverageLine> {
    let target = norm(rel).to_lowercase();
    let root = norm(folder).trim_end_matches('/').to_lowercase();
    for (key, lines) in map.files() {
        let lower = key.to_lowercase();
        let hit = lower == target
            || lower == format!("{root}/{target}")
            || lower.ends_with(&format!("/{target}"))
            || target.ends_with(&format!("/{lower}"));
        if hit {
            let mut sorted = lines;
            sorted.sort_by_key(|row| row.line);
            return sorted;
        }
    }
    Vec::new()
}

/// Adds the lines of `from` into `into`, summing hits.
pub fn merge_coverage(into: &mut CoverageMap, from: &CoverageMap) {
    for (file, lines) in from.files() {
        for row in lines {
            into.put(file, row.line, row.hits, row.partial);
        }
    }
}

/// The share of lines with at least one hit, rounded.
pub fn covered_percent(lines: &[TestCoverageLine]) -> u64 {
    if lines.is_empty() {
        return 0;
    }
    let covered = lines.iter().filter(|row| row.hits > 0).count();
    let percent = (covered as f64 / lines.len() as f64) * 100.0;
    percent.round() as u64
}
