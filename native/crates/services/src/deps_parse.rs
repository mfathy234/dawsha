//! Parsers for each package manager's outdated report, the version bump of each package, and the check commands (shared/depsOutdated.ts).

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};

use serde_json::Value;

use crate::deps_outdated::{BumpKind, DepsCommand, DepsManager, OutdatedPackage};
use crate::patterns::{
    DOTNET_OUTDATED_ROW_RE, REQUIREMENT_COMMENT_RE, REQUIREMENT_NAME_RE, SEMVER_RE,
};

fn version_parts(version: &str) -> Option<[u64; 3]> {
    let trimmed = version.trim_start_matches(|c: char| !c.is_ascii_digit());
    let captures = SEMVER_RE.as_ref()?.captures(trimmed)?;
    let part = |index: usize| {
        captures
            .get(index)
            .map_or(Some(0), |m| m.as_str().parse::<u64>().ok())
    };
    Some([part(1)?, part(2)?, part(3)?])
}

/// How far `to` moves from `from`: the first differing number decides, and anything unreadable is "other".
pub fn bump_kind(from: Option<&str>, to: &str) -> BumpKind {
    let (Some(installed), Some(latest)) = (from.and_then(version_parts), version_parts(to)) else {
        return BumpKind::Other;
    };
    if latest[0] != installed[0] {
        BumpKind::Major
    } else if latest[1] != installed[1] {
        BumpKind::Minor
    } else if latest[2] != installed[2] {
        BumpKind::Patch
    } else {
        BumpKind::Other
    }
}

fn entry(name: &str, current: Option<&str>, wanted: Option<&str>, latest: &str) -> OutdatedPackage {
    OutdatedPackage {
        name: name.to_string(),
        current: current.map(str::to_string),
        wanted: wanted.map(str::to_string),
        latest: latest.to_string(),
        change: bump_kind(current, latest),
    }
}

/// A non-empty string that is not the placeholder a manager prints for a missing package.
fn text(value: Option<&Value>) -> Option<&str> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && *s != "MISSING")
}

/// The order a report is shown in: by name, ignoring case first.
fn by_name(a: &OutdatedPackage, b: &OutdatedPackage) -> Ordering {
    a.name
        .to_lowercase()
        .cmp(&b.name.to_lowercase())
        .then_with(|| a.name.cmp(&b.name))
}

/// `npm outdated --json` and `pnpm outdated --format json`: an object keyed by package name. Anything else is nothing outdated.
pub fn parse_npm_outdated(output: &str) -> Vec<OutdatedPackage> {
    let trimmed = output.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(trimmed) else {
        return Vec::new();
    };
    let mut found: BTreeMap<String, OutdatedPackage> = BTreeMap::new();
    for (name, raw) in &map {
        let item = match raw {
            Value::Array(items) => items.first(),
            other => Some(other),
        };
        let Some(item) = item.filter(|value| value.is_object()) else {
            continue;
        };
        let Some(latest) = text(item.get("latest")) else {
            continue;
        };
        let current = text(item.get("current"));
        let wanted = text(item.get("wanted"));
        found.insert(name.clone(), entry(name, current, wanted, latest));
    }
    let mut rows: Vec<OutdatedPackage> = found.into_values().collect();
    rows.sort_by(by_name);
    rows
}

fn column(head: &[Value], name: &str) -> Option<usize> {
    head.iter().position(|cell| cell.as_str() == Some(name))
}

fn cell(cells: &[Value], index: Option<usize>) -> Option<&str> {
    index.and_then(|i| cells.get(i)).and_then(Value::as_str)
}

/// `yarn outdated --json` (classic): one JSON object per line, the table among them.
pub fn parse_yarn_outdated(output: &str) -> Vec<OutdatedPackage> {
    for line in output.lines() {
        let Ok(row) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if row.get("type").and_then(Value::as_str) != Some("table") {
            continue;
        }
        let (Some(head), Some(body)) = (
            row.pointer("/data/head").and_then(Value::as_array),
            row.pointer("/data/body").and_then(Value::as_array),
        ) else {
            continue;
        };
        let (package, current, wanted, latest) = (
            column(head, "Package"),
            column(head, "Current"),
            column(head, "Wanted"),
            column(head, "Latest"),
        );
        let mut rows: Vec<OutdatedPackage> = body
            .iter()
            .filter_map(Value::as_array)
            .filter_map(|cells| {
                let name = cell(cells, package).filter(|s| !s.is_empty())?;
                let latest = cell(cells, latest).filter(|s| !s.is_empty())?;
                Some(entry(
                    name,
                    cell(cells, current),
                    cell(cells, wanted),
                    latest,
                ))
            })
            .collect();
        rows.sort_by(by_name);
        return rows;
    }
    Vec::new()
}

