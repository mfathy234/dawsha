//! Extracts the focused session's plan, helpers, connectors, skills and pull requests.

pub use crate::artifacts::is_artifact_url;
pub use crate::file_touches::merge_git_changes;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The log format to read for the inventory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryAgent {
    /// Claude Code JSONL transcript.
    Claude,
    /// Codex JSONL rollout.
    Codex,
    /// Antigravity JSONL transcript.
    Agy,
}

/// One current to-do step from the session log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryStep {
    /// User-facing step label.
    pub label: String,
    /// Agent-reported state such as `completed` or `in_progress`.
    pub status: String,
    /// What the step reads while it is under way ("Fixing the tests"), when the agent gave it.
    pub active: Option<String>,
}

/// A helper named by the session's own log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryHelper {
    /// Session or thread identifier when the log gave one.
    pub id: String,
    /// Short role or task name. Free-form prompt text is never kept.
    pub label: String,
    /// Helper type or role from its metadata.
    pub kind: String,
    /// Model reported by the helper metadata or transcript.
    pub model: String,
    /// Current state label.
    pub status: String,
    /// Output tokens read from the helper transcript.
    pub tokens: u64,
    /// Latest short tool activity.
    pub activity: String,
    /// Recent short tool activities, oldest first.
    pub recent: Vec<String>,
    /// Final helper report when the transcript contains one.
    pub result: String,
    /// Start time in Unix milliseconds.
    pub started_at_ms: i64,
    /// End time in Unix milliseconds, or zero while running.
    pub ended_at_ms: i64,
}

/// A connector server and the number of calls the session made to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorUse {
    /// Stable lower-case grouping name.
    pub name: String,
    /// Number of calls seen in the readable log.
    pub calls: usize,
    /// Calls whose logged result reported an error.
    pub failed: usize,
    /// Recent calls, oldest first, capped at twenty per server.
    pub recent: Vec<ConnectorCall>,
}

/// A safe summary of one connector call shown in the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectorCall {
    /// The transcript's call id.
    pub id: String,
    /// A short tool name without the server namespace.
    pub tool: String,
    /// One short, selected argument value.
    pub summary: String,
    /// Unix timestamp in milliseconds, or zero when absent.
    pub at_ms: i64,
    /// Whether the logged result reports failure.
    pub failed: bool,
    /// Whether Claude marked this call as belonging to a helper.
    pub by_helper: bool,
}

/// A Claude connector server still marked unavailable by its latest status record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedServer {
    /// Connector name from the transcript.
    pub name: String,
    /// Short connection error from Claude's status record.
    pub error: String,
    /// Time of the connection failure in Unix milliseconds.
    pub at_ms: i64,
}

/// A pull request the session looked at or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullRequest {
    /// Normalized pull request URL.
    pub url: String,
    /// Title supplied when the request was opened, when available.
    pub title: String,
    /// Latest known state: opened, merged, closed or seen.
    pub state: String,
    /// Last transcript activity time in Unix milliseconds.
    pub last_at_ms: i64,
}

/// A shell pull-request command that needs its local remote to turn a bare number into a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullCommand {
    /// Host family selected by the command: `github` or `azure`.
    pub host: String,
    /// Action reported by the command.
    pub action: String,
    /// Pull-request number when the command names one directly.
    pub number: u64,
    /// Title supplied to a create command, when present.
    pub title: String,
    /// Command working folder recorded by the agent.
    pub cwd: String,
    /// Command start time in Unix milliseconds.
    pub at_ms: i64,
}

/// One shell command listed in the session's background work section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRun {
    /// Transcript tool or item ID.
    pub id: String,
    /// Single-line command text, capped at 300 characters.
    pub text: String,
    /// Short purpose supplied by Claude, when available.
    pub description: String,
    /// Command start or completion time in Unix milliseconds.
    pub at_ms: i64,
    /// Whether the command reported a nonzero result.
    pub failed: bool,
    /// Whether a child helper ran the command.
    pub by_helper: bool,
}

/// Command counts and the newest one hundred command rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandSummary {
    /// Total commands observed, including entries outside `recent`.
    pub count: usize,
    /// Number of commands that failed.
    pub failed: usize,
    /// Newest command first, capped at one hundred entries.
    pub recent: Vec<CommandRun>,
}

/// Time bounds during which an agent shell command could have written files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandWindow {
    /// Command start time in Unix milliseconds.
    pub started_at_ms: i64,
    /// Command finish time, or zero while a Claude command is still running.
    pub ended_at_ms: i64,
    /// Working folder recorded for the command, when available.
    pub cwd: String,
}

/// A session shell command that attempted a Git commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCommit {
    /// Time the command started in Unix milliseconds.
    pub at_ms: i64,
    /// Working folder recorded for the command, when available.
    pub cwd: String,
    /// Exact commit ID when the log recorded it; empty when Git time matching is needed.
    pub sha: String,
}

/// A Git change written while a session shell command ran.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedFile {
    /// Plain path of the changed file, without a Windows device prefix.
    pub path: String,
    /// Whether Git reports the file as new, untracked or renamed.
    pub created: bool,
}

