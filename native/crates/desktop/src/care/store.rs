//! The saved form, under Dawsha 1's key names: `workspace.panes[]` for open sessions,
//! `keptSessions` for names that follow a saved agent session, `spendLimits` and `spendWarned`.
//! The values are kept as read, so what cannot be understood stays in the file.

use super::{clean_name, Mine, Note, Snooze, SnoozeKind, Tag, NOTE_MAX};
use crate::sessions_prefs::SideTab;
use crate::splits::{Split, MAX_SHAPES};
use crate::when_done::{read_rule, rule_json};
use serde_json::{json, Map, Value};

const KEYS: [&str; 4] = ["workspace", "keptSessions", "spendLimits", "spendWarned"];
/// The most sessions remembered; the oldest go first.
const MAX_RECORDS: usize = 200;

/// A closed agent session that can be opened again.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub agent: String,
    pub session: String,
    pub project: String,
    /// The given name, else what it was called when it closed.
    pub title: String,
    /// When it closed, Unix milliseconds.
    pub closed_at: i64,
}

/// The care keys of the settings file, as read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Store {
    raw: Map<String, Value>,
}

/// A project's spending limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    pub amount_usd: f64,
    /// Per week, else per day.
    pub weekly: bool,
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn read_note(value: &Value) -> Option<Note> {
    let clean = text(value, "text")?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let clean: String = clean.chars().take(NOTE_MAX).collect();
    let at = value.get("at").and_then(Value::as_i64).unwrap_or(0);
    (!clean.is_empty()).then_some(Note { text: clean, at })
}

fn read_snooze(value: &Value) -> Option<Snooze> {
    let kind = match text(value, "kind")? {
        "time" => SnoozeKind::Time,
        "checks" => SnoozeKind::Checks,
        "needs" => SnoozeKind::Needs,
        _ => return None,
    };
    let until = value.get("until").and_then(Value::as_i64);
    if kind == SnoozeKind::Time && until.is_none() {
        return None;
    }
    let label = text(value, "label").unwrap_or_default();
    Some(Snooze {
        kind,
        until: until.filter(|_| kind == SnoozeKind::Time),
        label: label.chars().take(60).collect(),
    })
}

fn read_mine(pane: &Value) -> Mine {
    let tab = pane.get("tabs").and_then(|tabs| tabs.get(0));
    let care = pane.get("care");
    Mine {
        zoom: pane
            .get("fontSize")
            .and_then(Value::as_u64)
            .and_then(|size| u8::try_from(size).ok()),
        name: tab.and_then(|t| text(t, "name")).and_then(clean_name),
        tag: tab.and_then(|t| text(t, "tag")).and_then(Tag::from_id),
        starred: pane.get("starred") == Some(&Value::Bool(true)),
        keep_here: pane.get("keepHere") == Some(&Value::Bool(true)),
        pinned: pane.get("pinned") == Some(&Value::Bool(true)),
        note: care.and_then(|c| c.get("note")).and_then(read_note),
        snooze: care.and_then(|c| c.get("snooze")).and_then(read_snooze),
        rule: care.and_then(|c| c.get("rule")).and_then(read_rule),
        side: text(pane, "sideTab").and_then(SideTab::from_id),
    }
}

/// Makes `key` hold an object (or a list), moving a value of another shape aside instead of
/// losing it.
fn keep_shape(object: &mut Map<String, Value>, key: &str, empty: Value) {
    let fits = object
        .get(key)
        .is_some_and(|v| std::mem::discriminant(v) == std::mem::discriminant(&empty));
    if fits {
        return;
    }
    if let Some(old) = object.insert(key.to_string(), empty) {
        if !old.is_null() {
            object.insert(format!("{key}Unreadable"), old);
        }
    }
}

fn object_in<'a>(
    object: &'a mut Map<String, Value>,
    key: &str,
) -> Option<&'a mut Map<String, Value>> {
    keep_shape(object, key, json!({}));
    object.get_mut(key).and_then(Value::as_object_mut)
}

