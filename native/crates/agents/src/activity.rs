//! Tracks command windows and Git commit attempts while an agent transcript is parsed.

use crate::inventory::{CommandRun, CommandSummary, CommandWindow, InventoryAgent, SessionCommit};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub(crate) struct ActivityBuilder {
    pending: BTreeMap<String, PendingCommand>,
    command_windows: Vec<CommandWindow>,
    commits: Vec<SessionCommit>,
    commands: CommandSummary,
    /// Codex calls not yet matched with a finished item.
    called: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct PendingCommand {
    started_at_ms: i64,
    cwd: String,
    is_commit: bool,
}

#[derive(Debug, Default)]
pub(crate) struct SessionActivity {
    pub command_windows: Vec<CommandWindow>,
    pub commits: Vec<SessionCommit>,
    pub commands: CommandSummary,
}

impl ActivityBuilder {
    pub fn observe(&mut self, agent: InventoryAgent, record: &Value) {
        match agent {
            InventoryAgent::Claude | InventoryAgent::Agy => self.observe_claude(record),
            InventoryAgent::Codex => self.observe_codex(record),
        }
    }

    pub fn finish(self) -> SessionActivity {
        let mut command_windows = self.command_windows;
        command_windows.extend(self.pending.into_values().map(|command| CommandWindow {
            started_at_ms: command.started_at_ms,
            ended_at_ms: 0,
            cwd: command.cwd,
        }));
        SessionActivity {
            command_windows,
            commits: self.commits,
            commands: self.commands,
        }
    }

    fn observe_claude(&mut self, record: &Value) {
        let at_ms = timestamp(record);
        match string_at(record, "/type") {
            Some("assistant") => {
                for part in array_at(record, "/message/content") {
                    if string_at(part, "/type") != Some("tool_use")
                        || !is_shell_tool(string_at(part, "/name").unwrap_or_default())
                    {
                        continue;
                    }
                    let id = string_at(part, "/id").unwrap_or_default();
                    if id.is_empty() {
                        continue;
                    }
                    let input = part.get("input").unwrap_or(&Value::Null);
                    let command = string_at(input, "/command")
                        .or_else(|| string_at(input, "/cmd"))
                        .unwrap_or_default();
                    let cwd = string_at(input, "/workdir")
                        .or_else(|| string_at(input, "/cwd"))
                        .or_else(|| string_at(record, "/cwd"))
                        .unwrap_or_default();
                    let command_text = compact(command, 300);
                    if !command_text.is_empty() {
                        self.add_command(CommandRun {
                            id: id.to_string(),
                            text: command_text,
                            description: compact(
                                string_at(input, "/description").unwrap_or_default(),
                                120,
                            ),
                            at_ms,
                            failed: false,
                            by_helper: false,
                        });
                    }
                    self.pending.insert(
                        id.to_string(),
                        PendingCommand {
                            started_at_ms: at_ms,
                            cwd: cwd.to_string(),
                            is_commit: has_git_commit(command),
                        },
                    );
                }
            }
            Some("user") => {
                for part in array_at(record, "/message/content") {
                    if string_at(part, "/type") != Some("tool_result") {
                        continue;
                    }
                    let id = string_at(part, "/tool_use_id").unwrap_or_default();
                    let Some(command) = self.pending.remove(id) else {
                        continue;
                    };
                    let failed = bool_at(part, "/is_error");
                    self.finish_command(id, command, at_ms, failed, commit_sha(record));
                }
            }
            _ => {}
        }
    }

    fn observe_codex(&mut self, record: &Value) {
        let payload = record.get("payload").unwrap_or(&Value::Null);
        match string_at(payload, "/type") {
            Some("function_call" | "custom_tool_call" | "local_shell_call") => {
                self.codex_call(record, payload);
            }
            Some("function_call_output" | "custom_tool_call_output") => {
                self.codex_answer(record, payload);
            }
            Some("item_completed") => self.codex_item(record),
            _ => {}
        }
    }

    fn codex_call(&mut self, record: &Value, payload: &Value) {
        let Some(tool) = dawsha_timeline::transcript::codex_tool(payload) else {
            return;
        };
        let id = string_at(payload, "/call_id").unwrap_or_default();
        if id.is_empty() || !is_shell_tool(&tool.name) {
            return;
        }
        let command = dawsha_timeline::tool::command_text(&tool.input);
        let at_ms = timestamp(record);
        let cwd = string_at(&tool.input, "/workdir")
            .or_else(|| string_at(&tool.input, "/cwd"))
            .unwrap_or_default();
        let command_text = compact(&command, 300);
        if command_text.is_empty() {
            return;
        }
        self.called.insert(id.to_string(), command_text.clone());
        self.add_command(CommandRun {
            id: id.to_string(),
            text: command_text,
            description: String::new(),
            at_ms,
            failed: false,
            by_helper: false,
        });
        self.pending.insert(
            id.to_string(),
            PendingCommand {
                started_at_ms: at_ms,
                cwd: cwd.to_string(),
                is_commit: has_git_commit(&command),
            },
        );
    }

    fn codex_answer(&mut self, record: &Value, payload: &Value) {
        let id = string_at(payload, "/call_id").unwrap_or_default();
        let Some(command) = self.pending.remove(id) else {
            return;
        };
        let raw = payload.get("output").unwrap_or(&Value::Null);
        let outcome = dawsha_timeline::outcome::codex_output(raw);
        let exit = outcome
            .output
            .split_once("Process exited with code ")
            .map(|(_, rest)| rest.lines().next().unwrap_or_default().trim());
        let failed = outcome.failed || exit.is_some_and(|code| code != "0");
        self.finish_command(id, command, timestamp(record), failed, String::new());
    }

    fn finish_command(
        &mut self,
        id: &str,
        command: PendingCommand,
        ended_at_ms: i64,
        failed: bool,
        sha: String,
    ) {
        if failed {
            self.fail_command(id);
        }
        if command.started_at_ms > 0 && ended_at_ms > 0 {
            self.command_windows.push(CommandWindow {
                started_at_ms: command.started_at_ms,
                ended_at_ms,
                cwd: command.cwd.clone(),
            });
        }
        if command.is_commit && !failed {
            self.commits.push(SessionCommit {
                at_ms: command.started_at_ms,
                cwd: command.cwd,
                sha,
            });
        }
    }

    /// A finished command item, which some logs write beside the call and some instead of it.
    fn codex_item(&mut self, record: &Value) {
        let item = record.pointer("/payload/item").unwrap_or(&Value::Null);
        let ended_at_ms = timestamp(record);
        if string_at(item, "/type") != Some("CommandExecution") || ended_at_ms <= 0 {
            return;
        }
        let duration = item
            .get("duration_ms")
            .or_else(|| item.get("durationMs"))
            .and_then(Value::as_i64)
            .map_or(0, |value| value.max(0));
        let command = dawsha_timeline::tool::command_text(item);
        let command_text = compact(&command, 300);
        let failed = string_at(item, "/status") == Some("failed")
            || item
                .get("exit_code")
                .and_then(Value::as_i64)
                .is_some_and(|code| code != 0);
        let own = string_at(item, "/id").unwrap_or_default();
        let called = self
            .called
            .iter()
            .find(|(id, text)| id.as_str() == own || **text == command_text)
            .map(|(id, _)| id.clone());
        if let Some(id) = called {
            self.called.remove(&id);
            if let Some(command) = self.pending.remove(&id) {
                self.finish_command(&id, command, ended_at_ms, failed, String::new());
            } else if failed {
                self.fail_command(&id);
            }
            return;
        }
        let cwd = string_at(item, "/cwd")
            .or_else(|| string_at(record, "/cwd"))
            .unwrap_or_default();
        let started_at_ms = ended_at_ms.saturating_sub(duration);
        let id = if own.is_empty() {
            format!("codex-{ended_at_ms}")
        } else {
            own.to_string()
        };
        if !command_text.is_empty() {
            self.add_command(CommandRun {
                id: id.clone(),
                text: command_text,
                description: String::new(),
                at_ms: started_at_ms,
                failed: false,
                by_helper: false,
            });
        }
        let pending = PendingCommand {
            started_at_ms,
            cwd: cwd.to_string(),
            is_commit: has_git_commit(&command),
        };
        self.finish_command(&id, pending, ended_at_ms, failed, String::new());
    }

    fn add_command(&mut self, command: CommandRun) {
        self.commands.count = self.commands.count.saturating_add(1);
        if command.failed {
            self.commands.failed = self.commands.failed.saturating_add(1);
        }
        self.commands.recent.insert(0, command);
        self.commands.recent.truncate(100);
    }

    fn fail_command(&mut self, id: &str) {
        if let Some(command) = self
            .commands
            .recent
            .iter_mut()
            .find(|command| command.id == id && !command.failed)
        {
            command.failed = true;
            self.commands.failed = self.commands.failed.saturating_add(1);
        }
    }
}

fn timestamp(record: &Value) -> i64 {
    string_at(record, "/timestamp")
        .and_then(dawsha_timeline::transcript::parse_time)
        .unwrap_or(0)
}

fn string_at<'a>(value: &'a Value, pointer: &str) -> Option<&'a str> {
    value.pointer(pointer).and_then(Value::as_str)
}

