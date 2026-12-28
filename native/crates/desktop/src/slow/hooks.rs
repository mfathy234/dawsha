//! How long hooks and replies took, as Claude's own logs record it. A log is read from where it stopped, and only the
//! records that carry a duration are parsed.

use dawsha_timeline::log_tail::read_lines;
use dawsha_timeline::transcript::parse_time;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const PIECE: u64 = 4 * 1024 * 1024;
const LINE_MAX: u64 = 32 * 1024 * 1024;
const HOUR_MS: i64 = 3_600_000;

/// One hook as the log names it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hook {
    /// "PostToolUse", "Stop" and the like.
    pub event: String,
    /// The tool it ran for; empty when the event has none.
    pub tool: String,
    /// The command as settings hold it. Never shown.
    pub command: String,
}

/// What happened in one hour of one log.
#[derive(Debug, Clone, Default)]
struct Hour {
    /// Runs and their total time of each hook.
    hooks: HashMap<Hook, (u64, u64)>,
    /// Time the agent stood still for hooks; hooks of one call run side by side.
    waited_ms: u64,
    /// Time the agent worked on replies.
    worked_ms: u64,
}

#[derive(Debug, Default)]
struct File {
    project: String,
    offset: u64,
    hours: HashMap<i64, Hour>,
    /// The call whose hooks were read last, and its longest.
    call: (String, u64),
}

/// What has been read so far.
#[derive(Debug, Default)]
pub struct Logs {
    files: HashMap<PathBuf, File>,
}

/// One log to read.
#[derive(Debug, Clone)]
pub struct Log {
    pub path: PathBuf,
    pub project: String,
    pub size: u64,
}

/// What hooks and replies took since a time.
#[derive(Debug, Clone, Default)]
pub struct Totals {
    /// (project, hook) with its runs and total time.
    pub hooks: HashMap<(String, Hook), (u64, u64)>,
    pub waited_ms: u64,
    pub worked_ms: u64,
}

impl Logs {
    /// Reads what each listed log gained and drops the logs no longer listed. Returns how many were read.
    pub fn read(&mut self, logs: &[Log], since: i64) -> usize {
        self.files
            .retain(|path, _| logs.iter().any(|log| &log.path == path));
        let mut read = 0;
        for log in logs {
            let file = self.files.entry(log.path.clone()).or_default();
            file.project.clone_from(&log.project);
            if log.size == file.offset {
                continue;
            }
            // A shorter log was written again.
            if log.size < file.offset {
                *file = File {
                    project: log.project.clone(),
                    ..File::default()
                };
            }
            read += 1;
            follow(file, &log.path, log.size, since);
        }
        read
    }

    /// The sum of everything read that happened at or after `since`.
    pub fn since(&self, since: i64) -> Totals {
        let first = since.div_euclid(HOUR_MS);
        let mut totals = Totals::default();
        for file in self.files.values() {
            for (hour, held) in &file.hours {
                if *hour < first {
                    continue;
                }
                totals.waited_ms += held.waited_ms;
                totals.worked_ms += held.worked_ms;
                for (hook, (runs, ms)) in &held.hooks {
                    let sum = totals
                        .hooks
                        .entry((file.project.clone(), hook.clone()))
                        .or_default();
                    sum.0 += runs;
                    sum.1 += ms;
                }
            }
        }
        totals
    }
}

fn follow(file: &mut File, path: &Path, size: u64, since: i64) {
    let mut length = PIECE;
    while file.offset < size {
        let end = size.min(file.offset.saturating_add(length));
        let Ok(read) = read_lines(path, file.offset, end) else {
            return;
        };
        if read.used == 0 {
            if end >= size {
                return;
            }
            if length >= LINE_MAX {
                file.offset = end;
            }
            length = (length * 2).min(LINE_MAX);
            continue;
        }
        for line in read.text.lines().filter(|line| timed(line)) {
            if let Ok(record) = serde_json::from_str::<Value>(line) {
                take(file, &record, since);
            }
        }
        file.offset += read.used;
        length = PIECE;
    }
}