fn list_in<'a>(object: &'a mut Map<String, Value>, key: &str) -> Option<&'a mut Vec<Value>> {
    keep_shape(object, key, json!([]));
    object.get_mut(key).and_then(Value::as_array_mut)
}

/// Writes `value`, or removes the key when what is there could be read: an unreadable value stays.
fn put(object: &mut Map<String, Value>, key: &str, value: Option<Value>, readable: bool) {
    match value {
        Some(value) => {
            object.insert(key.to_string(), value);
        }
        None if readable => {
            object.remove(key);
        }
        None => {}
    }
}

fn pane_key(pane: &Value) -> Option<&str> {
    text(pane, "paneId")
}

fn write_pane(pane: &mut Map<String, Value>, mine: &Mine) {
    let old = read_mine(&Value::Object(pane.clone()));
    if let Some(tabs) = list_in(pane, "tabs") {
        if tabs.first().is_none_or(|tab| !tab.is_object()) {
            tabs.insert(0, json!({}));
        }
        if let Some(tab) = tabs.first_mut().and_then(Value::as_object_mut) {
            let name = mine.name.clone().map(Value::String);
            put(tab, "name", name, old.name.is_some());
            let tag = mine.tag.map(|tag| json!(tag.id()));
            put(tab, "tag", tag, old.tag.is_some());
        }
    }
    put(
        pane,
        "fontSize",
        mine.zoom.map(|size| json!(size)),
        old.zoom.is_some(),
    );
    put(
        pane,
        "starred",
        mine.starred.then_some(Value::Bool(true)),
        old.starred,
    );
    put(
        pane,
        "keepHere",
        mine.keep_here.then_some(Value::Bool(true)),
        old.keep_here,
    );
    put(
        pane,
        "pinned",
        mine.pinned.then_some(Value::Bool(true)),
        old.pinned,
    );
    // Work is only there while the Orchestrator has a run in the session.
    let side = mine.side.filter(|side| *side != SideTab::Work);
    put(
        pane,
        "sideTab",
        side.map(|side| json!(side.id())),
        old.side.is_some(),
    );
    let note = mine
        .note
        .as_ref()
        .map(|n| json!({ "text": n.text, "at": n.at }));
    let snooze = mine.snooze.as_ref().map(|s| {
        let kind = match s.kind {
            SnoozeKind::Time => "time",
            SnoozeKind::Checks => "checks",
            SnoozeKind::Needs => "needs",
        };
        json!({ "kind": kind, "until": s.until, "label": s.label })
    });
    let rule = mine.rule.as_ref().map(rule_json);
    if note.is_none() && snooze.is_none() && rule.is_none() && !pane.contains_key("care") {
        return;
    }
    if let Some(care) = object_in(pane, "care") {
        put(care, "note", note, old.note.is_some());
        put(care, "snooze", snooze, old.snooze.is_some());
        put(care, "rule", rule, old.rule.is_some());
        if care.is_empty() {
            pane.remove("care");
        }
    }
}

impl Store {
    /// Takes the care keys from the settings object; values that cannot be read are warned about
    /// and kept.
    pub fn parse(obj: &Map<String, Value>, warnings: &mut Vec<String>) -> Self {
        let mut raw = Map::new();
        for key in KEYS {
            for name in [key.to_string(), format!("{key}Unreadable")] {
                if let Some(value) = obj.get(&name) {
                    raw.insert(name, value.clone());
                }
            }
        }
        check(&raw, warnings);
        Self { raw }
    }

    /// Puts the keys back into the settings object.
    pub fn write(&self, obj: &mut Map<String, Value>) {
        obj.extend(self.raw.clone());
    }