fn compact(value: &str, max_chars: usize) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max_chars)
        .collect()
}

fn bool_at(value: &Value, pointer: &str) -> bool {
    value.pointer(pointer).and_then(Value::as_bool) == Some(true)
}

fn array_at<'a>(value: &'a Value, pointer: &str) -> &'a [Value] {
    value
        .pointer(pointer)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn is_shell_tool(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "bash" | "powershell" | "shell" | "shell_command" | "exec_command" | "local_shell"
    )
}

fn has_git_commit(command: &str) -> bool {
    let words = command
        .split(|character: char| character.is_whitespace() || matches!(character, '&' | ';' | '|'))
        .map(|word| word.trim_matches(['\'', '"', '`']).to_ascii_lowercase())
        .collect::<Vec<_>>();
    words.iter().enumerate().any(|(index, word)| {
        let git = word == "git" || word.ends_with("/git") || word.ends_with("\\git.exe");
        git && words
            .iter()
            .skip(index.saturating_add(1))
            .any(|next| next == "commit")
    })
}

fn commit_sha(record: &Value) -> String {
    let sha = [
        "/toolUseResult/gitOperation/commit/sha",
        "/tool_use_result/gitOperation/commit/sha",
        "/toolUseResult/git_operation/commit/sha",
    ]
    .into_iter()
    .find_map(|pointer| string_at(record, pointer))
    .unwrap_or_default();
    if (4..=64).contains(&sha.len()) && sha.chars().all(|character| character.is_ascii_hexdigit()) {
        sha.to_ascii_lowercase()
    } else {
        String::new()
    }
}
