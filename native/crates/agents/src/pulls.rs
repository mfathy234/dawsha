//! The pull requests a session dealt with: ones its commands and connector tools opened, merged,
//! closed or looked at, and ones linked in what the person typed or the agent replied. Links inside
//! files, search results, diffs and other tool text do not count.

use crate::inventory::{InventoryAgent, PullCommand, PullRequest};
use crate::pull_commands::{pull_calls, ShellPull};
use crate::pull_links::{github_link, links_in_prose, pull_url};
use serde_json::Value;
use std::collections::BTreeMap;

const PULLS_MAX: usize = 50;

/// The state after `action` happened to a pull request that was `old`.
pub fn merge_pull_state(old: &str, action: &str) -> String {
    let state = match (old, action) {
        ("merged", _) => "merged",
        (_, "merged") => "merged",
        (_, "closed") => "closed",
        (_, "reopened") => "opened",
        ("closed", _) => "closed",
        (_, "opened") => "opened",
        ("", _) => "seen",
        (old, _) => old,
    };
    state.to_string()
}

#[derive(Clone, Debug)]
enum Pending {
    Shell(Vec<ShellPull>),
    Tool(ToolPull),
}

#[derive(Clone, Debug)]
struct ToolPull {
    action: &'static str,
    title: String,
    url: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PullBuilder {
    pulls: BTreeMap<String, PullRequest>,
    /// Number-only calls, by host, folder and number.
    commands: BTreeMap<(String, String, u64), PullCommand>,
    pending: BTreeMap<String, (Pending, i64)>,
}

fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool) == Some(true)
}

fn parts(record: &Value) -> impl Iterator<Item = &Value> {
    record
        .pointer("/message/content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
}

/// The text of a tool result: a string, or a list of text blocks.
fn blocks(content: Option<&Value>) -> Vec<String> {
    match content {
        Some(Value::String(text)) => vec![text.clone()],
        Some(Value::Array(blocks)) => blocks
            .iter()
            .map(|block| text(block, "/text").to_string())
            .collect(),
        _ => Vec::new(),
    }
}

fn is_shell(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "bash" | "powershell" | "shell" | "shell_command" | "exec_command" | "local_shell"
    )
}

/// What a connector tool does to one pull request; `None` for other tools and for lists of them.
fn tool_call(name: &str, input: &Value) -> Option<ToolPull> {
    let name = name.to_ascii_lowercase();
    let about = ["pull_request", "pullrequest", "pull-request"];
    let many = name.contains("list") || name.contains("search");
    if !name.starts_with("mcp") || many || !about.iter().any(|word| name.contains(word)) {
        return None;
    }
    let status = [text(input, "/status"), text(input, "/state")]
        .join(" ")
        .to_ascii_lowercase();
    let action = if name.contains("create_pull") || name.contains("create-pull") {
        "opened"
    } else if name.contains("merge_pull") || status.contains("completed") {
        "merged"
    } else if status.contains("closed") || status.contains("abandoned") {
        "closed"
    } else {
        "seen"
    };
    let id = ["pull_number", "pullNumber", "number"]
        .iter()
        .find_map(|key| input.get(*key).and_then(Value::as_u64));
    let repository = format!("{}/{}", text(input, "/owner"), text(input, "/repo"));
    let url = id
        .and_then(|id| github_link(&repository, id))
        .unwrap_or_default();
    Some(ToolPull {
        action,
        title: if action == "opened" {
            text(input, "/title").chars().take(200).collect()
        } else {
            String::new()
        },
        url,
    })
}

/// The link a connector or `az` answer names for its pull request, read from the decoded JSON.
fn url_of(value: &Value) -> Option<String> {
    let inner = value.get("data").unwrap_or(value);
    ["html_url", "webUrl", "url"]
        .iter()
        .find_map(|key| pull_url(inner.get(*key)?.as_str()?))
        .or_else(|| {
            let id = inner.get("pullRequestId")?.as_u64()?;
            let base = text(inner, "/repository/webUrl");
            pull_url(&format!("{base}/pullrequest/{id}"))
        })
}

fn json_in(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    serde_json::Deserializer::from_str(&text[start..])
        .into_iter::<Value>()
        .next()?
        .ok()
}

/// The pull request a command's own output names: the line `gh pr create` prints, the `url:` line of
/// `gh pr view`, the sentence of a merge or close, or the JSON of `az`.
fn url_printed(call: &ShellPull, output: &str) -> Option<String> {
    if call.host == "azure" {
        return url_of(&json_in(output)?);
    }
    let mut lines = output.lines().map(str::trim);
    match call.action {
        "opened" => lines.filter_map(pull_url).next_back(),
        "merged" | "closed" | "reopened" => lines.find_map(|line| {
            let (_, rest) = line.split_once("ull request ")?;
            let (repository, rest) = rest.split_once('#')?;
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            github_link(repository, digits.parse().ok()?)
        }),
        _ => lines
            .find_map(|line| pull_url(line.strip_prefix("url:")?.trim()))
            .or_else(|| url_of(&json_in(output)?)),
    }
}

