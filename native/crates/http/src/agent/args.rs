//! The words after `dawsha http`, read as Electron's `parseHttpArgs` reads them, and the saved request paths.

use super::resolve::text;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    List,
    Envs,
    Run,
    Send,
    Last,
    Runner,
    Mock,
}

pub(super) struct Action {
    pub kind: Kind,
    pub target: String,
    pub environment: Option<String>,
    pub variables: BTreeMap<String, String>,
    pub headers: Vec<String>,
    pub data: Option<String>,
    pub data_file: Option<String>,
    pub iterations: usize,
    pub count: usize,
    pub mock_action: String,
}

pub(super) fn parse(args: &[String]) -> Result<Action, String> {
    let (first, rest) = args
        .split_first()
        .map_or(("", args), |(a, b)| (a.as_str(), b));
    let kind = match first {
        "list" => Kind::List,
        "envs" => Kind::Envs,
        "run" => Kind::Run,
        "send" => Kind::Send,
        "last" => Kind::Last,
        "runner" => Kind::Runner,
        "mock" => Kind::Mock,
        _ => return Err("Use http list|envs|run|send|last|runner|mock.".into()),
    };
    let mut action = Action {
        kind,
        target: String::new(),
        environment: None,
        variables: BTreeMap::new(),
        headers: Vec::new(),
        data: None,
        data_file: None,
        iterations: 1,
        count: 1,
        mock_action: String::new(),
    };
    let mut positional: Vec<&str> = Vec::new();
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        if !word.starts_with("--") {
            positional.push(word);
            continue;
        }
        let (key, inline) = match word.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (word.as_str(), None),
        };
        if !["--env", "--var", "--header", "--data", "--iterations"].contains(&key) {
            return Err(format!("Unknown HTTP option '{}'.", short(key)));
        }
        let next = || {
            words
                .next()
                .map(String::as_str)
                .filter(|v| !v.starts_with("--"))
        };
        let Some(value) = inline.or_else(next) else {
            return Err(format!("{key} needs a value."));
        };
        match key {
            "--env" => action.environment = Some(value.to_string()),
            "--header" => action.headers.push(value.to_string()),
            "--data" if kind == Kind::Runner => action.data_file = Some(value.to_string()),
            "--data" => action.data = Some(value.to_string()),
            "--iterations" => action.iterations = value.parse().unwrap_or(0),
            _ => match value.split_once('=').filter(|(name, _)| !name.is_empty()) {
                Some((name, value)) => {
                    action.variables.insert(name.to_string(), value.to_string());
                }
                None => return Err("--var needs key=value.".into()),
            },
        }
    }
    if !(1..=10_000).contains(&action.iterations) {
        return Err("Iterations must be from 1 to 10000.".into());
    }
    match kind {
        Kind::Mock => {
            let sub = positional.first().copied().unwrap_or("");
            if !["start", "stop", "list"].contains(&sub) || positional.len() > 2 {
                return Err("Use http mock start|stop <id>, or http mock list.".into());
            }
            action.mock_action = sub.to_string();
            action.target = positional.get(1).copied().unwrap_or("").to_string();
            if sub != "list" && action.target.is_empty() {
                return Err(format!("http mock {sub} needs a mock id."));
            }
        }
        Kind::Last => {
            action.count = positional.first().map_or(1, |n| n.parse().unwrap_or(0));
            if positional.len() > 1 || !(1..=100).contains(&action.count) {
                return Err("http last accepts a count from 1 to 100.".into());
            }
        }
        Kind::List | Kind::Envs => {
            if !positional.is_empty() {
                return Err(format!("http {first} takes no arguments."));
            }
        }
        Kind::Run | Kind::Send | Kind::Runner => {
            action.target = positional.join(" ");
            if action.target.is_empty() {
                let wanted = if kind == Kind::Send {
                    "curl command or METHOD URL"
                } else {
                    "saved path"
                };
                return Err(format!("http {first} needs a {wanted}."));
            }
        }
    }
    Ok(action)
}

/// A name the agent gave, cut so an error cannot grow with it.
pub(super) fn short(name: &str) -> String {
    name.chars().take(200).collect()
}

/// A saved request and the path that names it.
pub(super) struct Saved<'a> {
    pub request: &'a Value,
    pub path: String,
}

fn ids(value: &Value) -> impl Iterator<Item = &str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

fn visit<'a>(
    collection: &'a Value,
    order: &'a Value,
    prefix: &str,
    seen: &mut BTreeSet<&'a str>,
    requests: &mut Vec<Saved<'a>>,
    folders: &mut Vec<(String, String)>,
) {
    for id in ids(order) {
        if !seen.insert(id) {
            continue;
        }
        if let Some(request) = collection.get("requests").and_then(|r| r.get(id)) {
            let path = format!("{prefix}/{}", text(request, "name"));
            requests.push(Saved { request, path });
        }
        if let Some(folder) = collection.get("folders").and_then(|f| f.get(id)) {
            let path = format!("{prefix}/{}", text(folder, "name"));
            folders.push((id.to_string(), path.clone()));
            visit(collection, &folder["order"], &path, seen, requests, folders);
        }
    }
}

/// The saved requests of a collection, or of one of its folders, in order.
pub(super) fn request_paths<'a>(collection: &'a Value, folder: Option<&str>) -> Vec<Saved<'a>> {
    let folder = folder.and_then(|id| collection.get("folders").and_then(|f| f.get(id)));
    let name = text(collection, "name");
    let (order, prefix) = match folder {
        Some(folder) => (&folder["order"], format!("{name}/{}", text(folder, "name"))),
        None => (&collection["order"], name.to_string()),
    };
    let mut requests = Vec::new();
    visit(
        collection,
        order,
        &prefix,
        &mut BTreeSet::new(),
        &mut requests,
        &mut Vec::new(),
    );
    requests
}

/// `None` when the path names no folder; `Some(None)` for the collection itself.
pub(super) fn find_folder(collection: &Value, path: &str) -> Option<Option<String>> {
    if path == text(collection, "name") || path == text(collection, "id") {
        return Some(None);
    }
    let mut order = &collection["order"];
    let mut found = None;
    for part in path.split('/').skip(1) {
        let id = ids(order).find(|id| {
            collection
                .get("folders")
                .and_then(|f| f.get(*id))
                .is_some_and(|folder| text(folder, "name") == part)
        })?;
        order = &collection["folders"][id]["order"];
        found = Some(id.to_string());
    }
    Some(found)
}

/// What `http list` answers for one collection.
pub(super) fn collection_paths(collection: &Value) -> Vec<Value> {
    let (id, name) = (text(collection, "id"), text(collection, "name"));
    let mut requests = Vec::new();
    let mut folders = Vec::new();
    visit(
        collection,
        &collection["order"],
        name,
        &mut BTreeSet::new(),
        &mut requests,
        &mut folders,
    );
    let mut output = vec![json!({"kind": "collection", "collectionId": id, "path": name})];
    output.extend(folders.into_iter().map(|(folder, path)| {
        json!({"kind": "folder", "collectionId": id, "folderId": folder, "path": path})
    }));
    output.extend(requests.into_iter().map(|saved| {
        json!({"path": saved.path, "collectionId": id, "requestId": text(saved.request, "id"),
            "method": text(saved.request, "method"), "kind": text(saved.request, "kind")})
    }));
    output
}