/// One file the session read or changed, folded across its tool and command log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileTouch {
    /// The path as the session named it.
    pub path: String,
    /// Number of reads.
    pub reads: usize,
    /// Number of edits.
    pub edits: usize,
    /// Whether an edit created the file.
    pub created: bool,
    /// Added line count.
    pub added: u64,
    /// Removed line count.
    pub removed: u64,
    /// Last touch time in Unix milliseconds.
    pub last_at_ms: i64,
    /// Every touch came from a helper.
    pub by_helper: bool,
    /// Every touch came from a shell command.
    pub via_shell: bool,
    /// Whether Git found a change not otherwise explained by the log.
    pub seen_by_git: bool,
}

/// An artifact page published or deleted during a Claude session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactEntry {
    /// Stable link or pending identity.
    pub key: String,
    /// Safe claude.ai artifact link, when known.
    pub url: String,
    /// Page title.
    pub title: String,
    /// Local source file, when one was published.
    pub file: String,
    /// Successful publishes and updates.
    pub publishes: usize,
    /// Last call timestamp.
    pub last_at_ms: i64,
    /// Last publish failed.
    pub failed: bool,
    /// Page was deleted.
    pub deleted: bool,
}

/// A skill name and the number of times the session used it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillUse {
    /// Skill name without its local path.
    pub name: String,
    /// Number of uses seen in the readable log.
    pub uses: usize,
    /// The skill's `SKILL.md`, when the log named it.
    pub path: String,
    /// Whether a typed slash command started it.
    pub typed: bool,
}

/// Counts shown in the In this chat inventory.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InventoryTotals {
    /// Number of plan steps.
    pub todos: usize,
    /// Number of completed plan steps.
    pub completed_todos: usize,
    /// Number of helpers named by the parent transcript.
    pub helpers: usize,
    /// Number of connector calls.
    pub connector_calls: usize,
    /// Number of skill uses.
    pub skill_uses: usize,
    /// Number of distinct pull requests.
    pub pull_requests: usize,
    /// Shell commands run by this session and its helpers.
    pub commands: usize,
    /// Failed shell commands.
    pub failed_commands: usize,
}

/// Parsed focused-session inventory. It contains labels and counts, not prompts or raw log records.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatInventory {
    /// Whether the session's log was found.
    pub log_found: bool,
    /// Whether the log was so long that only its newest part was counted.
    pub truncated: bool,
    /// Latest plan written in the log.
    pub plan: Vec<InventoryStep>,
    /// Helpers named in the parent transcript.
    pub helpers: Vec<InventoryHelper>,
    /// Connector call totals by server.
    pub connectors: Vec<ConnectorUse>,
    /// Connector servers still marked unavailable by Claude.
    pub failed_servers: Vec<FailedServer>,
    /// Skill use totals by skill.
    pub skills: Vec<SkillUse>,
    /// Distinct GitHub and Azure pull requests.
    pub pulls: Vec<PullRequest>,
    /// Files read through tools, excluding paths later shown as written outputs.
    pub files_read: Vec<String>,
    /// Shell command windows used to identify generated files through Git.
    pub command_windows: Vec<CommandWindow>,
    /// Commit commands run by this session.
    pub commits: Vec<SessionCommit>,
    /// Number-only pull-request commands awaiting local remote resolution.
    pub pull_commands: Vec<PullCommand>,
    /// Shell command counts and recent activity.
    pub commands: CommandSummary,
    /// Uncommitted files written during a shell command in this session.
    pub generated_files: Vec<GeneratedFile>,
    /// File reads and edits from tools and shell commands.
    pub files: Vec<FileTouch>,
    /// Artifact pages published or deleted by Claude.
    pub artifacts: Vec<ArtifactEntry>,
}

impl ChatInventory {
    /// Counts the inventory entries for the panel's summary line.
    pub fn totals(&self) -> InventoryTotals {
        InventoryTotals {
            todos: self.plan.len(),
            completed_todos: self
                .plan
                .iter()
                .filter(|step| step.status == "completed")
                .count(),
            helpers: self.helpers.len(),
            connector_calls: self.connectors.iter().map(|entry| entry.calls).sum(),
            skill_uses: self.skills.iter().map(|entry| entry.uses).sum(),
            pull_requests: self.pulls.len(),
            commands: self.commands.count,
            failed_commands: self.commands.failed,
        }
    }
}

/// Incremental state for one session inventory log.
#[derive(Clone, Debug)]
pub struct InventoryParser {
    agent: InventoryAgent,
    plan: Vec<InventoryStep>,
    helpers: BTreeMap<String, String>,
    connectors: BTreeMap<String, usize>,
    failed_connectors: BTreeMap<String, usize>,
    pending_connectors: BTreeMap<String, (String, i64)>,
    connector_details: BTreeMap<String, Vec<ConnectorCall>>,
    failed_servers: Vec<FailedServer>,
    skills: BTreeMap<String, usize>,
    typed_skill: Option<String>,
    skill_marks: SkillMarks,
    pulls: BTreeMap<String, PullRequest>,
    pending_pulls: BTreeMap<String, (String, String)>,
    files_read: BTreeSet<String>,
    activity: crate::activity::ActivityBuilder,
    touches: crate::file_touches::TouchBuilder,
    artifacts: crate::artifacts::ArtifactBuilder,
    agy: crate::inventory_agy::Waiting,
}

