//! Regex evaluation with bounded output, match groups, and JavaScript-style flags.

use fancy_regex::RegexBuilder;
use std::collections::BTreeMap;

/// A named regex preset shown by the Electron Regex tester.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegexPreset {
    /// Stable preset identifier.
    pub id: &'static str,
    /// Button label.
    pub label: &'static str,
    /// Regular expression pattern.
    pub pattern: &'static str,
    /// Initial JavaScript-compatible flags.
    pub flags: &'static str,
    /// Example text loaded with the preset.
    pub sample: &'static str,
}

/// Returns the six presets offered by Electron's Regex tester.
pub fn regex_presets() -> &'static [RegexPreset] {
    &[
        RegexPreset { id: "email", label: "Email", pattern: r"(?<user>[a-zA-Z0-9._%+-]+)@(?<domain>[a-zA-Z0-9.-]+\.[a-zA-Z]{2,})", flags: "g", sample: "Contact support@dawsha.dev or alice.chen+dev@example.co.uk for access." },
        RegexPreset { id: "uuid", label: "UUID", pattern: r"\b[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}\b", flags: "gi", sample: "Request 550e8400-e29b-41d4-a716-446655440000 matched session 123e4567-e89b-12d3-a456-426614174000." },
        RegexPreset { id: "url", label: "URL", pattern: r"https?:\/\/(?<host>[^\s/:?#]+)(?::(?<port>\d+))?(?<path>\/[^\s?#]*)?(?:\?(?<query>[^\s#]*))?", flags: "g", sample: "Fetch https://api.example.com:8443/v2/users?active=true or http://localhost:3000/health" },
        RegexPreset { id: "ipv4", label: "IPv4", pattern: r"\b(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(?:\.(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}\b", flags: "g", sample: "Allowed: 192.168.1.10, 10.0.0.1, 127.0.0.1. Invalid: 999.10.0.1." },
        RegexPreset { id: "semver", label: "Semver", pattern: r"v?(?<major>0|[1-9]\d*)\.(?<minor>0|[1-9]\d*)\.(?<patch>0|[1-9]\d*)(?:-(?<prerelease>[0-9A-Za-z.-]+))?", flags: "g", sample: "Upgraded from 1.16.3 to v1.16.4-rc.1 (next: 2.0.0)." },
        RegexPreset { id: "iso-date", label: "ISO Date", pattern: r"(?<year>\d{4})-(?<month>0[1-9]|1[0-2])-(?<day>0[1-9]|[12]\d|3[01])(?:T(?<time>\d{2}:\d{2}:\d{2}(?:\.\d+)?)(?:Z|[+-]\d{2}:\d{2})?)?", flags: "g", sample: "Deploy window: 2026-12-17T16:43:05Z until 2026-12-18." },
    ]
}

/// One match and its byte offsets into the input string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexMatch {
    /// Zero-based match index.
    pub index: usize,
    /// Starting byte offset in the Rust UTF-8 input string.
    pub start: usize,
    /// Ending byte offset in the Rust UTF-8 input string.
    pub end: usize,
    /// Full matched text.
    pub matched: String,
    /// Captured groups in numeric order.
    pub groups: Vec<Option<String>>,
    /// Captured groups keyed by their names.
    pub named_groups: BTreeMap<String, Option<String>>,
}
/// Regex results, replacement preview, and whether the output hit its cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegexEvaluation {
    /// Match details, capped at 500.
    pub matches: Vec<RegexMatch>,
    /// Whether another match existed past the cap.
    pub truncated: bool,
    /// Replacement preview when a replacement string was supplied.
    pub replaced: Option<String>,
}

/// Evaluates a pattern with `g`, `i`, `m`, `s`, and `u` flags, capped at 500 matches.
pub fn evaluate_regex(
    pattern: &str,
    flags: &str,
    input: &str,
    replacement: Option<&str>,
) -> Result<RegexEvaluation, String> {
    let mut seen = String::new();
    for flag in flags.chars() {
        if !"gimsu".contains(flag) {
            return Err(format!("Invalid regular expression flag: {flag}"));
        }
        if seen.contains(flag) {
            return Err(format!("Duplicate regular expression flag: {flag}"));
        }
        seen.push(flag);
    }
    if pattern.is_empty() {
        return Ok(RegexEvaluation {
            matches: Vec::new(),
            truncated: false,
            replaced: replacement.map(|_| input.to_string()),
        });
    }
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(seen.contains('i'))
        .multi_line(seen.contains('m'))
        .dot_matches_new_line(seen.contains('s'))
        .build()
        .map_err(|error| error.to_string())?;
    let mut matches = Vec::new();
    let mut cursor = 0;
    while let Some(captures) = regex
        .captures_from_pos(input, cursor)
        .map_err(|error| error.to_string())?
    {
        let whole = captures
            .get(0)
            .ok_or_else(|| "A regex match was missing its text.".to_string())?;
        let index = matches.len();
        let groups = (1..captures.len())
            .map(|group| captures.get(group).map(|m| m.as_str().to_string()))
            .collect();
        let mut named_groups = BTreeMap::new();
        for name in regex.capture_names().flatten() {
            named_groups.insert(
                name.to_string(),
                captures.name(name).map(|m| m.as_str().to_string()),
            );
        }
        matches.push(RegexMatch {
            index,
            start: whole.start(),
            end: whole.end(),
            matched: whole.as_str().to_string(),
            groups,
            named_groups,
        });
        if !seen.contains('g') || matches.len() >= 500 {
            break;
        }
        cursor = if whole.end() == whole.start() {
            next_char_boundary(input, whole.end())
        } else {
            whole.end()
        };
        if cursor > input.len() {
            break;
        }
    }
    let truncated = if seen.contains('g') && matches.len() == 500 {
        let cursor = matches.last().map_or(0, |item| {
            if item.end == item.start {
                next_char_boundary(input, item.end)
            } else {
                item.end
            }
        });
        cursor <= input.len()
            && regex
                .captures_from_pos(input, cursor)
                .map_err(|error| error.to_string())?
                .is_some()
    } else {
        false
    };
    let replaced = replacement.map(|value| {
        if seen.contains('g') {
            regex.replace_all(input, value).to_string()
        } else {
            regex.replace(input, value).to_string()
        }
    });
    Ok(RegexEvaluation {
        matches,
        truncated,
        replaced,
    })
}

fn next_char_boundary(text: &str, at: usize) -> usize {
    text.get(at..)
        .and_then(|tail| tail.chars().next())
        .map_or(text.len().saturating_add(1), |ch| at + ch.len_utf8())
}
