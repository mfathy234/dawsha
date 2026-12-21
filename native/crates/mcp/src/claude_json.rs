//! Claude JSON MCP config parsing and listing helpers.

use crate::{normal_path, Server, ServerDraft};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
pub(super) fn parse_json_object(text: Option<&str>) -> Result<Value, String> {
    match text { None | Some("") => Ok(Value::Object(Map::new())), Some(text) => serde_json::from_str::<Value>(text).map_err(|_| "Dawsha could not read this file as plain JSON. Nothing was changed; edit it by hand.".into()).and_then(|value| if value.is_object() { Ok(value) } else { Err("Dawsha could not read this file as plain JSON. Nothing was changed; edit it by hand.".into()) }) }
}
fn indent(text: Option<&str>) -> usize {
    text.and_then(|s| {
        s.lines().find_map(|line| {
            let n = line.chars().take_while(|c| *c == ' ' || *c == '\t').count();
            if n > 0 && line.trim_start().starts_with('"') {
                Some(n)
            } else {
                None
            }
        })
    })
    .unwrap_or(2)
}
pub(super) fn format_json(value: &Value, original: Option<&str>) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into());
    let wanted = indent(original);
    if wanted != 2 {
        let spaces = " ".repeat(wanted);
        text = text
            .lines()
            .map(|line| {
                let count = line.chars().take_while(|c| *c == ' ').count();
                format!(
                    "{}{}",
                    spaces.repeat(count / 2),
                    line.trim_start_matches(' ')
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    if original.is_none_or(|s| s.ends_with('\n') || s.trim().is_empty()) {
        text.push('\n');
    }
    text
}
pub(super) fn json_entry(draft: &ServerDraft) -> Value {
    let mut entry = Map::new();
    if draft.transport == "stdio" {
        entry.insert("type".into(), Value::String("stdio".into()));
        entry.insert("command".into(), Value::String(draft.command.trim().into()));
        entry.insert(
            "args".into(),
            Value::Array(draft.args.iter().cloned().map(Value::String).collect()),
        );
        entry.insert("env".into(), pairs_value(&draft.env));
    } else {
        entry.insert("type".into(), Value::String(draft.transport.clone()));
        entry.insert("url".into(), Value::String(draft.url.trim().into()));
        if !draft.headers.is_empty() {
            entry.insert("headers".into(), pairs_value(&draft.headers));
        }
    }
    Value::Object(entry)
}
pub(super) fn draft_json(name: &str, value: &Value) -> ServerDraft {
    let text = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let pairs = |key: &str| -> Vec<(String, String)> {
        value
            .get(key)
            .and_then(Value::as_object)
            .map(|map| {
                map.iter()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let args = value
        .get("args")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let transport = match value.get("type").and_then(Value::as_str) {
        Some("sse") => "sse",
        Some("http") => "http",
        Some("stdio") => "stdio",
        _ if value.get("url").is_some() && value.get("command").is_none() => "http",
        _ => "stdio",
    };
    ServerDraft {
        name: name.into(),
        transport: transport.into(),
        command: text("command"),
        args,
        env: pairs("env"),
        url: text("url"),
        headers: pairs("headers"),
    }
}
fn pairs_value(pairs: &[(String, String)]) -> Value {
    Value::Object(
        pairs
            .iter()
            .map(|(key, value)| (key.clone(), Value::String(value.clone())))
            .collect(),
    )
}
pub(super) fn json_map_mut<'a>(
    root: &'a mut Value,
    scope: &str,
    folder: Option<&Path>,
) -> Result<&'a mut Map<String, Value>, String> {
    if scope == "user" {
        return root
            .as_object_mut()
            .ok_or_else(|| "The config could not be edited.".to_string())?
            .entry("mcpServers")
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or_else(|| "The config could not be edited.".to_string());
    }
    let folder = folder.ok_or_else(|| "Choose a project.".to_string())?;
    let projects = root
        .as_object_mut()
        .ok_or_else(|| "The config could not be edited.".to_string())?
        .entry("projects")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "The config could not be edited.".to_string())?;
    let key = projects
        .keys()
        .find(|key| normal_path(Path::new(key)) == normal_path(folder))
        .cloned()
        .unwrap_or_else(|| folder.to_string_lossy().replace('\\', "/"));
    let project = projects
        .entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "The project config could not be edited.".to_string())?;
    project
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| "The project config could not be edited.".to_string())
}
pub(super) fn list_claude(
    text: &str,
    file: &Path,
    projects: &[(String, PathBuf)],
    out: &mut Vec<Server>,
) {
    if let Ok(root) = serde_json::from_str::<Value>(text) {
        list_map_value(
            &root,
            "mcpServers",
            "claude:user",
            "claude",
            "User",
            file,
            false,
            out,
        );
        for (name, folder) in projects {
            if let Some(project) = root
                .get("projects")
                .and_then(Value::as_object)
                .and_then(|map| {
                    map.iter()
                        .find(|(key, _)| normal_path(Path::new(key)) == normal_path(folder))
                        .map(|(_, value)| value)
                })
            {
                list_value(
                    project,
                    "mcpServers",
                    &format!("claude:local:{}", normal_path(folder)),
                    "claude",
                    name,
                    file,
                    true,
                    out,
                );
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn list_map_value(
    root: &Value,
    key: &str,
    prefix: &str,
    agent: &str,
    scope: &str,
    file: &Path,
    toggle: bool,
    out: &mut Vec<Server>,
) {
    if let Some(map) = root.get(key).and_then(Value::as_object) {
        for (name, value) in map {
            out.push(Server {
                id: format!("{prefix}:{name}"),
                agent: agent.into(),
                scope: scope.into(),
                name: name.clone(),
                file: file.into(),
                enabled: value.get("enabled").and_then(Value::as_bool) != Some(false),
                toggle,
            });
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn list_value(
    root: &Value,
    key: &str,
    prefix: &str,
    agent: &str,
    scope: &str,
    file: &Path,
    toggle: bool,
    out: &mut Vec<Server>,
) {
    list_map_value(root, key, prefix, agent, scope, file, toggle, out);
}
#[allow(clippy::too_many_arguments)]
pub(super) fn list_json_map(
    text: &str,
    key: &str,
    prefix: &str,
    agent: &str,
    scope: &str,
    file: &Path,
    toggle: bool,
    out: &mut Vec<Server>,
) {
    if let Ok(root) = serde_json::from_str::<Value>(text) {
        list_map_value(&root, key, prefix, agent, scope, file, toggle, out);
    }
}