impl InventoryParser {
    /// Starts a parser for a Claude or Codex log.
    pub fn new(agent: InventoryAgent) -> Self {
        Self {
            agent,
            plan: Vec::new(),
            helpers: BTreeMap::new(),
            connectors: BTreeMap::new(),
            failed_connectors: BTreeMap::new(),
            pending_connectors: BTreeMap::new(),
            connector_details: BTreeMap::new(),
            failed_servers: Vec::new(),
            skills: BTreeMap::new(),
            typed_skill: None,
            skill_marks: SkillMarks::default(),
            pulls: BTreeMap::new(),
            pending_pulls: BTreeMap::new(),
            files_read: BTreeSet::new(),
            activity: crate::activity::ActivityBuilder::default(),
            touches: Default::default(),
            artifacts: Default::default(),
            agy: Default::default(),
        }
    }

    /// Feeds complete JSON lines into retained parser state.
    pub fn feed(&mut self, text: &str) {
        let agy = self.agent == InventoryAgent::Agy;
        // Antigravity's steps are retold as Claude's records, which the rest of this reads.
        let agent = if agy {
            InventoryAgent::Claude
        } else {
            self.agent
        };
        for line in text.lines() {
            let Ok(mut record) = serde_json::from_str::<Value>(line) else {
                continue;
            };
            if agy {
                let Some(retold) = self.agy.retell(&record) else {
                    continue;
                };
                record = retold;
            }
            let retold = agy.then(|| record.to_string());
            let line = retold.as_deref().unwrap_or(line);
            match agent {
                InventoryAgent::Claude => claude_record(
                    &record,
                    &mut self.plan,
                    &mut self.helpers,
                    &mut self.connectors,
                    &mut self.skills,
                ),
                InventoryAgent::Codex | InventoryAgent::Agy => codex_record(
                    &record,
                    &mut self.plan,
                    &mut self.helpers,
                    &mut self.connectors,
                    &mut self.skills,
                ),
            }
            if agent == InventoryAgent::Claude {
                claude_typed_skill(
                    &record,
                    &mut self.typed_skill,
                    &mut self.skills,
                    &mut self.skill_marks,
                );
            }
            connector_results(
                agent,
                &record,
                &mut self.pending_connectors,
                &mut self.failed_connectors,
                &mut self.connector_details,
                &mut self.failed_servers,
            );
            record_failed_servers(agent, &record, &mut self.failed_servers);
            self.activity.observe(agent, &record);
            collect_reads(
                agent,
                &record,
                &mut self.files_read,
                &mut self.skills,
                &mut self.skill_marks,
            );
            let at_ms = record
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(dawsha_timeline::transcript::parse_time)
                .unwrap_or(0);
            self.touches.observe(agent, &record, at_ms);
            if agent == InventoryAgent::Claude {
                self.artifacts.observe(&record, at_ms);
            }
            let (action, title, failed) = pull_record(agent, &record, &mut self.pending_pulls);
            for url in find_pull_urls(line) {
                touch_pull(&mut self.pulls, url, &action, &title, at_ms, failed);
            }
        }
    }

    /// Returns the current inventory without discarding parser state.
    pub fn snapshot(&self) -> ChatInventory {
        let mut pull_rows = self.pulls.clone().into_values().collect::<Vec<_>>();
        pull_rows.sort_by_key(|pull| std::cmp::Reverse(pull.last_at_ms));
        pull_rows.truncate(50);
        let activity = self.activity.clone().finish();
        ChatInventory {
            log_found: false,
            truncated: false,
            plan: self.plan.clone(),
            helpers: self
                .helpers
                .clone()
                .into_iter()
                .map(|(id, label)| InventoryHelper {
                    id,
                    label,
                    kind: String::new(),
                    model: String::new(),
                    status: "running".to_string(),
                    tokens: 0,
                    activity: String::new(),
                    recent: Vec::new(),
                    result: String::new(),
                    started_at_ms: 0,
                    ended_at_ms: 0,
                })
                .collect(),
            connectors: self
                .connectors
                .clone()
                .into_iter()
                .map(|(name, calls)| ConnectorUse {
                    failed: match self.failed_connectors.get(&name) {
                        Some(value) => *value,
                        None => 0,
                    },
                    recent: self
                        .connector_details
                        .get(&name)
                        .cloned()
                        .unwrap_or_default(),
                    name,
                    calls,
                })
                .collect(),
            failed_servers: self.failed_servers.clone(),
            skills: self
                .skills
                .clone()
                .into_iter()
                .map(|(name, uses)| SkillUse {
                    path: self
                        .skill_marks
                        .paths
                        .get(&name)
                        .cloned()
                        .unwrap_or_default(),
                    typed: self.skill_marks.typed.contains(&name),
                    name,
                    uses,
                })
                .collect(),
            pulls: pull_rows,
            files_read: self.files_read.iter().take(2000).cloned().collect(),
            command_windows: activity.command_windows,
            commits: activity.commits,
            pull_commands: activity.pull_commands,
            commands: activity.commands,
            generated_files: Vec::new(),
            files: self.touches.files(),
            artifacts: self.artifacts.list(),
        }
    }
}

/// Reads an agent log into the inventory sections shown by the In this chat panel.
pub fn parse_inventory(agent: InventoryAgent, text: &str) -> ChatInventory {
    let mut parser = InventoryParser::new(agent);
    parser.feed(text);
    parser.snapshot()
}

