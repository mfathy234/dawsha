//! The notification history list: the entries Dawsha 1 and this preview keep in the data folder, the sections the
//! list shows them in, the unread count and the clear.

use crate::notify::change_history;
use dawsha_system::{load_notifications, save_notifications};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

/// The group of an entry that has no project name (Dawsha 1's `GENERAL_GROUP`).
pub const GENERAL_GROUP: &str = "General";

/// The sources the filter offers, in Dawsha 1's order, with their labels. Unknown sources count as `app`.
pub const SOURCES: [(&str, &str); 7] = [
    ("needs", "Needs you"),
    ("done", "Done"),
    ("limit", "Limits"),
    ("pr", "Pull requests"),
    ("http", "HTTP"),
    ("service", "Services"),
    ("app", "App"),
];

const APP_SOURCE: &str = "app";

/// The filter the list is shown through: one source or all, and only the unread ones or all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotesFilter {
    pub source: Option<String>,
    pub unread_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    pub id: i64,
    pub message: String,
    pub kind: String,
    pub source: String,
    pub at: i64,
    pub read: bool,
    pub group: Option<String>,
    /// The session the notice is about, when its target is a pane.
    pub pane_id: Option<String>,
    /// The part of the app the notice opens, when its target is a view.
    pub view: Option<String>,
}

impl HistoryRow {
    /// The source key shown for this row, as the filter names it.
    pub fn source_key(&self) -> &'static str {
        SOURCES
            .iter()
            .find(|(key, _)| *key == self.source)
            .map_or(APP_SOURCE, |(key, _)| *key)
    }

    /// The group name shown for this row.
    pub fn group_name(&self) -> &str {
        self.group
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(GENERAL_GROUP)
    }
}

/// Reads the saved history from `folder`, newest first.
pub fn rows(folder: &Path) -> Vec<HistoryRow> {
    let mut rows: Vec<HistoryRow> = load_notifications(folder)
        .iter()
        .filter_map(parse_row)
        .collect();
    rows.sort_by(|a, b| b.at.cmp(&a.at).then(b.id.cmp(&a.id)));
    rows
}

fn parse_row(value: &Value) -> Option<HistoryRow> {
    Some(HistoryRow {
        id: value.get("id")?.as_i64()?,
        message: value.get("message")?.as_str()?.to_string(),
        kind: value
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("info")
            .to_string(),
        source: value
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        at: value.get("at").and_then(Value::as_i64).unwrap_or(0),
        read: value.get("read").and_then(Value::as_bool).unwrap_or(true),
        group: value
            .get("group")
            .and_then(Value::as_str)
            .map(str::to_string),
        pane_id: value
            .get("target")
            .filter(|target| target.get("type").and_then(Value::as_str) == Some("pane"))
            .and_then(|target| target.get("paneId"))
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_string),
        view: value
            .get("target")
            .filter(|target| target.get("type").and_then(Value::as_str) == Some("view"))
            .and_then(|target| target.get("view"))
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

pub fn unread_count(rows: &[HistoryRow]) -> usize {
    rows.iter().filter(|row| !row.read).count()
}

/// The sources that have at least one row, in the filter's order.
pub fn sources_present(rows: &[HistoryRow]) -> Vec<&'static str> {
    SOURCES
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| rows.iter().any(|row| row.source_key() == *key))
        .collect()
}

/// The label of a source key from [`SOURCES`].
pub fn source_label(key: &str) -> &'static str {
    SOURCES
        .iter()
        .find(|(known, _)| *known == key)
        .map_or("App", |(_, label)| *label)
}

/// The rows the list shows: the chosen source, and only the unread ones when asked. `fresh` holds the ids that were unread on opening.
pub fn visible<'a>(
    rows: &'a [HistoryRow],
    filter: &NotesFilter,
    fresh: &HashSet<i64>,
) -> Vec<&'a HistoryRow> {
    rows.iter()
        .filter(|row| {
            filter
                .source
                .as_deref()
                .is_none_or(|source| row.source_key() == source)
        })
        .filter(|row| !filter.unread_only || fresh.contains(&row.id))
        .collect()
}

