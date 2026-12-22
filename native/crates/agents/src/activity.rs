//! Tracks command windows and Git commit attempts while an agent transcript is parsed.

use crate::inventory::{
    CommandRun, CommandSummary, CommandWindow, InventoryAgent, PullCommand, SessionCommit,
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Default)]
pub(crate) struct ActivityBuilder {
    pending: BTreeMap<String, PendingCommand>,
    command_windows: Vec<CommandWindow>,
    commits: Vec<SessionCommit>,
    pull_commands: Vec<PullCommand>,
    commands: CommandSummary,
}

#[derive(Debug, Clone)]
struct PendingCommand {
    started_at_ms: i64,
    cwd: String,
    is_commit: bool,
    pull: Option<PullCommand>,
}

#[derive(Debug, Default)]
pub(crate) struct SessionActivity {
    pub command_windows: Vec<CommandWindow>,
    pub commits: Vec<SessionCommit>,
    pub pull_commands: Vec<PullCommand>,
    pub commands: CommandSummary,
}

impl ActivityBuilder {
    pub fn observe(&mut self, agent: InventoryAgent, record: &Value) {
        match agent {
            InventoryAgent::Claude => self.observe_claude(record),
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
            pull_commands: self.pull_commands,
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
                            pull: pull_command(command, cwd, at_ms),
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
                    if bool_at(part, "/is_error") {
                        self.fail_command(id);
                    }
                    if command.started_at_ms > 0 && at_ms > 0 {
                        self.command_windows.push(CommandWindow {
                            started_at_ms: command.started_at_ms,
                            ended_at_ms: at_ms,
                            cwd: command.cwd.clone(),
                        });
                    }
                    if command.is_commit && !bool_at(part, "/is_error") {
                        self.commits.push(SessionCommit {
                            at_ms: command.started_at_ms,
                            cwd: command.cwd,
                            sha: commit_sha(record),
                        });
                    }
                    if !bool_at(part, "/is_error") {
                        if let Some(pull) = command.pull {
                            self.pull_commands.push(pull);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn observe_codex(&mut self, record: &Value) {
        if string_at(record, "/payload/type") != Some("item_completed")
            || string_at(record, "/payload/item/type") != Some("CommandExecution")
        {
            return;
        }
        let item = record.pointer("/payload/item").unwrap_or(&Value::Null);
        let ended_at_ms = timestamp(record);
        if ended_at_ms <= 0 {
            return;
        }
        let duration = item
            .get("duration_ms")
            .or_else(|| item.get("durationMs"))
            .and_then(Value::as_i64)
            .map_or(0, |value| value.max(0));
        let cwd = string_at(item, "/cwd")
            .or_else(|| string_at(record, "/cwd"))
            .unwrap_or_default()
            .to_string();
        self.command_windows.push(CommandWindow {
            started_at_ms: ended_at_ms.saturating_sub(duration),
            ended_at_ms,
            cwd: cwd.clone(),
        });
        let command = string_at(item, "/command")
            .or_else(|| string_at(item, "/cmd"))
            .unwrap_or_default();
        let failed = string_at(item, "/status") == Some("failed")
            || item
                .get("exit_code")
                .and_then(Value::as_i64)
                .is_some_and(|code| code != 0);
        let command_text = compact(command, 300);
        if !command_text.is_empty() {
            self.add_command(CommandRun {
                id: string_at(item, "/id")
                    .map_or_else(|| format!("codex-{ended_at_ms}"), str::to_string),
                text: command_text,
                description: String::new(),
                at_ms: ended_at_ms.saturating_sub(duration),
                failed,
                by_helper: false,
            });
        }
        if let Some(pull) = pull_command(command, &cwd, ended_at_ms.saturating_sub(duration)) {
            if !failed {
                self.pull_commands.push(pull);
            }
        }
        if has_git_commit(command) && !failed {
            self.commits.push(SessionCommit {
                at_ms: ended_at_ms.saturating_sub(duration),
                cwd,
                sha: String::new(),
            });
        }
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

#[allow(clippy::map_or_identity)]
fn timestamp(record: &Value) -> i64 {
    string_at(record, "/timestamp")
        .and_then(dawsha_timeline::transcript::parse_time)
        .map_or(0, |value| value)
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

fn pull_command(command: &str, cwd: &str, at_ms: i64) -> Option<PullCommand> {
    let words = command
        .split_whitespace()
        .map(|word| word.trim_matches(['\'', '"', '`']))
        .collect::<Vec<_>>();
    for index in 0..words.len() {
        let (host, verb_index) = if words.get(index) == Some(&"gh")
            && words.get(index.saturating_add(1)) == Some(&"pr")
        {
            ("github", index.saturating_add(2))
        } else if words.get(index) == Some(&"az")
            && words.get(index.saturating_add(1)) == Some(&"repos")
            && words.get(index.saturating_add(2)) == Some(&"pr")
        {
            ("azure", index.saturating_add(3))
        } else {
            continue;
        };
        let verb = words.get(verb_index).copied().unwrap_or_default();
        let action = match verb {
            "merge" | "complete" => "merged",
            "close" | "abandon" => "closed",
            "view" | "show" => "seen",
            "update" if host == "azure" => azure_update_action(&words, verb_index),
            _ => continue,
        };
        let number = if host == "github" {
            words
                .get(verb_index.saturating_add(1))
                .and_then(|value| value.trim_start_matches('#').parse::<u64>().ok())
        } else {
            words.iter().enumerate().find_map(|(position, value)| {
                if let Some(number) = value.strip_prefix("--id=") {
                    number.parse::<u64>().ok()
                } else if *value == "--id" {
                    words
                        .get(position.saturating_add(1))
                        .and_then(|number| number.parse::<u64>().ok())
                } else {
                    None
                }
            })
        }?;
        if number > 0 {
            return Some(PullCommand {
                host: host.to_string(),
                action: action.to_string(),
                number,
                title: String::new(),
                cwd: cwd.to_string(),
                at_ms,
            });
        }
    }
    None
}

fn azure_update_action(words: &[&str], verb_index: usize) -> &'static str {
    let status = words
        .iter()
        .enumerate()
        .find_map(|(index, word)| {
            word.strip_prefix("--status=").or_else(|| {
                (*word == "--status")
                    .then(|| words.get(index.saturating_add(1)).copied())
                    .flatten()
            })
        })
        .or_else(|| words.get(verb_index.saturating_add(1)).copied());
    match status {
        Some("completed") => "merged",
        Some("abandoned") => "closed",
        _ => "seen",
    }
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