fn pull_record(
    agent: InventoryAgent,
    record: &Value,
    pending: &mut BTreeMap<String, (String, String)>,
) -> (String, String, bool) {
    match agent {
        InventoryAgent::Claude => {
            let kind = record
                .get("type")
                .and_then(Value::as_str)
                .map_or("", |value| value);
            if kind == "assistant" {
                let mut outcome = ("seen".to_string(), String::new(), false);
                for part in record
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if part.get("type").and_then(Value::as_str) != Some("tool_use") {
                        continue;
                    }
                    let name = part
                        .get("name")
                        .and_then(Value::as_str)
                        .map_or("", |value| value);
                    let input = part.get("input").map_or(&Value::Null, |value| value);
                    let command = input
                        .get("command")
                        .or_else(|| input.get("cmd"))
                        .and_then(Value::as_str)
                        .map_or("", |value| value);
                    let action = if pull_action(name) == "seen" {
                        shell_pull_action(command)
                    } else {
                        pull_action(name)
                    };
                    if action == "seen" {
                        continue;
                    }
                    let title = if action == "opened" {
                        input
                            .get("title")
                            .and_then(Value::as_str)
                            .map_or_else(|| shell_pull_title(command), |value| value.to_string())
                            .chars()
                            .take(200)
                            .collect()
                    } else {
                        String::new()
                    };
                    let id = part
                        .get("id")
                        .and_then(Value::as_str)
                        .map_or("", |value| value);
                    if !id.is_empty() {
                        pending.insert(id.to_string(), (action.clone(), title.clone()));
                    }
                    outcome = (action, title, false);
                }
                outcome
            } else if kind == "user" {
                for part in record
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if part.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    let id = part
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .map_or("", |value| value);
                    if let Some((action, title)) = pending.remove(id) {
                        let failed = part.get("is_error").and_then(Value::as_bool) == Some(true);
                        return (
                            if failed { "seen" } else { &action }.to_string(),
                            title,
                            failed,
                        );
                    }
                }
                ("seen".to_string(), String::new(), false)
            } else {
                ("seen".to_string(), String::new(), false)
            }
        }
        InventoryAgent::Codex | InventoryAgent::Agy => codex_pull_record(record, pending),
    }
}

fn codex_pull_record(
    record: &Value,
    pending: &mut BTreeMap<String, (String, String)>,
) -> (String, String, bool) {
    let payload = record.get("payload").map_or(&Value::Null, |value| value);
    let kind = payload
        .get("type")
        .and_then(Value::as_str)
        .map_or("", |value| value);
    if kind == "item_completed"
        && payload.pointer("/item/type").and_then(Value::as_str) == Some("CommandExecution")
    {
        let command = payload
            .pointer("/item/command")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        let action = shell_pull_action(command);
        if action != "seen" {
            let title = if action == "opened" {
                shell_pull_title(command)
            } else {
                String::new()
            };
            let failed = payload.pointer("/item/status").and_then(Value::as_str) == Some("failed")
                || payload
                    .pointer("/item/exit_code")
                    .and_then(Value::as_i64)
                    .is_some_and(|code| code != 0);
            return (
                if failed { "seen" } else { &action }.to_string(),
                title,
                failed,
            );
        }
    }
    if kind == "function_call" {
        let name = payload
            .get("name")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        let action = pull_action(name);
        let input = parse_call_arguments(payload.get("arguments"));
        let title = if action == "opened" {
            input
                .get("title")
                .and_then(Value::as_str)
                .map_or("", |value| value)
                .chars()
                .take(200)
                .collect()
        } else {
            String::new()
        };
        let id = payload
            .get("call_id")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        if !id.is_empty() && action != "seen" {
            pending.insert(id.to_string(), (action.clone(), title.clone()));
        }
        return (action, title, false);
    }
    if kind == "function_call_output" {
        let id = payload
            .get("call_id")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        if let Some((action, title)) = pending.remove(id) {
            let failed = payload.get("is_error").and_then(Value::as_bool) == Some(true);
            return (
                if failed { "seen" } else { &action }.to_string(),
                title,
                failed,
            );
        }
    }
    if kind == "item_completed" {
        let item = payload.get("item").map_or(&Value::Null, |value| value);
        if item.get("type").and_then(Value::as_str) != Some("McpToolCall") {
            return ("seen".to_string(), String::new(), false);
        }
        let server = item
            .get("server")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        let tool = item
            .get("tool")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        let action = pull_action(&format!("{server}__{tool}"));
        let arguments = item.get("arguments").map_or(&Value::Null, |value| value);
        let title = if action == "opened" {
            arguments
                .get("title")
                .and_then(Value::as_str)
                .map_or("", |value| value)
                .chars()
                .take(200)
                .collect()
        } else {
            String::new()
        };
        let result = item.get("result").map_or(&Value::Null, |value| value);
        let failed = item.get("status").and_then(Value::as_str) == Some("failed")
            || result.get("isError").and_then(Value::as_bool) == Some(true);
        return (action, title, failed);
    }
    ("seen".to_string(), String::new(), false)
}

