//! Public MCP config operations and shared validation.

use crate::claude_json::{
    draft_json, format_json, json_entry, json_map_mut, list_claude, list_json_map,
    parse_json_object,
};
use crate::codex_toml::{draft_toml, list_codex, parse_toml, toml_entry};
use crate::paths::normal_path;
use crate::{read_snapshot, read_text, save_atomically, Server, ServerDraft};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut, Item, Table};
pub fn list_servers(
    claude_file: &Path,
    projects: &[(String, PathBuf)],
    codex_file: &Path,
) -> Result<Vec<Server>, String> {
    let mut out = Vec::new();
    if let Some(text) = read_text(claude_file) {
        list_claude(&text, claude_file, projects, &mut out);
    }
    for (name, folder) in projects {
        if let Some(text) = read_text(&folder.join(".mcp.json")) {
            list_json_map(
                &text,
                "mcpServers",
                &format!("claude:mcpjson:{}", normal_path(folder)),
                "claude",
                &format!("{name} (.mcp.json)"),
                &folder.join(".mcp.json"),
                false,
                &mut out,
            );
        }
    }
    if let Some(text) = read_text(codex_file) {
        list_codex(&text, codex_file, &mut out);
    }
    Ok(out)
}

/// The key a project folder's servers carry in their ids, so a listed server can be matched to its folder.
pub fn folder_key(path: &Path) -> String {
    normal_path(path)
}

/// Reads one server's definition with its values, so the edit form can show and keep them.
pub fn read_server(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    name: &str,
) -> Result<ServerDraft, String> {
    let text = read_text(path).ok_or_else(|| "The file could not be read.".to_string())?;
    let missing = || "That server is no longer in the file.".to_string();
    if agent == "claude" {
        let mut root = parse_json_object(Some(&text))?;
        let map = json_map_mut(&mut root, scope, project_folder)?;
        map.get(name)
            .map(|value| draft_json(name, value))
            .ok_or_else(missing)
    } else if agent == "codex" {
        let doc = parse_toml(Some(&text))?;
        doc.get("mcp_servers")
            .and_then(Item::as_table_like)
            .and_then(|map| map.get(name))
            .map(|item| draft_toml(name, item))
            .ok_or_else(missing)
    } else {
        Err("That agent's MCP config is managed by its own command.".into())
    }
}

/// Adds a server to the selected Claude JSON or Codex TOML config file.
pub fn add_server(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    draft: &ServerDraft,
) -> Result<(), String> {
    draft.validate(&[agent.to_string()])?;
    if agent == "claude" {
        let before = read_text(path);
        let mut root = parse_json_object(before.as_deref())?;
        let map = json_map_mut(&mut root, scope, project_folder)?;
        if map.contains_key(&draft.name) {
            return Err(format!("{} is already in this file.", draft.name));
        }
        map.insert(draft.name.clone(), json_entry(draft));
        let text = format_json(&root, before.as_deref());
        write_edit(path, before, &text)
    } else if agent == "codex" {
        let before = read_text(path);
        let mut doc = parse_toml(before.as_deref())?;
        let table = doc
            .as_table_mut()
            .entry("mcp_servers")
            .or_insert(Item::Table(Table::new()))
            .as_table_mut()
            .ok_or_else(|| "The Codex server table could not be edited.".to_string())?;
        if table.contains_key(&draft.name) {
            return Err(format!("{} is already in this file.", draft.name));
        }
        table.insert(&draft.name, toml_entry(draft));
        write_edit(path, before, &doc.to_string())
    } else {
        Err("That agent's MCP config is managed by its own command.".into())
    }
}

/// Removes a named server from the selected scope, preserving unrelated config values.
pub fn remove_server(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    name: &str,
) -> Result<(), String> {
    edit_server(path, agent, scope, project_folder, name, None, None)
}

/// Replaces a named server definition and keeps unmanaged entry values.
pub fn replace_server(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    from: &str,
    draft: &ServerDraft,
) -> Result<(), String> {
    draft.validate(&[agent.to_string()])?;
    edit_server(
        path,
        agent,
        scope,
        project_folder,
        from,
        Some(draft),
        Some(&draft.name),
    )
}