/// The lowercase, dash-joined form pip uses to compare names.
pub fn normalise_pip_name(name: &str) -> String {
    let mut out = String::new();
    let mut in_separator = false;
    for c in name.chars() {
        if matches!(c, '-' | '_' | '.') {
            if !in_separator {
                out.push('-');
            }
            in_separator = true;
        } else {
            out.extend(c.to_lowercase());
            in_separator = false;
        }
    }
    out
}

/// `pip list --outdated --format=json`: the wanted version is the latest one. With `only`, just the names a requirements file lists.
pub fn parse_pip_outdated(output: &str, only: Option<&HashSet<String>>) -> Vec<OutdatedPackage> {
    let trimmed = output.trim();
    let source = if trimmed.is_empty() { "[]" } else { trimmed };
    let Ok(Value::Array(rows)) = serde_json::from_str::<Value>(source) else {
        return Vec::new();
    };
    let mut found: Vec<OutdatedPackage> = rows
        .iter()
        .filter_map(|row| {
            let name = text(row.get("name"))?;
            let latest = text(row.get("latest_version"))?;
            if only.is_some_and(|names| !names.contains(&normalise_pip_name(name))) {
                return None;
            }
            Some(entry(name, text(row.get("version")), Some(latest), latest))
        })
        .collect();
    found.sort_by(by_name);
    found
}

/// The package names a requirements file pins or lists, normalised for comparison.
pub fn requirement_names(content: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let Some(name_pattern) = REQUIREMENT_NAME_RE.as_ref() else {
        return names;
    };
    for raw in content.lines() {
        let without_comment = REQUIREMENT_COMMENT_RE
            .as_ref()
            .map_or_else(|| raw.to_string(), |re| re.replace(raw, "").into_owned());
        let line = without_comment.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
            continue;
        }
        if let Some(captures) = name_pattern.captures(line) {
            names.insert(normalise_pip_name(&captures[1]));
        }
    }
    names
}

/// `dotnet list package --outdated`: rows such as `   > Newtonsoft.Json   12.0.1   12.0.1   13.0.3`, one per package.
pub fn parse_dotnet_outdated(output: &str) -> Vec<OutdatedPackage> {
    let Some(row_pattern) = DOTNET_OUTDATED_ROW_RE.as_ref() else {
        return Vec::new();
    };
    let mut found: BTreeMap<String, OutdatedPackage> = BTreeMap::new();
    for line in output.lines() {
        let Some(captures) = row_pattern.captures(line) else {
            continue;
        };
        let rest = captures[2].replace("(D)", "");
        let cells: Vec<&str> = rest.split_whitespace().collect();
        if cells.len() < 2 {
            continue;
        }
        let latest = cells[cells.len() - 1];
        let resolved = cells[cells.len() - 2];
        if !latest.chars().any(|c| c.is_ascii_digit()) || latest == resolved {
            continue;
        }
        let name = &captures[1];
        found.insert(
            name.to_string(),
            entry(name, Some(resolved), Some(latest), latest),
        );
    }
    let mut rows: Vec<OutdatedPackage> = found.into_values().collect();
    rows.sort_by(by_name);
    rows
}

/// The command that reports outdated packages for a manager.
pub fn check_command(manager: DepsManager, file: &str) -> DepsCommand {
    match manager {
        DepsManager::Npm => DepsCommand {
            program: "npm",
            args: strings(&["outdated", "--json"]),
        },
        DepsManager::Pnpm => DepsCommand {
            program: "pnpm",
            args: strings(&["outdated", "--format", "json"]),
        },
        DepsManager::Yarn => DepsCommand {
            program: "yarn",
            args: strings(&["outdated", "--json"]),
        },
        DepsManager::Dotnet => DepsCommand {
            program: "dotnet",
            args: strings(&["list", file, "package", "--outdated"]),
        },
        DepsManager::Pip => DepsCommand {
            program: "python",
            args: strings(&["-m", "pip", "list", "--outdated", "--format=json"]),
        },
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

/// Reads a manager's report with the parser for that manager.
pub fn parse_outdated(
    manager: DepsManager,
    output: &str,
    requirements: Option<&HashSet<String>>,
) -> Vec<OutdatedPackage> {
    match manager {
        DepsManager::Npm | DepsManager::Pnpm => parse_npm_outdated(output),
        DepsManager::Yarn => parse_yarn_outdated(output),
        DepsManager::Dotnet => parse_dotnet_outdated(output),
        DepsManager::Pip => {
            parse_pip_outdated(output, requirements.filter(|names| !names.is_empty()))
        }
    }
}