fn parse_call_arguments(value: Option<&Value>) -> Value {
    match value {
        Some(Value::Object(_)) => value.map_or(Value::Null, Clone::clone),
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn pull_action(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    if !name.contains("pull") && !name.contains("_pr") && !name.contains("pr_") {
        return "seen".to_string();
    }
    if name.contains("create") {
        "opened".to_string()
    } else if name.contains("merge") || name.contains("complete") {
        "merged".to_string()
    } else if name.contains("close") || name.contains("abandon") {
        "closed".to_string()
    } else {
        "seen".to_string()
    }
}

fn shell_pull_action(command: &str) -> String {
    let command = command.to_ascii_lowercase();
    if command.contains("gh pr create") || command.contains("az repos pr create") {
        "opened".to_string()
    } else if command.contains("gh pr merge") || command.contains("az repos pr update") {
        "merged".to_string()
    } else if command.contains("gh pr close") {
        "closed".to_string()
    } else {
        "seen".to_string()
    }
}

fn shell_pull_title(command: &str) -> String {
    let Some((_, rest)) = command
        .split_once("--title")
        .or_else(|| command.split_once("-t"))
    else {
        return String::new();
    };
    let rest = rest.trim_start();
    let Some(first) = rest.chars().next() else {
        return String::new();
    };
    let value = if first == '\'' || first == '"' {
        rest.strip_prefix(first).map_or_else(String::new, |value| {
            value
                .chars()
                .take_while(|character| *character != first)
                .collect()
        })
    } else {
        rest.split_whitespace()
            .next()
            .map_or_else(String::new, str::to_string)
    };
    value.chars().take(200).collect()
}

fn touch_pull(
    pulls: &mut BTreeMap<String, PullRequest>,
    url: String,
    action: &str,
    title: &str,
    at_ms: i64,
    failed: bool,
) {
    let key = url.to_ascii_lowercase();
    if !pulls.contains_key(&key) && pulls.len() >= 50 {
        return;
    }
    let previous = pulls.get(&key);
    let old_state = previous.map_or("", |entry| entry.state.as_str());
    let state = if failed {
        if old_state.is_empty() {
            "seen"
        } else {
            old_state
        }
    } else if action == "merged" {
        "merged"
    } else if action == "closed" {
        if old_state == "merged" {
            "merged"
        } else {
            "closed"
        }
    } else if action == "opened" {
        if old_state == "merged" || old_state == "closed" {
            old_state
        } else {
            "opened"
        }
    } else if old_state.is_empty() {
        "seen"
    } else {
        old_state
    };
    let saved_title = if title.is_empty() {
        previous.map_or("", |entry| entry.title.as_str())
    } else {
        title
    };
    let last_at_ms = previous.map_or(at_ms, |entry| entry.last_at_ms.max(at_ms));
    pulls.insert(
        key,
        PullRequest {
            url,
            title: saved_title.to_string(),
            state: state.to_string(),
            last_at_ms,
        },
    );
}

/// What is known about a skill besides how often it ran.
#[derive(Debug, Clone, Default)]
struct SkillMarks {
    paths: BTreeMap<String, String>,
    typed: BTreeSet<String>,
}

fn skill_file(folder: &str) -> String {
    let folder = folder.trim_end_matches(['/', '\\']);
    let separator = if folder.contains('\\') { '\\' } else { '/' };
    format!("{folder}{separator}SKILL.md")
        .chars()
        .take(512)
        .collect()
}

fn claude_typed_skill(
    record: &Value,
    typed: &mut Option<String>,
    skills: &mut BTreeMap<String, usize>,
    marks: &mut SkillMarks,
) {
    let kind = record
        .get("type")
        .and_then(Value::as_str)
        .map_or("", |value| value);
    if kind == "assistant" {
        *typed = None;
        return;
    }
    if kind != "user" {
        return;
    }
    let is_meta = record.get("isMeta").and_then(Value::as_bool) == Some(true);
    let text = record
        .pointer("/message/content")
        .and_then(Value::as_str)
        .or_else(|| {
            record
                .pointer("/message/content/0/text")
                .and_then(Value::as_str)
        })
        .map_or("", |value| value);
    if !is_meta {
        *typed = command_name(text);
        return;
    }
    let Some(folder) = text
        .split_once("Base directory for this skill:")
        .map(|(_, rest)| rest.lines().next().map_or("", |line| line).trim())
        .filter(|folder| !folder.is_empty())
    else {
        return;
    };
    if record
        .get("sourceToolUseID")
        .and_then(Value::as_str)
        .is_some_and(|source| !source.is_empty())
    {
        *typed = None;
        let last = folder
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or_default();
        let ran = skills
            .keys()
            .find(|name| name.rsplit(':').next() == Some(last));
        if let Some(name) = ran {
            marks.paths.insert(name.clone(), skill_file(folder));
        }
        return;
    }
    let folder_name = folder
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .map_or("", |value| value);
    let command = typed.take();
    let by_command = command.is_some();
    let name = command.unwrap_or_else(|| folder_name.to_string());
    if !name.is_empty() {
        marks.paths.insert(name.clone(), skill_file(folder));
        if by_command {
            marks.typed.insert(name.clone());
        }
        add_count(skills, name);
    }
}

fn command_name(text: &str) -> Option<String> {
    let command = text
        .split_once("<command-name>")?
        .1
        .split_once("</command-name>")?
        .0
        .trim()
        .trim_start_matches('/');
    (!command.is_empty() && command.len() <= 160).then(|| command.to_string())
}

fn connector_results(
    agent: InventoryAgent,
    record: &Value,
    pending: &mut BTreeMap<String, (String, i64)>,
    failed: &mut BTreeMap<String, usize>,
    details: &mut BTreeMap<String, Vec<ConnectorCall>>,
    failed_servers: &mut Vec<FailedServer>,
) {
    match agent {
        InventoryAgent::Claude | InventoryAgent::Agy => {
            if record.get("type").and_then(Value::as_str) == Some("assistant") {
                for part in record
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if part.get("type").and_then(Value::as_str) != Some("tool_use") {
                        continue;
                    }
                    let id = part
                        .get("id")
                        .and_then(Value::as_str)
                        .map_or("", |value| value);
                    let name = part
                        .get("name")
                        .and_then(Value::as_str)
                        .map_or("", |value| value);
                    if id.is_empty() {
                        continue;
                    }
                    if let Some(server) = connector_server(name, None) {
                        let call = make_connector_call(
                            id,
                            name,
                            part.get("input"),
                            record,
                            record.get("isSidechain").and_then(Value::as_bool) == Some(true),
                        );
                        pending.insert(id.to_string(), (server.clone(), call.at_ms));
                        add_connector_detail(details, server, call);
                    }
                }
            } else if record.get("type").and_then(Value::as_str) == Some("user") {
                for part in record
                    .pointer("/message/content")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    if part.get("type").and_then(Value::as_str) != Some("tool_result") {
                        continue;
                    }
                    let id = part
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .map_or("", |value| value);
                    if let Some((server, call_at)) = pending.remove(id) {
                        if part.get("is_error").and_then(Value::as_bool) == Some(true) {
                            increment(failed, server);
                            if let Some(call) =
                                details.values_mut().flatten().find(|call| call.id == id)
                            {
                                call.failed = true;
                            }
                        } else {
                            failed_servers.retain(|item| {
                                !item.name.eq_ignore_ascii_case(&server) || call_at <= item.at_ms
                            });
                        }
                    }
                }
            }
        }
        InventoryAgent::Codex => {
            if record.pointer("/payload/type").and_then(Value::as_str) != Some("function_call") {
                return;
            }
            let payload = record.get("payload").map_or(&Value::Null, |value| value);
            let name = payload
                .get("name")
                .and_then(Value::as_str)
                .map_or("", |value| value);
            let namespace = payload.get("namespace").and_then(Value::as_str);
            let Some(server) = connector_server(name, namespace) else {
                return;
            };
            let id = payload
                .get("call_id")
                .and_then(Value::as_str)
                .map_or("", |value| value);
            if !id.is_empty() {
                let call = make_connector_call(id, name, payload.get("arguments"), record, false);
                pending.insert(id.to_string(), (server.clone(), call.at_ms));
                add_connector_detail(details, server, call);
            } else {
                add_connector_detail(
                    details,
                    server,
                    make_connector_call(id, name, payload.get("arguments"), record, false),
                );
            }
        }
    }
}