/// Changes the enabled state of one server in a supported config file.
pub fn set_enabled(
    path: &Path,
    agent: &str,
    scope: &str,
    project_folder: Option<&Path>,
    name: &str,
    enabled: bool,
) -> Result<(), String> {
    if agent == "codex" {
        let before = read_snapshot(path)?;
        let mut doc = before
            .text
            .parse::<DocumentMut>()
            .map_err(|_| "The Codex config could not be read.".to_string())?;
        let item = doc
            .get_mut("mcp_servers")
            .and_then(Item::as_table_like_mut)
            .and_then(|map| map.get_mut(name))
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        if let Some(table) = item.as_table_like_mut() {
            table.insert("enabled", value(enabled));
        } else {
            return Err("Dawsha cannot switch this server. Edit the file instead.".into());
        }
        return save_atomically(path, &doc.to_string(), &before);
    }
    if agent != "claude" || scope != "project" {
        return Err("Dawsha cannot switch this server. Edit the file instead.".into());
    }
    let before = read_snapshot(path)?;
    let mut root = parse_json_object(Some(&before.text))?;
    let projects = root
        .get_mut("projects")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "That server is no longer in the file.".to_string())?;
    let key = projects
        .keys()
        .find(|key| {
            project_folder.is_some_and(|folder| normal_path(Path::new(key)) == normal_path(folder))
        })
        .cloned()
        .ok_or_else(|| "That server is no longer in the file.".to_string())?;
    let project = projects
        .get_mut(&key)
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "That server is no longer in the file.".to_string())?;
    if !project
        .get("mcpServers")
        .and_then(Value::as_object)
        .is_some_and(|servers| servers.contains_key(name))
    {
        return Err("That server is no longer in the file.".into());
    }
    let disabled = project
        .entry("disabledMcpServers")
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| "The project config could not be edited.".to_string())?;
    disabled.retain(|item| item.as_str() != Some(name));
    if !enabled {
        disabled.push(Value::String(name.to_string()));
    }
    if disabled.is_empty() {
        project.remove("disabledMcpServers");
    }
    save_atomically(path, &format_json(&root, Some(&before.text)), &before)
}

/// Parses Claude's `mcp list` output into server status rows.
pub(crate) fn has_line_break(value: &str) -> bool {
    value.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
}
pub(crate) fn valid_url(url: &str) -> bool {
    (url.starts_with("http://") || url.starts_with("https://"))
        && url
            .split("//")
            .nth(1)
            .is_some_and(|host| !host.split('/').next().unwrap_or_default().is_empty())
        && url.len() <= 2000
        && !has_line_break(url)
}
pub(crate) fn validate_pairs(pairs: &[(String, String)], headers: bool) -> Result<(), String> {
    if pairs.len() > 100 {
        return Err("There are too many entries.".into());
    }
    let mut keys = Vec::new();
    for (key, value) in pairs {
        let valid = if headers {
            !key.is_empty()
                && key
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
        } else {
            !key.is_empty()
                && key
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if !valid || key.len() > 200 || value.len() > 4000 || has_line_break(value) {
            return Err("Enter valid variable or header names and values.".into());
        }
        if keys
            .iter()
            .any(|seen: &String| seen.eq_ignore_ascii_case(key))
        {
            return Err("Names must be different.".into());
        }
        keys.push(key.clone());
    }
    Ok(())
}

fn write_edit(path: &Path, before: Option<String>, text: &str) -> Result<(), String> {
    if let Some(old) = before {
        let snapshot = read_snapshot(path)?;
        if snapshot.text != old {
            return Err(
                "The file changed while Dawsha was saving. Nothing was written; try again.".into(),
            );
        }
        save_atomically(path, text, &snapshot)
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| "The file could not be created. Nothing was changed.".to_string())?;
        }
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .and_then(|mut file| file.write_all(text.as_bytes()))
            .map_err(|_| "The file could not be created. Nothing was changed.".to_string())
    }
}
fn edit_server(
    path: &Path,
    agent: &str,
    scope: &str,
    folder: Option<&Path>,
    name: &str,
    draft: Option<&ServerDraft>,
    new_name: Option<&str>,
) -> Result<(), String> {
    let before = read_text(path).ok_or_else(|| "The file could not be read.".to_string())?;
    if agent == "claude" {
        let mut root = parse_json_object(Some(&before))?;
        let map = json_map_mut(&mut root, scope, folder)?;
        let old = map
            .remove(name)
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        if let Some(draft) = draft {
            if new_name != Some(name) && map.contains_key(&draft.name) {
                map.insert(name.into(), old);
                return Err(format!("{} is already in this file.", draft.name));
            }
            let mut entry = json_entry(draft);
            if let (Some(new), Some(previous)) = (entry.as_object_mut(), old.as_object()) {
                for (key, value) in previous {
                    if ![
                        "type", "command", "args", "env", "url", "httpUrl", "headers",
                    ]
                    .contains(&key.as_str())
                    {
                        new.insert(key.clone(), value.clone());
                    }
                }
            }
            map.insert(draft.name.clone(), entry);
        }
        write_edit(
            path,
            Some(before.clone()),
            &format_json(&root, Some(&before)),
        )
    } else if agent == "codex" {
        let mut doc = parse_toml(Some(&before))?;
        let map = doc
            .get_mut("mcp_servers")
            .and_then(Item::as_table_like_mut)
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        let old = map
            .remove(name)
            .ok_or_else(|| "That server is no longer in the file.".to_string())?;
        if let Some(draft) = draft {
            if new_name != Some(name) && map.contains_key(&draft.name) {
                map.insert(name, old);
                return Err(format!("{} is already in this file.", draft.name));
            }
            let mut entry = toml_entry(draft);
            if let (Some(new), Some(previous)) = (entry.as_table_mut(), old.as_table()) {
                for (key, value) in previous.iter() {
                    if !["command", "args", "env", "url", "http_headers"].contains(&key) {
                        new.insert(key, value.clone());
                    }
                }
            }
            map.insert(&draft.name, entry);
        }
        write_edit(path, Some(before), &doc.to_string())
    } else {
        Err("That agent's MCP config is managed by its own command.".into())
    }
}