    fn panes(&self) -> impl Iterator<Item = &Value> {
        self.raw
            .get("workspace")
            .and_then(|w| w.get("panes"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    }

    fn panes_mut(&mut self) -> Option<&mut Vec<Value>> {
        object_in(&mut self.raw, "workspace").and_then(|w| list_in(w, "panes"))
    }

    /// What is remembered for the session saved as `key`.
    pub fn mine(&self, key: &str) -> Option<Mine> {
        self.panes()
            .find(|pane| pane_key(pane) == Some(key))
            .map(read_mine)
    }

    /// Remembers `mine` for the session saved as `key`.
    pub fn set_mine(&mut self, key: &str, mine: &Mine) {
        let known = self.mine(key).is_some();
        if !known && *mine == Mine::default() {
            return;
        }
        let Some(panes) = self.panes_mut() else {
            return;
        };
        if !known {
            panes.push(json!({ "paneId": key }));
            let extra = panes.len().saturating_sub(MAX_RECORDS);
            panes.drain(..extra);
        }
        let found = panes.iter_mut().find(|pane| pane_key(pane) == Some(key));
        if let Some(pane) = found.and_then(Value::as_object_mut) {
            write_pane(pane, mine);
        }
    }

    /// Forgets the open-session records `drop` picks.
    pub fn forget(&mut self, drop: impl Fn(&str) -> bool) {
        if !self.panes().any(|p| pane_key(p).is_some_and(&drop)) {
            return;
        }
        if let Some(panes) = self.panes_mut() {
            panes.retain(|pane| !pane_key(pane).is_some_and(&drop));
        }
    }

    fn workspace(&self, key: &str) -> Option<&Value> {
        self.raw.get("workspace")?.get(key)
    }

    /// The saved sizes of the layout shape `shape`; empty when it has none.
    pub fn split(&self, shape: &str) -> Split {
        let sizes = |axis: &str| {
            self.workspace("splits")
                .and_then(|all| all.get(shape)?.get(axis)?.as_array())
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_f64().map(|v| v as f32))
                .collect()
        };
        Split {
            cols: sizes("cols"),
            rows: sizes("rows"),
        }
    }

    /// Saves the sizes of a shape, or forgets it with None, as a double-click asks.
    pub fn set_split(&mut self, shape: &str, split: Option<&Split>) {
        let Some(workspace) = object_in(&mut self.raw, "workspace") else {
            return;
        };
        let Some(all) = object_in(workspace, "splits") else {
            return;
        };
        match split {
            Some(split) if all.len() < MAX_SHAPES || all.contains_key(shape) => {
                let value = json!({ "cols": split.cols, "rows": split.rows });
                all.insert(shape.to_string(), value);
            }
            Some(_) => {}
            None => {
                all.remove(shape);
            }
        }
    }

    /// Keeps a closed agent session, newest first, so it can be opened again.
    pub fn close(&mut self, closed: &Kept) {
        let Some(list) = list_in(&mut self.raw, "keptSessions") else {
            return;
        };
        let at = list.iter().position(|k| {
            text(k, "agent") == Some(&closed.agent) && text(k, "sessionId") == Some(&closed.session)
        });
        let mut entry = at
            .and_then(|at| list.remove(at).as_object().cloned())
            .unwrap_or_default();
        entry.insert("agent".into(), json!(closed.agent));
        entry.insert("sessionId".into(), json!(closed.session));
        entry.insert("projectId".into(), json!(closed.project));
        entry.insert("closedAt".into(), json!(closed.closed_at));
        entry.insert("title".into(), json!(closed.title));
        list.insert(0, Value::Object(entry));
        list.truncate(MAX_RECORDS);
    }

    /// The kept sessions, newest first.
    pub fn kept_list(&self) -> Vec<Kept> {
        let mut found: Vec<Kept> = self
            .raw
            .get("keptSessions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|k| {
                Some(Kept {
                    agent: text(k, "agent")?.to_string(),
                    session: text(k, "sessionId")?.to_string(),
                    project: text(k, "projectId")?.to_string(),
                    title: text(k, "title").unwrap_or("Closed session").to_string(),
                    closed_at: k.get("closedAt").and_then(Value::as_i64)?,
                })
            })
            .collect();
        found.sort_by_key(|k| std::cmp::Reverse(k.closed_at));
        found
    }

