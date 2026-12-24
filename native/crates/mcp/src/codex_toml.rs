//! Codex TOML MCP config parsing and listing helpers.

use crate::{Server, ServerDraft};
use std::path::Path;
use toml_edit::{value, DocumentMut, Item, Table};
pub(super) fn parse_toml(text: Option<&str>) -> Result<DocumentMut, String> {
    text.unwrap_or_default()
        .parse::<DocumentMut>()
        .map_err(|_| "The Codex config could not be read.".into())
}
pub(super) fn toml_entry(draft: &ServerDraft) -> Item {
    let mut table = Table::new();
    if draft.transport == "stdio" {
        table.insert("command", value(draft.command.trim()));
        let mut args = toml_edit::Array::new();
        for arg in &draft.args {
            args.push(arg.as_str());
        }
        table.insert("args", value(args));
        if !draft.env.is_empty() {
            let mut env = Table::new();
            for (key, val) in &draft.env {
                env.insert(key, value(val));
            }
            table.insert("env", Item::Table(env));
        }
    } else {
        table.insert("url", value(draft.url.trim()));
        if !draft.headers.is_empty() {
            let mut headers = Table::new();
            for (key, val) in &draft.headers {
                headers.insert(key, value(val));
            }
            table.insert("http_headers", Item::Table(headers));
        }
    }
    Item::Table(table)
}
pub(super) fn draft_toml(name: &str, item: &Item) -> ServerDraft {
    let table = item.as_table_like();
    let get = |key: &str| table.and_then(|table| table.get(key));
    let text = |key: &str| {
        get(key)
            .and_then(Item::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let pairs = |key: &str| -> Vec<(String, String)> {
        get(key)
            .and_then(Item::as_table_like)
            .map(|map| {
                map.iter()
                    .map(|(k, v)| (k.to_string(), v.as_str().unwrap_or_default().to_string()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let args = get("args")
        .and_then(Item::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let transport = if get("url").is_some() && get("command").is_none() {
        "http"
    } else {
        "stdio"
    };
    ServerDraft {
        name: name.into(),
        transport: transport.into(),
        command: text("command"),
        args,
        env: pairs("env"),
        url: text("url"),
        headers: pairs("http_headers"),
    }
}
pub(super) fn list_codex(text: &str, file: &Path, out: &mut Vec<Server>) {
    if let Ok(doc) = text.parse::<DocumentMut>() {
        if let Some(map) = doc.get("mcp_servers").and_then(Item::as_table_like) {
            for (name, item) in map.iter() {
                out.push(Server {
                    id: format!("codex:user:{name}"),
                    agent: "codex".into(),
                    scope: "User".into(),
                    name: name.into(),
                    file: file.into(),
                    enabled: item.get("enabled").and_then(Item::as_bool) != Some(false),
                    toggle: true,
                });
            }
        }
    }
}
