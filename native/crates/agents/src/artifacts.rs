//! The pages a Claude session published to claude.ai or deleted, from the Artifact tool and the artifact connector.

use crate::inventory::ArtifactEntry;
use serde_json::Value;
use std::collections::BTreeMap;

const ARTIFACTS_MAX: usize = 100;
const URL_PREFIXES: &[&str] = &[
    "https://claude.ai/artifact/",
    "https://claude.ai/code/artifact/",
];
const PUBLISH_TOOLS: &[&str] = &[
    "publish_version",
    "publish_files",
    "edit_version",
    "create_from_type",
];

/// Only a claude.ai artifact link is ever opened from the tab.
pub fn is_artifact_url(url: &str) -> bool {
    URL_PREFIXES.iter().any(|prefix| {
        url.strip_prefix(prefix).is_some_and(|slug| {
            !slug.is_empty()
                && slug
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
        })
    })
}

/// The first artifact link in a text.
fn url_in(text: &str) -> Option<String> {
    URL_PREFIXES.iter().find_map(|prefix| {
        let start = text.find(prefix)?;
        let slug: String = text
            .get(start + prefix.len()..)?
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .collect();
        (!slug.is_empty()).then(|| format!("{prefix}{slug}"))
    })
}

fn text_at(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[derive(Clone, Debug)]
struct Pending {
    delete: bool,
    connector: bool,
    url: String,
    slug: String,
    file: String,
    title: String,
    at_ms: i64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ArtifactBuilder {
    /// Oldest publish first.
    entries: Vec<ArtifactEntry>,
    pending: BTreeMap<String, Pending>,
    slug_urls: BTreeMap<String, String>,
}

fn call_of(name: &str, input: &Value, at_ms: i64) -> Option<Pending> {
    let mut call = Pending {
        delete: false,
        connector: false,
        url: String::new(),
        slug: String::new(),
        file: String::new(),
        title: text_at(input, "title"),
        at_ms,
    };
    if name == "Artifact" {
        let action = text_at(input, "action");
        call.url = Some(text_at(input, "url"))
            .filter(|url| is_artifact_url(url))
            .unwrap_or_default();
        call.delete = action == "delete";
        if call.delete {
            return (!call.url.is_empty()).then_some(call);
        }
        let asset = input.get("asset").and_then(Value::as_bool) == Some(true);
        if !matches!(action.as_str(), "" | "publish") || asset {
            return None;
        }
        call.file = text_at(input, "file_path");
        return Some(call);
    }
    let (server, tool) = name.strip_prefix("mcp__")?.split_once("__")?;
    let server = server.to_ascii_lowercase().replace('_', "-");
    if !matches!(
        server.as_str(),
        "artifacts" | "claude-artifacts" | "claudeartifacts"
    ) {
        return None;
    }
    call.connector = true;
    // create_from_type's slug names the type, not the page it makes.
    if tool != "create_from_type" {
        call.slug = text_at(input, "slug");
    }
    if tool == "delete_artifact" {
        call.delete = true;
        return (!call.slug.is_empty()).then_some(call);
    }
    if !PUBLISH_TOOLS.contains(&tool) {
        return None;
    }
    let files = input.get("files").and_then(Value::as_array);
    let page = files.and_then(|files| {
        files
            .iter()
            .find(|file| text_at(file, "as") == "index.html")
            .or_else(|| files.first())
    });
    call.file = page.map(|page| text_at(page, "path")).unwrap_or_default();
    Some(call)
}

/// The url, slug and title a connector result names, from its first JSON text block that has one.
fn connector_page(texts: &[String]) -> (String, String, String) {
    texts
        .iter()
        .filter_map(|text| serde_json::from_str::<Value>(text).ok())
        .map(|value| {
            (
                text_at(&value, "url"),
                text_at(&value, "slug"),
                text_at(&value, "title"),
            )
        })
        .find(|(url, slug, _)| !url.is_empty() || !slug.is_empty())
        .map(|(url, slug, title)| {
            let url = Some(url)
                .filter(|url| is_artifact_url(url))
                .unwrap_or_default();
            (url, slug, title)
        })
        .unwrap_or_default()
}

impl ArtifactBuilder {
    /// Newest publish first.
    pub fn list(&self) -> Vec<ArtifactEntry> {
        self.entries.iter().rev().cloned().collect()
    }

    pub fn observe(&mut self, record: &Value, at_ms: i64) {
        let parts = record
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        for part in parts {
            match part.get("type").and_then(Value::as_str) {
                Some("tool_use") => {
                    let id = text_at(part, "id");
                    let input = part.get("input").unwrap_or(&Value::Null);
                    if let Some(call) = call_of(&text_at(part, "name"), input, at_ms) {
                        if !id.is_empty() {
                            self.pending.insert(id, call);
                        }
                    }
                }
                Some("tool_result") => {
                    if let Some(call) = self.pending.remove(&text_at(part, "tool_use_id")) {
                        let failed = part.get("is_error").and_then(Value::as_bool) == Some(true);
                        self.result(&call, failed, record, part);
                    }
                }
                _ => {}
            }
        }
    }

    fn result(&mut self, call: &Pending, failed: bool, record: &Value, part: &Value) {
        let texts: Vec<String> = match part.get("content") {
            Some(Value::String(text)) => vec![text.clone()],
            Some(Value::Array(blocks)) => blocks.iter().map(|b| text_at(b, "text")).collect(),
            _ => Vec::new(),
        };
        let known = if call.url.is_empty() {
            self.slug_urls.get(&call.slug).cloned().unwrap_or_default()
        } else {
            call.url.clone()
        };
        let key_of = |url: &str| {
            if !url.is_empty() {
                url.to_string()
            } else if !call.slug.is_empty() {
                format!("slug:{}", call.slug)
            } else if !call.delete && !call.file.is_empty() {
                format!("file:{}", call.file.replace('\\', "/"))
            } else {
                String::new()
            }
        };
        if call.delete {
            if !failed {
                self.change(&key_of(&known), false, |entry| {
                    entry.deleted = true;
                    entry.failed = false;
                });
            }
            return;
        }
        if failed {
            let gone = texts.iter().find_map(|text| {
                let after = text.split_once("<artifact-deleted")?.1;
                url_in(after)
            });
            if let Some(gone) = gone {
                self.change(&gone, false, |entry| {
                    entry.deleted = true;
                    entry.failed = false;
                });
                return;
            }
            self.change(&key_of(&known), true, |entry| {
                if !known.is_empty() {
                    entry.url.clone_from(&known);
                }
                if !call.file.is_empty() {
                    entry.file.clone_from(&call.file);
                }
                if entry.title.is_empty() {
                    entry.title.clone_from(&call.title);
                }
                entry.last_at_ms = entry.last_at_ms.max(call.at_ms);
                entry.failed = true;
            });
            return;
        }
        let structured = record.get("toolUseResult").unwrap_or(&Value::Null);
        let (url, slug, title) = if call.connector {
            connector_page(&texts)
        } else {
            let url = Some(text_at(structured, "url"))
                .filter(|url| is_artifact_url(url))
                .or_else(|| texts.iter().find_map(|text| url_in(text)))
                .unwrap_or_else(|| call.url.clone());
            (url, String::new(), text_at(structured, "title"))
        };
        let url = if url.is_empty() { known } else { url };
        for slug in [&slug, &call.slug] {
            if !slug.is_empty() && !url.is_empty() {
                self.slug_urls.insert(slug.clone(), url.clone());
            }
        }
        let key = key_of(&url);
        // A page first listed by its slug moves to its link once a result names one.
        let early = if slug.is_empty() { &call.slug } else { &slug };
        if !url.is_empty() && !early.is_empty() {
            let early = format!("slug:{early}");
            if let Some(entry) = self.entries.iter_mut().find(|entry| entry.key == early) {
                entry.key.clone_from(&key);
            }
        }
        self.change(&key, true, |entry| {
            entry.url.clone_from(&url);
            for title in [&call.title, &title] {
                if !title.is_empty() {
                    entry.title.clone_from(title);
                }
            }
            if !call.file.is_empty() {
                entry.file.clone_from(&call.file);
            }
            entry.publishes = entry.publishes.saturating_add(1);
            entry.last_at_ms = entry.last_at_ms.max(call.at_ms);
            entry.failed = false;
            entry.deleted = false;
        });
    }

    /// Changes the entry with `key` and moves it to the newest place; `add` lists it first when it is new.
    fn change(&mut self, key: &str, add: bool, edit: impl FnOnce(&mut ArtifactEntry)) {
        if key.is_empty() {
            return;
        }
        let found = self.entries.iter().position(|entry| entry.key == key);
        let mut entry = match found {
            Some(index) => self.entries.remove(index),
            None if add => ArtifactEntry {
                key: key.to_string(),
                url: String::new(),
                title: String::new(),
                file: String::new(),
                publishes: 0,
                last_at_ms: 0,
                failed: false,
                deleted: false,
            },
            None => return,
        };
        edit(&mut entry);
        self.entries.push(entry);
        if self.entries.len() > ARTIFACTS_MAX {
            self.entries.remove(0);
        }
    }
}