    /// How many sessions of the project were closed and kept, and when the last one was.
    pub fn closed(&self, project: &str) -> (usize, Option<i64>) {
        let found = self
            .raw
            .get("keptSessions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|k| text(k, "projectId") == Some(project));
        found.fold((0, None), |(count, last), kept| {
            let at = kept.get("closedAt").and_then(Value::as_i64);
            (count + 1, last.max(at))
        })
    }

    /// The saved session's given name and tag.
    pub fn kept(&self, agent: &str, session: &str) -> Option<(Option<String>, Option<Tag>)> {
        let found =
            self.raw.get("keptSessions")?.as_array()?.iter().find(|k| {
                text(k, "agent") == Some(agent) && text(k, "sessionId") == Some(session)
            })?;
        let renamed = found.get("renamed") == Some(&Value::Bool(true));
        let name = text(found, "title")
            .filter(|_| renamed)
            .and_then(clean_name);
        Some((name, text(found, "tag").and_then(Tag::from_id)))
    }

    /// Remembers the given name and tag of a saved agent session, so resuming it brings them back.
    pub fn keep(
        &mut self,
        (agent, session): (&str, &str),
        project: &str,
        (name, tag): (Option<&str>, Option<Tag>),
        now: i64,
    ) {
        let old = self.kept(agent, session);
        let wanted = (name.map(str::to_string), tag);
        if old.as_ref() == Some(&wanted) || (old.is_none() && wanted == (None, None)) {
            return;
        }
        let Some(list) = list_in(&mut self.raw, "keptSessions") else {
            return;
        };
        let at = list
            .iter()
            .position(|k| text(k, "agent") == Some(agent) && text(k, "sessionId") == Some(session));
        let mut entry = at
            .and_then(|at| list.remove(at).as_object().cloned())
            .unwrap_or_default();
        let readable = old.unwrap_or_default();
        entry.insert("agent".into(), json!(agent));
        entry.insert("sessionId".into(), json!(session));
        entry.insert("projectId".into(), json!(project));
        entry.insert("closedAt".into(), json!(now));
        put(&mut entry, "title", name.map(|n| json!(n)), false);
        put(
            &mut entry,
            "renamed",
            name.map(|_| json!(true)),
            readable.0.is_some(),
        );
        put(
            &mut entry,
            "tag",
            tag.map(|t| json!(t.id())),
            readable.1.is_some(),
        );
        list.insert(0, Value::Object(entry));
        list.truncate(MAX_RECORDS);
    }

    /// Names or tags a kept session without moving it in the list. No name keeps the one it has.
    pub fn relabel(
        &mut self,
        (agent, session): (&str, &str),
        name: Option<&str>,
        tag: Option<Tag>,
    ) {
        let Some(list) = list_in(&mut self.raw, "keptSessions") else {
            return;
        };
        let found = list
            .iter_mut()
            .find(|k| text(k, "agent") == Some(agent) && text(k, "sessionId") == Some(session));
        let Some(entry) = found.and_then(Value::as_object_mut) else {
            return;
        };
        if let Some(name) = name {
            entry.insert("title".into(), json!(name));
            entry.insert("renamed".into(), json!(true));
        }
        match tag {
            Some(tag) => {
                entry.insert("tag".into(), json!(tag.id()));
            }
            None => {
                entry.remove("tag");
            }
        }
    }

    /// Takes the `(agent, session)` records off the kept list and gives them back.
    pub fn take_off(&mut self, keys: &[(String, String)]) -> Vec<Value> {
        let Some(list) = list_in(&mut self.raw, "keptSessions") else {
            return Vec::new();
        };
        let named = |k: &Value| {
            keys.iter().any(|(agent, session)| {
                text(k, "agent") == Some(agent) && text(k, "sessionId") == Some(session)
            })
        };
        let (gone, stay) = std::mem::take(list).into_iter().partition(named);
        *list = stay;
        gone
    }

    /// Returns records taken off the list, unless the session is on it again.
    pub fn put_back(&mut self, records: Vec<Value>) {
        let Some(list) = list_in(&mut self.raw, "keptSessions") else {
            return;
        };
        for record in records {
            let there = list.iter().any(|k| {
                text(k, "agent") == text(&record, "agent")
                    && text(k, "sessionId") == text(&record, "sessionId")
            });
            if !there {
                list.push(record);
            }
        }
    }

    /// The project's spending limit.
    pub fn limit(&self, project: &str) -> Option<Limit> {
        read_limit(self.raw.get("spendLimits")?.get(project)?)
    }

    /// Every readable spending limit by project id.
    pub fn limits(&self) -> Vec<(String, Limit)> {
        self.raw
            .get("spendLimits")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(id, v)| Some((id.clone(), read_limit(v)?)))
            .collect()
    }

