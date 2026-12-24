//! Finds symbols a working change left stale: their references or implementations in files the change did not touch.
//! The symbol discovery and the lookups are supplied by the caller, because they parse code and search by name.

use dawsha_git::{repo_root, run_git};
use dawsha_workspace::{file_against_base, merge_base, resolve_project_file};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DEFAULT_MS: Duration = Duration::from_millis(5000);
const MAX_MS: Duration = Duration::from_millis(15_000);
const DEFAULT_CAP: usize = 30;
const MAX_CAP: usize = 100;

/// A place in a file: one-based line and column, with the trimmed text of the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: String,
    pub line: u64,
    pub column: u64,
    pub preview: String,
}

/// A symbol a change touched, with its one-based position in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedSymbol {
    pub name: String,
    pub line: u64,
    pub column: u64,
    pub preview: String,
}

/// A symbol to look up: its file, name and position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolRef {
    pub path: String,
    pub name: String,
    pub line: u64,
    pub column: u64,
}

/// What a lookup finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindKind {
    References,
    Implementations,
}

/// The hits of one lookup and the engine that produced them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub hits: Vec<Hit>,
    pub engine: String,
}

/// Finds the symbols a change touched in one file's text. `lines` are one-based line numbers that changed.
pub trait SymbolSource: Send + Sync {
    fn discover(
        &self,
        path: &str,
        text: &str,
        lines: &BTreeSet<u64>,
        names: &[String],
        limit: usize,
    ) -> Vec<ChangedSymbol>;
}

/// Looks up references and implementations. A deleted symbol is looked up by name.
pub trait Lookup: Send + Sync {
    fn find(
        &self,
        folder: &str,
        symbol: &SymbolRef,
        deleted: bool,
        kind: FindKind,
    ) -> Result<Found, String>;
}

/// The bounds of one scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaleOptions {
    /// How long the whole scan may run; capped at 15 seconds.
    pub timeout: Duration,
    /// How many symbols are looked up; capped at 100.
    pub symbol_cap: usize,
}

impl Default for StaleOptions {
    fn default() -> Self {
        StaleOptions {
            timeout: DEFAULT_MS,
            symbol_cap: DEFAULT_CAP,
        }
    }
}

/// A changed symbol and the references or implementations that were not in a changed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleCaller {
    pub symbol: Hit,
    pub references: Vec<Hit>,
    pub implementations: Vec<Hit>,
    pub engine: String,
}

/// Why a scan stopped before it looked at every symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleReason {
    Timeout,
    SymbolCap,
}

/// The result of a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleReport {
    pub symbols: Vec<StaleCaller>,
    pub scanned: usize,
    pub stopped_early: bool,
    pub reason: Option<StaleReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    symbol: ChangedSymbol,
    deleted: bool,
}

/// The one-based added lines (new side) and removed lines (old side) of a one-file unified diff with no context.
pub fn changed_lines(diff: &str) -> (BTreeSet<u64>, BTreeSet<u64>) {
    let mut added = BTreeSet::new();
    let mut removed = BTreeSet::new();
    let (mut old, mut new, mut in_hunk) = (0u64, 0u64, false);
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            in_hunk = true;
            let mut parts = header.split_whitespace();
            old = start_of(parts.next(), '-');
            new = start_of(parts.next(), '+');
        } else if !in_hunk {
            continue;
        } else if line.starts_with('+') {
            added.insert(new);
            new += 1;
        } else if line.starts_with('-') {
            removed.insert(old);
            old += 1;
        }
    }
    (added, removed)
}

fn start_of(token: Option<&str>, sign: char) -> u64 {
    token
        .and_then(|text| text.strip_prefix(sign))
        .and_then(|text| text.split(',').next())
        .and_then(|number| number.parse().ok())
        .unwrap_or(1)
}

fn valid_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains(['\\', ':', '\0'])
        && !path.split('/').any(|part| part == "..")
}

fn path_key(path: &str) -> String {
    if cfg!(windows) {
        path.to_lowercase()
    } else {
        path.to_string()
    }
}

fn line_count(text: &str) -> BTreeSet<u64> {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    (1..=normalized.split('\n').count() as u64).collect()
}

fn candidates(
    folder: &str,
    source: &dyn SymbolSource,
    path: &str,
    root: &Path,
    base: &str,
    limit: usize,
    deadline: Instant,
) -> Vec<Candidate> {
    let Ok(read) = file_against_base(folder, path) else {
        return Vec::new();
    };
    if Instant::now() >= deadline {
        return Vec::new();
    }
    let spec = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--unified=0",
        base,
        "--",
        path,
    ];
    let diff = run_git(root, &spec, remaining(deadline))
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    if Instant::now() >= deadline {
        return Vec::new();
    }
    let (mut added, removed) = changed_lines(&diff);
    if read.base.is_none() {
        added.extend(line_count(&read.text));
    }
    let base_text = read.base.clone().unwrap_or_default();
    let previous = source.discover(path, &base_text, &removed, &[], limit);
    let names: Vec<String> = previous.iter().map(|symbol| symbol.name.clone()).collect();
    let current = source.discover(path, &read.text, &added, &names, limit);
    let mut out: Vec<Candidate> = current
        .iter()
        .cloned()
        .map(|symbol| Candidate {
            symbol,
            deleted: false,
        })
        .collect();
    for symbol in previous {
        if !current.iter().any(|value| value.name == symbol.name) {
            out.push(Candidate {
                symbol,
                deleted: true,
            });
        }
    }
    out
}