fn record_failed_servers(agent: InventoryAgent, record: &Value, current: &mut Vec<FailedServer>) {
    if agent != InventoryAgent::Claude
        || record.pointer("/attachment/type").and_then(Value::as_str)
            != Some("deferred_tools_delta")
    {
        return;
    }
    let at_ms = record
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(dawsha_timeline::transcript::parse_time)
        .unwrap_or(0);
    let servers = record
        .pointer("/attachment/failedMcpServers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|server| {
            let name = server.get("name").and_then(Value::as_str)?;
            if name.trim().is_empty() {
                return None;
            }
            let error = server
                .get("error")
                .and_then(Value::as_str)
                .map_or("", |value| value);
            Some(FailedServer {
                name: clean_label(name),
                error: clean_label(error),
                at_ms,
            })
        })
        .collect();
    *current = servers;
}

#[allow(clippy::manual_unwrap_or, clippy::manual_unwrap_or_default)]
fn make_connector_call(
    id: &str,
    name: &str,
    input: Option<&Value>,
    record: &Value,
    by_helper: bool,
) -> ConnectorCall {
    let summary = match input.and_then(connector_summary) {
        Some(value) => value,
        None => String::new(),
    };
    let at_ms = match record
        .get("timestamp")
        .and_then(Value::as_str)
        .and_then(dawsha_timeline::transcript::parse_time)
    {
        Some(value) => value,
        None => 0,
    };
    let tool = name
        .split("__")
        .last()
        .map_or(name, |value| value)
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    ConnectorCall {
        id: id.to_string(),
        tool: tool.chars().take(80).collect(),
        summary,
        at_ms,
        failed: false,
        by_helper,
    }
}

fn connector_summary(input: &Value) -> Option<String> {
    let object = input.as_object()?;
    // Free-form search and prompt text stays out of the inventory and Debug output.
    for key in [
        "file_path",
        "path",
        "name",
        "title",
        "threadId",
        "messageId",
        "id",
        "repo",
    ] {
        if let Some(value) = object
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
        {
            let trimmed = value.trim();
            let shown = trimmed
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next()
                .map_or(trimmed, |part| part);
            return Some(shown.chars().take(80).collect());
        }
    }
    None
}

fn add_connector_detail(
    details: &mut BTreeMap<String, Vec<ConnectorCall>>,
    server: String,
    call: ConnectorCall,
) {
    let calls = details.entry(server).or_default();
    calls.push(call);
    if calls.len() > 20 {
        calls.remove(0);
    }
}

