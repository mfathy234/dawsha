//! The response pinned as a tab's baseline and how the shown one differs from it, as Electron's `diff.ts`.

use super::HttpState;
use dawsha_editor::LineChange;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const MAX_BODY_LINES: usize = 4_000;
const CONTEXT: usize = 3;
/// More rows than this are not drawn; the counts above cover them all.
const DRAWN: usize = 1_500;

/// Baselines by request tab, and the comparison of the shown response with its own.
#[derive(Default)]
pub struct DiffState {
    baselines: HashMap<String, Value>,
    /// Unchanged lines are drawn too.
    pub all: bool,
    /// The comparison, present while the shown response can be compared.
    pub view: Option<DiffView>,
    source: Option<(Value, Value, bool)>,
    /// The shown response is the pinned one.
    pub pinned: bool,
    /// The tab has a baseline.
    pub has_baseline: bool,
}

impl DiffState {
    pub(super) fn pin(&mut self, tab: String, response: Value) {
        self.baselines.insert(tab, response);
    }

    pub(super) fn unpin(&mut self, tab: &str) {
        self.baselines.remove(tab);
    }

    /// A saved request gets a new tab id and keeps its baseline.
    pub(super) fn moved(&mut self, from: &str, to: &str) {
        if let Some(baseline) = self.baselines.remove(from) {
            self.baselines.insert(to.to_owned(), baseline);
        }
    }

    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }
}

/// One changed response header.
#[derive(Debug, Clone)]
pub struct HeaderChange {
    pub name: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// One drawn row of the body comparison.
#[derive(Debug, Clone)]
pub enum DiffRow {
    /// Unchanged lines left out.
    Gap,
    Line(LineChange, String),
}

/// How the shown response differs from the pinned one.
#[derive(Debug, Clone)]
pub struct DiffView {
    pub status: (u64, u64),
    pub times: (f64, f64),
    pub sizes: (u64, u64),
    pub headers: Vec<HeaderChange>,
    /// False when one body was saved to a file.
    pub comparable: bool,
    pub truncated: bool,
    pub added: usize,
    pub removed: usize,
    pub rows: Vec<DiffRow>,
    /// The status or the body differs: what the tab's badge says.
    pub differs: bool,
}

fn headers_of(response: &Value) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    for header in response["headers"].as_array().into_iter().flatten() {
        let name = header["key"].as_str().unwrap_or("").to_lowercase();
        let value = header["value"].as_str().unwrap_or("");
        map.entry(name)
            .and_modify(|old| {
                old.push_str(", ");
                old.push_str(value);
            })
            .or_insert_with(|| value.to_owned());
    }
    map
}

fn pretty(response: &Value) -> Option<String> {
    let text = response["bodyText"].as_str()?;
    let json = response["contentType"]
        .as_str()
        .is_some_and(|kind| kind.to_lowercase().contains("json"))
        || text.trim_start().starts_with(['[', '{']);
    let shaped = json.then(|| {
        serde_json::from_str::<Value>(text)
            .and_then(|value| serde_json::to_string_pretty(&value))
            .ok()
    });
    Some(shaped.flatten().unwrap_or_else(|| text.to_owned()))
}

fn first_lines(text: &str) -> (String, bool) {
    let mut lines = text.lines();
    let kept: Vec<&str> = lines.by_ref().take(MAX_BODY_LINES).collect();
    (kept.join("\n"), lines.next().is_some())
}

/// Changed lines with their context, or every line.
fn shown(lines: Vec<(LineChange, String)>, all: bool) -> Vec<DiffRow> {
    let mut keep = vec![all; lines.len()];
    for (at, (change, _)) in lines.iter().enumerate() {
        if *change != LineChange::Same {
            let from = at.saturating_sub(CONTEXT);
            let to = (at + CONTEXT + 1).min(keep.len());
            keep[from..to].fill(true);
        }
    }
    let mut rows: Vec<DiffRow> = Vec::new();
    for ((change, text), keep) in lines.into_iter().zip(keep) {
        if rows.len() >= DRAWN {
            rows.push(DiffRow::Gap);
            break;
        }
        if keep {
            rows.push(DiffRow::Line(change, text));
        } else if !matches!(rows.last(), Some(DiffRow::Gap)) {
            rows.push(DiffRow::Gap);
        }
    }
    rows
}

/// Compares two masked responses.
pub fn compare(before: &Value, after: &Value, all: bool) -> DiffView {
    let number = |value: &Value| value.as_u64().unwrap_or(0);
    let time = |value: &Value| value["timing"]["totalMs"].as_f64().unwrap_or(0.0);
    let status = (number(&before["status"]), number(&after["status"]));
    let sizes = (number(&before["bodyBytes"]), number(&after["bodyBytes"]));
    let (a, b) = (headers_of(before), headers_of(after));
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    let headers = names
        .into_iter()
        .filter(|name| a.get(*name) != b.get(*name))
        .map(|name| HeaderChange {
            name: name.clone(),
            before: a.get(name).cloned(),
            after: b.get(name).cloned(),
        })
        .collect();
    let mut view = DiffView {
        status,
        times: (time(before), time(after)),
        sizes,
        headers,
        comparable: false,
        truncated: false,
        added: 0,
        removed: 0,
        rows: Vec::new(),
        differs: status.0 != status.1 || sizes.0 != sizes.1,
    };
    let (Some(old), Some(new)) = (pretty(before), pretty(after)) else {
        return view;
    };
    view.differs = status.0 != status.1 || old != new;
    let ((old, cut_old), (new, cut_new)) = (first_lines(&old), first_lines(&new));
    let lines: Vec<(LineChange, String)> = dawsha_editor::inline_diff(&old, &new)
        .into_iter()
        .map(|line| (line.change, line.text))
        .collect();
    view.added = lines
        .iter()
        .filter(|line| matches!(line.0, LineChange::Added | LineChange::Changed))
        .count();
    view.removed = lines
        .iter()
        .filter(|line| line.0 == LineChange::Removed)
        .count();
    view.comparable = true;
    view.truncated = cut_old || cut_new;
    view.rows = shown(lines, all);
    view
}

/// Rebuilds the comparison when the tab, its response or the baseline changed.
pub(in crate::app) fn refresh(state: &mut HttpState) {
    let diff = &mut state.diff;
    let baseline = state
        .request_tab_id
        .as_ref()
        .and_then(|tab| diff.baselines.get(tab));
    let current = state
        .response
        .as_ref()
        .filter(|response| response.get("error").is_none());
    diff.has_baseline = baseline.is_some();
    diff.pinned = baseline.is_some() && baseline == current;
    let (Some(before), Some(after)) = (baseline, current.filter(|_| !diff.pinned)) else {
        diff.view = None;
        diff.source = None;
        return;
    };
    let same = diff
        .source
        .as_ref()
        .is_some_and(|(a, b, all)| a == before && b == after && *all == diff.all);
    if !same {
        diff.view = Some(compare(before, after, diff.all));
        diff.source = Some((before.clone(), after.clone(), diff.all));
    }
}
