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