fn increment(counts: &mut BTreeMap<String, usize>, key: String) {
    let count = counts.entry(key).or_default();
    *count = count.saturating_add(1);
}

fn collect_reads(
    agent: InventoryAgent,
    record: &Value,
    files: &mut BTreeSet<String>,
    skills: &mut BTreeMap<String, usize>,
    marks: &mut SkillMarks,
) {
    let calls = match agent {
        InventoryAgent::Claude | InventoryAgent::Agy => record
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|part| part.get("type").and_then(Value::as_str) == Some("tool_use"))
            .filter_map(|part| {
                Some((
                    part.get("name")?.as_str()?,
                    part.get("input").map_or(&Value::Null, |value| value),
                ))
            })
            .collect::<Vec<_>>(),
        InventoryAgent::Codex => {
            if record.pointer("/type").and_then(Value::as_str) != Some("response_item")
                || record.pointer("/payload/type").and_then(Value::as_str) != Some("function_call")
            {
                return;
            }
            let Some(name) = record.pointer("/payload/name").and_then(Value::as_str) else {
                return;
            };
            vec![(
                name,
                record
                    .pointer("/payload/arguments")
                    .map_or(&Value::Null, |value| value),
            )]
        }
    };
    for (name, input) in calls {
        if let Some(dawsha_timeline::tool::Tool::Read { paths }) =
            dawsha_timeline::tool::classify_tool(name, input)
        {
            for path in paths {
                if let Some(skill) = skill_from_path(&path) {
                    marks
                        .paths
                        .insert(skill.clone(), path.chars().take(512).collect());
                    add_count(skills, skill);
                    continue;
                }
                let path: String = path.chars().take(512).collect();
                if !path.is_empty() {
                    files.insert(path);
                }
            }
        }
    }
}

fn skill_from_path(path: &str) -> Option<String> {
    let mut parts = path.trim_end_matches(['/', '\\']).split(['/', '\\']).rev();
    let file = parts.next()?;
    if !file.eq_ignore_ascii_case("SKILL.md") {
        return None;
    }
    let name = parts.next()?.trim();
    if name.is_empty() || name.len() > 160 {
        return None;
    }
    Some(name.to_string())
}

fn claude_record(
    record: &Value,
    plan: &mut Vec<InventoryStep>,
    helpers: &mut BTreeMap<String, String>,
    connectors: &mut BTreeMap<String, usize>,
    skills: &mut BTreeMap<String, usize>,
) {
    let Some(content) = record.pointer("/message/content").and_then(Value::as_array) else {
        return;
    };
    for part in content {
        if part.get("type").and_then(Value::as_str) != Some("tool_use") {
            continue;
        }
        let name = part
            .get("name")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        let input = part.get("input").map_or(&Value::Null, |value| value);
        add_connector(name, None, connectors);
        if name.eq_ignore_ascii_case("todowrite") {
            if let Some(steps) = input.get("todos").and_then(Value::as_array) {
                *plan = parse_steps(steps);
            }
        } else if name.eq_ignore_ascii_case("task") {
            let id = part
                .get("id")
                .and_then(Value::as_str)
                .map_or("", |value| value);
            if !id.is_empty() {
                let label = input
                    .get("name")
                    .or_else(|| input.get("agent_type"))
                    .and_then(Value::as_str)
                    .filter(|label| !label.trim().is_empty())
                    .map_or("Claude helper", |value| value);
                helpers.insert(id.to_string(), clean_label(label));
            }
        } else if name.eq_ignore_ascii_case("skill") {
            if let Some(skill) = input.get("skill").and_then(Value::as_str) {
                add_count(skills, skill_name(skill));
            }
        }
    }
}

fn codex_record(
    record: &Value,
    plan: &mut Vec<InventoryStep>,
    helpers: &mut BTreeMap<String, String>,
    connectors: &mut BTreeMap<String, usize>,
    skills: &mut BTreeMap<String, usize>,
) {
    let Some(payload) = record.get("payload") else {
        return;
    };
    let kind = payload
        .get("type")
        .and_then(Value::as_str)
        .map_or("", |value| value);
    if kind == "function_call" {
        let name = payload
            .get("name")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        let namespace = payload
            .get("namespace")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        add_connector(name, Some(namespace), connectors);
        let args = parse_call_arguments(payload.get("arguments"));
        if let Some(steps) = codex_plan(record) {
            *plan = steps;
        }
        if name.eq_ignore_ascii_case("skill") {
            if let Some(skill) = args.get("name").and_then(Value::as_str) {
                add_count(skills, skill_name(skill));
            }
        }
    }
    if kind == "thread.started" {
        let id = payload
            .get("thread_id")
            .and_then(Value::as_str)
            .map_or("", |value| value);
        if !id.is_empty() {
            let label = payload
                .get("task_name")
                .or_else(|| payload.get("agent_type"))
                .and_then(Value::as_str)
                .filter(|label| !label.trim().is_empty())
                .map_or("Codex helper", |value| value);
            helpers.insert(id.to_string(), clean_label(label));
        }
    }
    if record.get("type").and_then(Value::as_str) == Some("event_msg") {
        codex_helper_event(payload, helpers);
    }
}