/// The visible rows by group, in the order each group first appears, newest first inside a group.
pub fn groups<'a>(rows: &[&'a HistoryRow]) -> Vec<(String, Vec<&'a HistoryRow>)> {
    let mut out: Vec<(String, Vec<&'a HistoryRow>)> = Vec::new();
    for row in rows {
        let name = row.group_name();
        match out.iter_mut().find(|(group, _)| group == name) {
            Some((_, entries)) => entries.push(row),
            None => out.push((name.to_string(), vec![row])),
        }
    }
    out
}

/// A part of the list, in the order the parts are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Section {
    NeedsYou,
    Today,
    Yesterday,
    Earlier,
}

impl Section {
    pub fn label(self) -> &'static str {
        match self {
            Section::NeedsYou => "Needs you",
            Section::Today => "Today",
            Section::Yesterday => "Yesterday",
            Section::Earlier => "Earlier",
        }
    }
}

/// One line of the list: the newest of the entries that say the same thing from the same place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    pub row: &'a HistoryRow,
    pub times: usize,
    pub unread: bool,
}

/// Whether the entry waits for the person: a question or permission, a failure or a limit.
pub fn wants_you(row: &HistoryRow) -> bool {
    matches!(row.source_key(), "needs" | "limit") || matches!(row.kind.as_str(), "needs" | "error")
}

/// The rows (newest first) by section, repeats inside a section counted as one. What waits for the person leads while
/// it is unread. `day_of` numbers the calendar day of a time, and `today` is today's number.
pub fn sections<'a>(
    rows: &[&'a HistoryRow],
    fresh: &HashSet<i64>,
    today: i64,
    day_of: impl Fn(i64) -> i64,
) -> Vec<(Section, Vec<Entry<'a>>)> {
    let mut out: BTreeMap<Section, Vec<Entry<'a>>> = BTreeMap::new();
    let mut seen: HashMap<(Section, &str, &str, &str), usize> = HashMap::new();
    for &row in rows {
        let unread = fresh.contains(&row.id);
        let section = if unread && wants_you(row) {
            Section::NeedsYou
        } else {
            match today - day_of(row.at) {
                ..=0 => Section::Today,
                1 => Section::Yesterday,
                _ => Section::Earlier,
            }
        };
        let entries = out.entry(section).or_default();
        let key = (
            section,
            row.message.as_str(),
            row.source.as_str(),
            row.group_name(),
        );
        if let Some(&at) = seen.get(&key) {
            entries[at].times += 1;
            entries[at].unread |= unread;
        } else {
            seen.insert(key, entries.len());
            entries.push(Entry {
                row,
                times: 1,
                unread,
            });
        }
    }
    out.into_iter().collect()
}

/// What Clear all is about to remove: "12 notifications (Smoke 5, General 7)".
pub fn clear_summary(rows: &[HistoryRow]) -> String {
    let refs: Vec<&HistoryRow> = rows.iter().collect();
    let noun = format!(
        "{} notification{}",
        rows.len(),
        if rows.len() == 1 { "" } else { "s" }
    );
    let groups = groups(&refs);
    if groups.len() < 2 {
        return noun;
    }
    let parts: Vec<String> = groups
        .iter()
        .map(|(name, entries)| format!("{name} {}", entries.len()))
        .collect();
    format!("{noun} ({})", parts.join(", "))
}

/// Marks every saved entry read, as the Dawsha 1 list does when it opens. Writes only when something was unread.
pub fn mark_read(folder: &Path) -> Result<(), String> {
    let unread = |item: &Value| item.get("read").and_then(Value::as_bool) == Some(false);
    if !load_notifications(folder).iter().any(unread) {
        return Ok(());
    }
    change_history(|| mark_all(folder))
}

fn mark_all(folder: &Path) -> Result<(), String> {
    let mut list = load_notifications(folder);
    for item in list.iter_mut() {
        item["read"] = json!(true);
    }
    save_notifications(folder, &Value::Array(list))
}

/// Empties the saved history in `folder`.
pub fn clear(folder: &Path) -> Result<(), String> {
    change_history(|| save_notifications(folder, &json!([])))
}