fn timed(line: &str) -> bool {
    [
        "\"hook_success\"",
        "\"hook_non_blocking_error\"",
        "\"stop_hook_summary\"",
        "\"turn_duration\"",
    ]
    .iter()
    .any(|mark| line.contains(mark))
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn take(file: &mut File, record: &Value, since: i64) {
    let Some(at) = parse_time(text(record, "timestamp")).filter(|at| *at >= since) else {
        return;
    };
    let hour = file.hours.entry(at.div_euclid(HOUR_MS)).or_default();
    match (text(record, "type"), text(record, "subtype")) {
        ("system", "turn_duration") => {
            hour.worked_ms += record["durationMs"].as_u64().unwrap_or(0);
        }
        // The end-of-reply hooks are summed up here and also attached one by one; only this is counted.
        ("system", "stop_hook_summary") => {
            let mut longest = 0;
            for info in record["hookInfos"].as_array().into_iter().flatten() {
                let ms = info["durationMs"].as_u64().unwrap_or(0);
                let command = text(info, "command");
                if command.is_empty() {
                    continue;
                }
                longest = longest.max(ms);
                count(hour, "Stop", "", command, ms);
            }
            hour.waited_ms += longest;
        }
        ("attachment", _) => {
            let attached = &record["attachment"];
            let kind = text(attached, "type");
            let event = text(attached, "hookEvent");
            let command = text(attached, "command");
            let ran = matches!(kind, "hook_success" | "hook_non_blocking_error");
            if !ran || command.is_empty() || matches!(event, "Stop" | "SubagentStop") {
                return;
            }
            let ms = attached["durationMs"].as_u64().unwrap_or(0);
            let name = text(attached, "hookName");
            let tool = name.split_once(':').map_or("", |(_, tool)| tool);
            count(hour, event, tool, command, ms);
            let call = format!("{}{name}", text(attached, "toolUseID"));
            if file.call.0 == call {
                hour.waited_ms += ms.saturating_sub(file.call.1);
                file.call.1 = file.call.1.max(ms);
            } else {
                hour.waited_ms += ms;
                file.call = (call, ms);
            }
        }
        _ => {}
    }
}

fn count(hour: &mut Hour, event: &str, tool: &str, command: &str, ms: u64) {
    let hook = Hook {
        event: event.into(),
        tool: tool.into(),
        command: command.into(),
    };
    let sum = hour.hooks.entry(hook).or_default();
    sum.0 += 1;
    sum.1 += ms;
}

/// The number of a hook the agent's log names only as "command hook 11".
pub fn numbered(command: &str) -> Option<u32> {
    command.strip_prefix("command hook ")?.trim().parse().ok()
}

/// The name of the script a command runs, else of its program; nothing else of the command.
pub fn script_name(command: &str) -> String {
    const SCRIPTS: [&str; 10] = [
        ".js", ".mjs", ".cjs", ".ts", ".py", ".ps1", ".sh", ".cmd", ".bat", ".exe",
    ];
    let words: Vec<&str> = command
        .split_whitespace()
        .map(|word| word.trim_matches(['"', '\'', ';', '(', ')']))
        .filter(|word| !word.is_empty() && !word.contains('=') && !word.starts_with('-'))
        .collect();
    let file = |word: &str| word.rsplit(['/', '\\']).next().unwrap_or(word).to_string();
    words
        .iter()
        .map(|word| file(word))
        .find(|name| {
            let lower = name.to_ascii_lowercase();
            SCRIPTS.iter().any(|end| lower.ends_with(end))
                && ![
                    "node.exe",
                    "python.exe",
                    "bash.exe",
                    "pwsh.exe",
                    "cmd.exe",
                    "powershell.exe",
                ]
                .contains(&lower.as_str())
        })
        .or_else(|| words.first().map(|word| file(word)))
        .map_or_else(
            || "a command".into(),
            |name| {
                crate::ask_mask::mask_secrets(&name)
                    .chars()
                    .take(40)
                    .collect()
            },
        )
}

/// When a hook runs, in words.
pub fn when_words(event: &str, tool: &str) -> String {
    let edit = ["Edit", "Write", "MultiEdit"].contains(&tool);
    match event {
        "PostToolUse" if edit => "after every edit".into(),
        "PostToolUse" if !tool.is_empty() => format!("after {tool}"),
        "PreToolUse" if edit => "before every edit".into(),
        "PreToolUse" if !tool.is_empty() => format!("before {tool}"),
        "Stop" => "at the end".into(),
        "SessionStart" => "at start".into(),
        "UserPromptSubmit" => "on each message".into(),
        other => format!("on {other}"),
    }
}