    /// Sets or clears a project's spending limit.
    pub fn set_limit(&mut self, project: &str, limit: Option<Limit>) {
        if let Some(limits) = object_in(&mut self.raw, "spendLimits") {
            let value = limit.map(|l| {
                let period = if l.weekly { "week" } else { "day" };
                json!({ "amountUsd": l.amount_usd, "period": period })
            });
            put(limits, project, value, true);
        }
    }

    /// Whether the warning at `percent` was already shown for this project and period.
    pub fn warned(&self, key: &str, percent: u64) -> bool {
        self.raw
            .get("spendWarned")
            .and_then(|w| w.get(key))
            .and_then(Value::as_array)
            .is_some_and(|list| list.iter().any(|v| v.as_u64() == Some(percent)))
    }

    /// Remembers that the warning was shown.
    pub fn set_warned(&mut self, key: &str, percent: u64) {
        let Some(all) = object_in(&mut self.raw, "spendWarned") else {
            return;
        };
        if let Some(list) = list_in(all, key) {
            list.push(json!(percent));
        }
    }
}

fn read_limit(value: &Value) -> Option<Limit> {
    let amount_usd = value.get("amountUsd").and_then(Value::as_f64)?;
    let weekly = match text(value, "period")? {
        "week" => true,
        "day" => false,
        _ => return None,
    };
    (amount_usd.is_finite() && amount_usd > 0.0).then_some(Limit { amount_usd, weekly })
}

/// Warns about each saved value that cannot be read. No name or note is put in a warning.
fn check(raw: &Map<String, Value>, warnings: &mut Vec<String>) {
    let mut warn = |what: &str| warnings.push(format!("{what} could not be read and was kept"));
    if let Some(workspace) = raw.get("workspace") {
        match (workspace.is_object(), workspace.get("panes")) {
            // Most workspaces hold only the sizes of the split terminals.
            (true, None) => {}
            (true, Some(Value::Array(panes))) => {
                let bad = panes.iter().any(|pane| {
                    let mine = read_mine(pane);
                    let tab = pane.get("tabs").and_then(|t| t.get(0));
                    let care = pane.get("care");
                    pane_key(pane).is_none()
                        || tab.and_then(|t| t.get("tag")).is_some() && mine.tag.is_none()
                        || tab.and_then(|t| t.get("name")).is_some() && mine.name.is_none()
                        || pane.get("keepHere").is_some()
                            && pane.get("keepHere").and_then(Value::as_bool).is_none()
                        || care.and_then(|c| c.get("note")).is_some() && mine.note.is_none()
                        || care.and_then(|c| c.get("snooze")).is_some() && mine.snooze.is_none()
                        || care.and_then(|c| c.get("rule")).is_some() && mine.rule.is_none()
                });
                if bad {
                    warn("Part of workspace");
                }
            }
            _ => warn("workspace"),
        }
    }
    if raw.get("keptSessions").is_some_and(|v| !v.is_array()) {
        warn("keptSessions");
    }
    match raw.get("spendLimits") {
        Some(Value::Object(limits)) => {
            if limits.values().any(|v| read_limit(v).is_none()) {
                warn("A spending limit");
            }
        }
        Some(_) => warn("spendLimits"),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::Store;
    use crate::care::Mine;
    use serde_json::Map;

    #[test]
    fn keep_here_survives_saving_and_loading() {
        let mut store = Store::default();
        let mine = Mine {
            keep_here: true,
            ..Mine::default()
        };
        store.set_mine("session-key", &mine);
        let mut saved = Map::new();
        store.write(&mut saved);
        let restored = Store::parse(&saved, &mut Vec::new());
        assert!(restored
            .mine("session-key")
            .is_some_and(|mine| mine.keep_here));
    }
}