/// What the person typed, without the blocks the agent's program adds to their message.
fn typed(message: &str) -> String {
    let message = message.trim();
    if message.starts_with("<command-") {
        let args = message
            .split_once("<command-args>")
            .and_then(|(_, rest)| rest.split_once("</command-args>"));
        return args.map_or_else(String::new, |(args, _)| args.to_string());
    }
    if message.starts_with('<') || message.starts_with("[Request interrupted") {
        return String::new();
    }
    let mut out = message.to_string();
    while let Some(start) = out.find("<system-reminder>") {
        let end = out[start..]
            .find("</system-reminder>")
            .map_or(out.len(), |at| start + at + "</system-reminder>".len());
        out.replace_range(start..end, "");
    }
    out
}

impl PullBuilder {
    /// Newest first.
    pub fn pulls(&self) -> Vec<PullRequest> {
        let mut rows = self.pulls.values().cloned().collect::<Vec<_>>();
        rows.sort_by_key(|pull| std::cmp::Reverse(pull.last_at_ms));
        rows
    }

    /// Calls that name only a number; the folder's remote makes the link.
    pub fn commands(&self) -> Vec<PullCommand> {
        let mut rows = self.commands.values().cloned().collect::<Vec<_>>();
        rows.sort_by_key(|command| command.at_ms);
        rows
    }

    pub fn observe(&mut self, agent: InventoryAgent, record: &Value, at_ms: i64) {
        match agent {
            InventoryAgent::Claude | InventoryAgent::Agy => self.claude(record, at_ms),
            InventoryAgent::Codex => self.codex(record, at_ms),
        }
    }

    fn claude(&mut self, record: &Value, at_ms: i64) {
        match text(record, "/type") {
            "assistant" => {
                let error = flag(record, "isApiErrorMessage");
                for part in parts(record) {
                    match text(part, "/type") {
                        "text" if !error => self.mention(text(part, "/text"), at_ms),
                        "tool_use" => {
                            let input = part.get("input").unwrap_or(&Value::Null);
                            let cwd = text(record, "/cwd");
                            let name = text(part, "/name");
                            self.call(text(part, "/id"), name, input, cwd, at_ms);
                        }
                        _ => {}
                    }
                }
            }
            "user" => {
                for part in parts(record).filter(|part| text(part, "/type") == "tool_result") {
                    let output = blocks(part.get("content"));
                    self.answer(text(part, "/tool_use_id"), &output, flag(part, "is_error"));
                }
                let quiet = [
                    "isMeta",
                    "isSidechain",
                    "isCompactSummary",
                    "isVisibleInTranscriptOnly",
                ];
                if quiet.iter().any(|key| flag(record, key)) {
                    return;
                }
                let content = record.pointer("/message/content");
                if let Some(message) = content.and_then(Value::as_str) {
                    self.mention(&typed(message), at_ms);
                }
                for part in parts(record).filter(|part| text(part, "/type") == "text") {
                    self.mention(&typed(text(part, "/text")), at_ms);
                }
            }
            "queue-operation" if text(record, "/reason") == "absorbed_mid_turn" => {
                self.mention(&typed(text(record, "/content")), at_ms);
            }
            _ => {}
        }
    }

    fn codex(&mut self, record: &Value, at_ms: i64) {
        let Some(payload) = record.get("payload") else {
            return;
        };
        match text(payload, "/type") {
            "user_message" => self.mention(&typed(text(payload, "/message")), at_ms),
            "agent_message" => self.mention(text(payload, "/message"), at_ms),
            "message" if text(payload, "/role") == "assistant" => {
                for part in blocks(payload.get("content")) {
                    self.mention(&part, at_ms);
                }
            }
            "function_call" | "custom_tool_call" | "local_shell_call" => {
                let Some(tool) = dawsha_timeline::transcript::codex_tool(payload) else {
                    return;
                };
                let namespace = text(payload, "/namespace");
                let name = if namespace.starts_with("mcp") && !tool.name.starts_with("mcp") {
                    format!("{namespace}__{}", tool.name)
                } else {
                    tool.name
                };
                let cwd = text(&tool.input, "/workdir");
                self.call(text(payload, "/call_id"), &name, &tool.input, cwd, at_ms);
            }
            "function_call_output" | "custom_tool_call_output" => {
                let raw = payload.get("output").unwrap_or(&Value::Null);
                let outcome = dawsha_timeline::outcome::codex_output(raw);
                let failed = outcome.failed || flag(payload, "is_error");
                self.answer(text(payload, "/call_id"), &[outcome.output], failed);
            }
            "item_completed" => self.item(payload.get("item").unwrap_or(&Value::Null), at_ms),
            _ => {}
        }
    }