fn codex_helper_event(payload: &Value, helpers: &mut BTreeMap<String, String>) {
    let kind = payload
        .get("type")
        .and_then(Value::as_str)
        .map_or("", |value| value);
    let (id, label) = match kind {
        "collab_agent_spawn_end" => (
            payload
                .get("new_thread_id")
                .and_then(Value::as_str)
                .map_or("", |value| value),
            payload
                .get("new_agent_nickname")
                .or_else(|| payload.get("new_agent_role"))
                .and_then(Value::as_str)
                .map_or("Codex helper", |value| value),
        ),
        "sub_agent_activity" => (
            payload
                .get("agent_thread_id")
                .and_then(Value::as_str)
                .map_or("", |value| value),
            payload
                .get("agent_path")
                .and_then(Value::as_str)
                .map_or("Codex helper", |value| value),
        ),
        "item_completed" => {
            let item = payload.get("item").map_or(&Value::Null, |value| value);
            if item.get("type").and_then(Value::as_str) != Some("SubAgentActivity") {
                return;
            }
            (
                item.get("agent_thread_id")
                    .and_then(Value::as_str)
                    .map_or("", |value| value),
                item.get("agent_path")
                    .and_then(Value::as_str)
                    .map_or("Codex helper", |value| value),
            )
        }
        _ => return,
    };
    if !id.is_empty() {
        helpers.insert(id.to_string(), clean_label(label));
    }
}

/// The to-do list a Codex record sets, when it is a call to one of its plan tools.
pub fn codex_plan(record: &Value) -> Option<Vec<InventoryStep>> {
    let payload = record.get("payload")?;
    let name = payload.get("name").and_then(Value::as_str)?;
    let sets = name.eq_ignore_ascii_case("update_plan") || name.eq_ignore_ascii_case("todowrite");
    if !sets || payload.get("type").and_then(Value::as_str) != Some("function_call") {
        return None;
    }
    let args = parse_call_arguments(payload.get("arguments"));
    let steps = args.get("plan").or_else(|| args.get("todos"))?.as_array()?;
    Some(parse_steps(steps))
}

fn parse_steps(values: &[Value]) -> Vec<InventoryStep> {
    values
        .iter()
        .filter_map(|step| {
            let label = step
                .get("content")
                .or_else(|| step.get("step"))
                .or_else(|| step.get("description"))
                .and_then(Value::as_str)?
                .trim();
            if label.is_empty() {
                return None;
            }
            let status = step
                .get("status")
                .and_then(Value::as_str)
                .map_or("pending", |value| value)
                .to_ascii_lowercase();
            let active = step
                .get("activeForm")
                .and_then(Value::as_str)
                .map(clean_label)
                .filter(|active| !active.is_empty());
            Some(InventoryStep {
                label: clean_label(label),
                active,
                status: if status == "completed" || status == "in_progress" {
                    status
                } else {
                    "pending".to_string()
                },
            })
        })
        .collect()
}

fn add_connector(name: &str, namespace: Option<&str>, connectors: &mut BTreeMap<String, usize>) {
    if let Some(server) = connector_server(name, namespace) {
        add_count(connectors, server);
    }
}

fn connector_server(name: &str, namespace: Option<&str>) -> Option<String> {
    let source = if namespace.is_some_and(|value| value.starts_with("mcp")) {
        namespace.map_or("", |value| value)
    } else {
        name
    };
    let server = source
        .strip_prefix("mcp__")
        .and_then(|rest| rest.split("__").next())
        .or_else(|| {
            source
                .strip_prefix("mcp.")
                .and_then(|rest| rest.split('.').next())
        })?;
    (!server.is_empty()).then(|| server.to_ascii_lowercase())
}

fn add_count(counts: &mut BTreeMap<String, usize>, name: String) {
    if !name.is_empty() && name.len() <= 160 {
        let count = counts.entry(name).or_default();
        *count = count.saturating_add(1);
    }
}

fn skill_name(value: &str) -> String {
    value
        .trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .map_or("", |value| value)
        .trim_end_matches("SKILL.md")
        .trim_end_matches(['/', '\\'])
        .to_string()
}

pub(crate) fn clean_label(value: &str) -> String {
    value
        .chars()
        .take(160)
        .collect::<String>()
        .trim()
        .to_string()
}

fn find_pull_urls(line: &str) -> Vec<String> {
    let mut result = Vec::new();
    for prefix in ["https://github.com/", "https://dev.azure.com/"] {
        let mut start = 0;
        while let Some(found) = line.get(start..).and_then(|rest| rest.find(prefix)) {
            let url_start = start + found;
            let tail = line.get(url_start..).map_or("", |value| value);
            let end = tail
                .char_indices()
                .find(|(_, ch)| {
                    ch.is_whitespace() || matches!(ch, '"' | '\'' | '<' | '>' | ')' | ',')
                })
                .map(|(index, _)| index)
                .unwrap_or(tail.len());
            let url = tail
                .get(..end)
                .map_or("", |value| value)
                .trim_end_matches(['.', ';']);
            let is_pull = if prefix.contains("github") {
                url.contains("/pull/")
            } else {
                url.contains("/pullrequest/")
            };
            if is_pull && !url.is_empty() && !result.iter().any(|known| known == url) {
                result.push(url.to_string());
            }
            start = url_start.saturating_add(prefix.len());
            if start >= line.len() {
                break;
            }
        }
    }
    result
}