fn remaining(deadline: Instant) -> Duration {
    deadline
        .saturating_duration_since(Instant::now())
        .max(Duration::from_millis(1))
}

fn list_paths(root: &Path, base: &str, deadline: Instant) -> Vec<String> {
    let tracked = run_git(
        root,
        &["diff", "--name-only", "-z", "--no-renames", base, "--"],
        remaining(deadline),
    );
    let untracked = run_git(
        root,
        &["ls-files", "-o", "--exclude-standard", "-z"],
        remaining(deadline),
    );
    let mut seen = HashSet::new();
    let mut paths = Vec::new();
    for output in [tracked, untracked].into_iter().flatten() {
        for path in String::from_utf8_lossy(&output.stdout).split('\0') {
            if valid_relative(path) && seen.insert(path.to_string()) {
                paths.push(path.to_string());
            }
        }
    }
    paths
}

/// Scans the working change for symbols whose callers or implementations live outside the change.
pub fn stale_callers(
    folder: &str,
    source: &dyn SymbolSource,
    lookup: &dyn Lookup,
    options: StaleOptions,
) -> Result<StaleReport, String> {
    let timeout = options.timeout.clamp(Duration::from_millis(1), MAX_MS);
    let cap = options.symbol_cap.clamp(1, MAX_CAP);
    let deadline = Instant::now() + timeout;
    let mut report = StaleReport {
        symbols: Vec::new(),
        scanned: 0,
        stopped_early: false,
        reason: None,
    };
    let root = repo_root(folder).map(PathBuf::from);
    let base = root.as_deref().and_then(merge_base);
    let (Some(root), Some(base)) = (root, base) else {
        return Ok(report);
    };
    let paths = list_paths(&root, &base, deadline);
    let changed: HashSet<String> = paths.iter().map(|path| path_key(path)).collect();
    for path in &paths {
        if Instant::now() >= deadline {
            return Ok(stop(report, StaleReason::Timeout));
        }
        let resolved = resolve_project_file(folder, path);
        if resolved.is_err()
            && resolved
                .as_ref()
                .err()
                .and_then(|error| error.missing.as_ref())
                .is_none()
        {
            continue;
        }
        let found = candidates(
            folder,
            source,
            path,
            &root,
            &base,
            cap.saturating_sub(report.scanned) + 1,
            deadline,
        );
        if Instant::now() >= deadline {
            return Ok(stop(report, StaleReason::Timeout));
        }
        for candidate in found {
            if Instant::now() >= deadline {
                return Ok(stop(report, StaleReason::Timeout));
            }
            if report.scanned >= cap {
                return Ok(stop(report, StaleReason::SymbolCap));
            }
            let symbol = SymbolRef {
                path: path.clone(),
                name: candidate.symbol.name.clone(),
                line: candidate.symbol.line,
                column: candidate.symbol.column,
            };
            let references = lookup.find(folder, &symbol, candidate.deleted, FindKind::References);
            let implementations = lookup.find(
                folder,
                &symbol,
                candidate.deleted,
                FindKind::Implementations,
            );
            report.scanned += 1;
            let untouched = |hits: &[Hit]| -> Vec<Hit> {
                hits.iter()
                    .filter(|hit| !changed.contains(&path_key(&hit.path)))
                    .cloned()
                    .collect()
            };
            let (refs, impls) = (references.ok(), implementations.ok());
            let references = refs
                .as_ref()
                .map(|found| untouched(&found.hits))
                .unwrap_or_default();
            let implementations = impls
                .as_ref()
                .map(|found| untouched(&found.hits))
                .unwrap_or_default();
            let engine = match (&refs, &impls) {
                (Some(a), Some(b)) if a.engine == b.engine => a.engine.clone(),
                _ => "name".to_string(),
            };
            if !references.is_empty() || !implementations.is_empty() {
                report.symbols.push(StaleCaller {
                    symbol: Hit {
                        path: path.clone(),
                        line: candidate.symbol.line,
                        column: candidate.symbol.column,
                        preview: candidate.symbol.preview.clone(),
                    },
                    references,
                    implementations,
                    engine,
                });
            }
        }
    }
    Ok(report)
}

fn stop(mut report: StaleReport, reason: StaleReason) -> StaleReport {
    report.stopped_early = true;
    report.reason = Some(reason);
    report
}