    fn item(&mut self, item: &Value, at_ms: i64) {
        let id = text(item, "/id");
        let id = if id.is_empty() { "item" } else { id };
        let failed = text(item, "/status") == "failed"
            || item
                .get("exit_code")
                .and_then(Value::as_i64)
                .is_some_and(|code| code != 0);
        match text(item, "/type") {
            "CommandExecution" => {
                let command = dawsha_timeline::tool::command_text(item);
                let input = serde_json::json!({ "command": command });
                self.call(id, "shell", &input, text(item, "/cwd"), at_ms);
                let output = [text(item, "/aggregated_output"), text(item, "/output")].concat();
                self.answer(id, &[output], failed);
            }
            "McpToolCall" => {
                let name = format!("mcp__{}__{}", text(item, "/server"), text(item, "/tool"));
                let arguments = item.get("arguments").unwrap_or(&Value::Null);
                self.call(id, &name, arguments, "", at_ms);
                let result = item.get("result").unwrap_or(&Value::Null);
                let error = failed || flag(result, "isError");
                self.answer(id, &blocks(result.get("content")), error);
            }
            _ => {}
        }
    }

    fn call(&mut self, id: &str, name: &str, input: &Value, cwd: &str, at_ms: i64) {
        let pending = if is_shell(name) {
            let command = dawsha_timeline::tool::command_text(input);
            let folder = [text(input, "/workdir"), text(input, "/cwd"), cwd]
                .into_iter()
                .find(|folder| !folder.is_empty())
                .unwrap_or_default();
            let calls = pull_calls(&command, folder);
            (!calls.is_empty()).then_some(Pending::Shell(calls))
        } else {
            tool_call(name, input).map(Pending::Tool)
        };
        if let Some(pending) = pending.filter(|_| !id.is_empty()) {
            self.pending.insert(id.to_string(), (pending, at_ms));
        }
    }

    fn answer(&mut self, id: &str, output: &[String], failed: bool) {
        let Some((pending, at_ms)) = self.pending.remove(id) else {
            return;
        };
        if failed {
            return;
        }
        match pending {
            Pending::Tool(call) => {
                let url = output
                    .iter()
                    .find_map(|block| url_of(&serde_json::from_str::<Value>(block).ok()?))
                    .unwrap_or(call.url);
                self.touch(url, call.action, &call.title, at_ms);
            }
            Pending::Shell(calls) => {
                let output = output.join("\n");
                let mut opened = String::new();
                for call in calls {
                    self.ran(call, &output, at_ms, &mut opened);
                }
            }
        }
    }

    /// `opened` is the request the same command opened before this call. A call after it that names no number,
    /// or only a variable, is about that one.
    fn ran(&mut self, call: ShellPull, output: &str, at_ms: i64, opened: &mut String) {
        let url = if call.url.is_empty() && (call.number == 0 || call.action == "opened") {
            url_printed(&call, output).unwrap_or_else(|| opened.clone())
        } else {
            call.url
        };
        if !url.is_empty() {
            if call.action == "opened" {
                opened.clone_from(&url);
            }
            self.touch(url, call.action, &call.title, at_ms);
            return;
        }
        let Some(cwd) = call.cwd.filter(|_| call.number > 0) else {
            return;
        };
        let key = (call.host.to_string(), cwd.clone(), call.number);
        let old = self.commands.get(&key);
        let action = merge_pull_state(old.map_or("", |old| old.action.as_str()), call.action);
        self.commands.insert(
            key,
            PullCommand {
                host: call.host.to_string(),
                action,
                number: call.number,
                title: call.title,
                cwd,
                at_ms,
            },
        );
    }

    fn mention(&mut self, message: &str, at_ms: i64) {
        for url in links_in_prose(message) {
            self.touch(url, "seen", "", at_ms);
        }
    }

    fn touch(&mut self, url: String, action: &str, title: &str, at_ms: i64) {
        if url.is_empty() {
            return;
        }
        let entry = self
            .pulls
            .entry(url.to_ascii_lowercase())
            .or_insert_with(|| PullRequest {
                url,
                title: String::new(),
                state: String::new(),
                last_at_ms: at_ms,
            });
        entry.state = merge_pull_state(&entry.state, action);
        if !title.is_empty() {
            entry.title = title.to_string();
        }
        entry.last_at_ms = entry.last_at_ms.max(at_ms);
        if self.pulls.len() > PULLS_MAX {
            let oldest = self
                .pulls
                .iter()
                .min_by_key(|(_, pull)| pull.last_at_ms)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                self.pulls.remove(&oldest);
            }
        }
    }
}
