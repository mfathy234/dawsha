//! Merging or replacing the projects and the named layouts of a file.

use super::{list, local, text, PROJECT_KEYS};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

pub(super) struct Projects {
    pub(super) kept: Vec<Value>,
    /// The file's project id to the id used here.
    pub(super) ids: BTreeMap<String, String>,
    pub(super) removed: Vec<String>,
    pub(super) total: usize,
    pub(super) added: usize,
    pub(super) missing: usize,
    pub(super) refused: usize,
    pub(super) setups: usize,
}

pub(super) fn projects(here: &[Value], file: &[Value], replace: bool) -> Projects {
    let mut out = Projects {
        kept: if replace { Vec::new() } else { here.to_vec() },
        ids: BTreeMap::new(),
        removed: Vec::new(),
        total: 0,
        added: 0,
        missing: 0,
        refused: 0,
        setups: 0,
    };
    let mut taken: HashSet<String> = here.iter().map(|p| text(p, "id").to_string()).collect();
    let mut matched = HashSet::new();
    let mut folders: Vec<String> = Vec::new();
    for project in file {
        let folder = text(project, "folder").trim();
        if !local(folder) {
            out.refused += 1;
            continue;
        }
        if folders.iter().any(|f| crate::recent::same(f, folder)) {
            continue;
        }
        folders.push(folder.to_string());
        out.total += 1;
        out.setups += usize::from(project.get("worktreeSetup").is_some());
        let mut clean = project.as_object().cloned().unwrap_or_default();
        clean.retain(|key, _| PROJECT_KEYS.contains(&key.as_str()));
        if !clean
            .get("iconPath")
            .and_then(Value::as_str)
            .is_some_and(local)
        {
            clean.remove("iconPath");
        }
        let found = here
            .iter()
            .find(|old| crate::recent::same(text(old, "folder"), folder));
        let id = if let Some(old) = found {
            let id = text(old, "id").to_string();
            matched.insert(id.clone());
            if replace {
                let mut next = old.as_object().cloned().unwrap_or_default();
                next.extend(clean);
                next.insert("id".into(), id.clone().into());
                next.insert("folder".into(), json!(text(old, "folder")));
                out.kept.push(next.into());
            }
            id
        } else {
            out.added += 1;
            out.missing += usize::from(!Path::new(folder).is_dir());
            let mut id = match text(project, "id") {
                "" => folder.to_lowercase(),
                id => id.to_string(),
            };
            while !taken.insert(id.clone()) {
                id.push('-');
            }
            clean.insert("id".into(), id.clone().into());
            out.kept.push(clean.into());
            id
        };
        out.ids.insert(text(project, "id").to_string(), id);
    }
    if replace {
        out.removed = here
            .iter()
            .filter(|old| !matched.contains(text(old, "id")))
            .map(|old| text(old, "name").to_string())
            .collect();
    }
    out
}

/// The file's layouts with their projects mapped to the ones here, after `start`. Only what restoring
/// reads is kept: no folders, worktrees or rules.
pub(super) fn layouts(
    start: &[Value],
    file: &[Value],
    ids: &BTreeMap<String, String>,
) -> (Vec<Value>, usize) {
    let mut kept = start.to_vec();
    let mut names: HashSet<String> = kept
        .iter()
        .map(|l| text(l, "name").trim().to_lowercase())
        .collect();
    let mut taken: HashSet<String> = kept.iter().map(|l| text(l, "id").to_string()).collect();
    let mut added = 0;
    for layout in file {
        let name = text(layout, "name").trim();
        let panes: Vec<Value> = list(layout.get("panes"))
            .iter()
            .filter_map(|pane| mapped_pane(pane, ids))
            .collect();
        let room = kept.len() < crate::layouts::MAX_LAYOUTS;
        if name.is_empty() || panes.is_empty() || !room || !names.insert(name.to_lowercase()) {
            continue;
        }
        let mut id = text(layout, "id").to_string();
        while id.is_empty() || !taken.insert(id.clone()) {
            id.push('-');
        }
        let focused = layout.get("focusedIndex").and_then(Value::as_u64);
        let mut next = json!({
            "id": id,
            "name": name,
            "createdAt": layout.get("createdAt").cloned().unwrap_or(json!(0)),
            "focusedIndex": focused.unwrap_or(0).min(panes.len() as u64 - 1),
            "panes": panes,
        });
        if let Some(splits) = layout.get("splits") {
            next["splits"] = splits.clone();
        }
        kept.push(next);
        added += 1;
    }
    (kept, added)
}

fn mapped_pane(pane: &Value, ids: &BTreeMap<String, String>) -> Option<Value> {
    let project = ids.get(text(pane, "projectId"))?;
    let pick = |from: &Value, keys: &[&str]| -> Map<String, Value> {
        keys.iter()
            .filter_map(|key| Some(((*key).to_string(), from.get(key)?.clone())))
            .collect()
    };
    let mut next = pick(pane, &["activeIndex", "fontSize", "pinned", "starred"]);
    next.insert("projectId".into(), project.clone().into());
    let tabs: Vec<Value> = list(pane.get("tabs"))
        .iter()
        .map(|tab| {
            let keys = [
                "agent",
                "label",
                "titleHint",
                "sessionId",
                "name",
                "tag",
                "view",
            ];
            Value::Object(pick(tab, &keys))
        })
        .collect();
    next.insert("tabs".into(), tabs.into());
    Some(next.into())
}
