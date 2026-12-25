//! Folds a session's file tools and shell commands into one row per file it read, edited or created.

use crate::inventory::{FileTouch, InventoryAgent};
use crate::shell_touches::{shell_touches, TouchKind};
use dawsha_timeline::tool::{classify_tool, command_text, patch_body, Tool};
use dawsha_timeline::transcript::codex_tool;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const FILES_MAX: usize = 2000;
const CREATE_TOOLS: &[&str] = &["write", "create_file", "write_file"];
const SEARCH_TOOLS: &[&str] = &[
    "glob",
    "grep",
    "ls",
    "list_directory",
    "search_file_content",
    "grep_search",
];

#[derive(Clone, Debug, Default)]
pub(crate) struct TouchBuilder {
    files: BTreeMap<String, FileTouch>,
    pending_writes: BTreeMap<String, String>,
    /// What each running file tool added, taken back when it fails.
    pending_touches: BTreeMap<String, Vec<Touched>>,
    cwd: String,
    /// The log has finished items, which then are the record of commands and file changes.
    items: bool,
}

#[derive(Clone, Debug)]
struct Touched {
    key: String,
    kind: TouchKind,
    lines: (u64, u64),
}

/// One key for every way a path is written: Windows paths ignore case.
pub(crate) fn path_key(path: &str) -> String {
    let key = file_key(path);
    if key.get(1..2) == Some(":") {
        key.to_lowercase()
    } else {
        key
    }
}

struct Call<'a> {
    at_ms: i64,
    by_helper: bool,
    name: &'a str,
}

/// Forward slashes and an upper-case drive, so one file has one key.
fn file_key(path: &str) -> String {
    let path = path.replace('\\', "/");
    match (path.get(..1), path.get(1..2)) {
        (Some(drive), Some(":")) => format!(
            "{}{}",
            drive.to_ascii_uppercase(),
            path.get(1..).unwrap_or_default()
        ),
        _ => path,
    }
}

fn session_id(part: &str) -> bool {
    part.len() == 36 && part.chars().all(|ch| ch.is_ascii_hexdigit() || ch == '-')
}

/// Copies of big tool results, session folders and background-task output are not files anyone gave the session.
fn spill(key: &str) -> bool {
    let parts = key.split('/').collect::<Vec<_>>();
    let folders = parts
        .get(..parts.len().saturating_sub(1))
        .unwrap_or_default();
    folders
        .iter()
        .any(|part| part.eq_ignore_ascii_case("tool-results"))
        || folders
            .windows(4)
            .any(|four| four[0] == ".claude" && four[1] == "projects" && session_id(four[3]))
        || folders
            .windows(2)
            .any(|two| session_id(two[0]) && two[1] == "tasks")
}

impl TouchBuilder {
    pub fn files(&self) -> Vec<FileTouch> {
        self.files.values().cloned().collect()
    }

    pub fn observe(&mut self, agent: InventoryAgent, record: &Value, at_ms: i64) {
        if let Some(cwd) = record
            .get("cwd")
            .or_else(|| record.pointer("/payload/cwd"))
            .and_then(Value::as_str)
        {
            self.cwd = cwd.to_string();
        }
        match agent {
            InventoryAgent::Claude | InventoryAgent::Agy => self.claude(record, at_ms),
            InventoryAgent::Codex => self.codex(record, at_ms),
        }
    }

    fn claude(&mut self, record: &Value, at_ms: i64) {
        let by_helper = record.get("isSidechain").and_then(Value::as_bool) == Some(true);
        let parts = record
            .pointer("/message/content")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        for part in parts {
            match part.get("type").and_then(Value::as_str) {
                Some("tool_use") => {
                    let call = Call {
                        at_ms,
                        by_helper,
                        name: part.get("name").and_then(Value::as_str).unwrap_or_default(),
                    };
                    let id = part.get("id").and_then(Value::as_str).unwrap_or_default();
                    let input = part.get("input").unwrap_or(&Value::Null);
                    self.tool(&call, id, input);
                }
                Some("tool_result") => {
                    let id = part
                        .get("tool_use_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let failed = part.get("is_error").and_then(Value::as_bool) == Some(true);
                    self.settle(id, failed);
                    let Some(path) = self.pending_writes.remove(id) else {
                        continue;
                    };
                    // Write replaces a file whole; only its result says the file was new.
                    let created = record
                        .pointer("/toolUseResult/type")
                        .and_then(Value::as_str)
                        == Some("create")
                        && !failed;
                    if let Some(file) = self.files.get_mut(&path_key(&path)) {
                        file.created |= created;
                    }
                }
                _ => {}
            }
        }
    }

    fn codex(&mut self, record: &Value, at_ms: i64) {
        let Some(payload) = record.get("payload") else {
            return;
        };
        if payload.get("type").and_then(Value::as_str) == Some("item_completed") {
            self.item(payload.get("item").unwrap_or(&Value::Null), at_ms);
            return;
        }
        let kind = payload
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let id = payload
            .get("call_id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if kind.ends_with("_output") {
            let raw = payload.get("output").unwrap_or(&Value::Null);
            self.settle(id, dawsha_timeline::outcome::codex_output(raw).failed);
            return;
        }
        if self.items {
            return;
        }
        if let Some(tool) = codex_tool(payload) {
            let call = Call {
                at_ms,
                by_helper: false,
                name: &tool.name,
            };
            self.tool(&call, id, &tool.input);
        }
    }

    fn item(&mut self, item: &Value, at_ms: i64) {
        match item.get("type").and_then(Value::as_str) {
            Some("CommandExecution") => {
                self.items = true;
                let command = command_text(item);
                let lower = command.to_ascii_lowercase();
                let powershell = lower.contains("get-content") || lower.contains("set-content");
                let cwd = item
                    .get("cwd")
                    .and_then(Value::as_str)
                    .unwrap_or(&self.cwd)
                    .to_string();
                self.shell(&command, powershell, &cwd, at_ms, false);
            }
            Some("FileChange") if item.get("status").and_then(Value::as_str) != Some("failed") => {
                self.items = true;
                let call = Call {
                    at_ms,
                    by_helper: false,
                    name: "apply_patch",
                };
                let Some(changes) = item.get("changes").and_then(Value::as_object) else {
                    self.tool(&call, "", item);
                    return;
                };
                for (path, change) in changes {
                    let kind = change.get("type").and_then(Value::as_str);
                    if kind == Some("delete") {
                        continue;
                    }
                    let diff = change
                        .get("unified_diff")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let count = |mark: char, header: &str| {
                        diff.lines()
                            .filter(|line| line.starts_with(mark) && !line.starts_with(header))
                            .fold(0u64, |sum, _| sum.saturating_add(1))
                    };
                    let content = change
                        .get("content")
                        .and_then(Value::as_str)
                        .map_or(0, dawsha_timeline::tool::line_count);
                    let added = count('+', "+++");
                    let kind = if kind == Some("add") {
                        TouchKind::Create
                    } else {
                        TouchKind::Edit
                    };
                    self.touch(
                        path,
                        kind,
                        (if added > 0 { added } else { content }, count('-', "---")),
                        &call,
                        false,
                    );
                }
            }
            _ => {}
        }
    }

    fn tool(&mut self, call: &Call<'_>, id: &str, input: &Value) {
        let lower = call.name.to_ascii_lowercase();
        match classify_tool(call.name, input) {
            Some(Tool::Read { paths }) if !SEARCH_TOOLS.contains(&lower.as_str()) => {
                for path in paths {
                    self.file_tool(id, &path, TouchKind::Read, (0, 0), call);
                }
            }
            Some(Tool::Edit { edits }) => {
                let body = patch_body(input);
                let body = if body.is_empty() {
                    command_text(input)
                } else {
                    body
                };
                let added: BTreeSet<String> = body
                    .lines()
                    .filter_map(|line| line.trim().strip_prefix("*** Add File:"))
                    .map(|path| file_key(path.trim()))
                    .collect();
                for edit in edits {
                    let kind = if added.contains(&file_key(&edit.path)) {
                        TouchKind::Create
                    } else {
                        TouchKind::Edit
                    };
                    self.file_tool(id, &edit.path, kind, (edit.added, edit.removed), call);
                    if CREATE_TOOLS.contains(&lower.as_str()) && !id.is_empty() {
                        self.pending_writes.insert(id.to_string(), edit.path);
                    }
                }
            }
            Some(Tool::Command { command }) => {
                let cwd = input
                    .get("workdir")
                    .or_else(|| input.get("cwd"))
                    .and_then(Value::as_str)
                    .unwrap_or(&self.cwd)
                    .to_string();
                self.shell(
                    &command,
                    lower == "powershell",
                    &cwd,
                    call.at_ms,
                    call.by_helper,
                );
            }
            _ => {}
        }
    }

    /// A file tool's touch, remembered until its result says it worked.
    fn file_tool(
        &mut self,
        id: &str,
        path: &str,
        kind: TouchKind,
        lines: (u64, u64),
        call: &Call<'_>,
    ) {
        if !self.touch(path, kind, lines, call, false) || id.is_empty() {
            return;
        }
        let key = path_key(path);
        let touched = Touched { key, kind, lines };
        self.pending_touches
            .entry(id.to_string())
            .or_default()
            .push(touched);
    }

    /// A refused or failed tool read and changed nothing.
    fn settle(&mut self, id: &str, failed: bool) {
        let Some(touched) = self.pending_touches.remove(id) else {
            return;
        };
        if !failed {
            return;
        }
        for each in touched {
            let Some(file) = self.files.get_mut(&each.key) else {
                continue;
            };
            if each.kind == TouchKind::Read {
                file.reads = file.reads.saturating_sub(1);
            } else {
                file.edits = file.edits.saturating_sub(1);
            }
            file.created &= each.kind != TouchKind::Create;
            file.added = file.added.saturating_sub(each.lines.0);
            file.removed = file.removed.saturating_sub(each.lines.1);
            if file.reads == 0 && file.edits == 0 {
                self.files.remove(&each.key);
            }
        }
    }

    fn shell(&mut self, command: &str, powershell: bool, cwd: &str, at_ms: i64, by_helper: bool) {
        let call = Call {
            at_ms,
            by_helper,
            name: "",
        };
        for (path, kind) in shell_touches(command, powershell, cwd) {
            self.touch(&path, kind, (0, 0), &call, true);
        }
    }

    fn touch(
        &mut self,
        path: &str,
        kind: TouchKind,
        lines: (u64, u64),
        call: &Call<'_>,
        via_shell: bool,
    ) -> bool {
        let key = file_key(path);
        // A skill's file that is only read is listed under Skills.
        let skill = kind == TouchKind::Read && key.to_ascii_lowercase().ends_with("/skill.md");
        if path.is_empty() || skill || spill(&key) {
            return false;
        }
        let key = path_key(path);
        if !self.files.contains_key(&key) && self.files.len() >= FILES_MAX {
            return false;
        }
        let file = self.files.entry(key).or_insert_with(|| FileTouch {
            path: path.to_string(),
            reads: 0,
            edits: 0,
            created: false,
            added: 0,
            removed: 0,
            last_at_ms: 0,
            by_helper: true,
            via_shell: true,
            seen_by_git: false,
        });
        if kind == TouchKind::Read {
            file.reads = file.reads.saturating_add(1);
        } else {
            file.edits = file.edits.saturating_add(1);
        }
        file.created |= kind == TouchKind::Create;
        file.added = file.added.saturating_add(lines.0);
        file.removed = file.removed.saturating_add(lines.1);
        file.last_at_ms = file.last_at_ms.max(call.at_ms);
        file.by_helper &= call.by_helper;
        file.via_shell &= via_shell;
        true
    }
}

/// The files with Git's changes folded in: a file the log shows only read, or not at all, was changed by a script.
pub fn merge_git_changes(
    files: &[FileTouch],
    changes: &[crate::inventory::GeneratedFile],
) -> Vec<FileTouch> {
    let key = path_key;
    let mut out = files.to_vec();
    let mut index: BTreeMap<String, usize> = out
        .iter()
        .enumerate()
        .map(|(position, file)| (key(&file.path), position))
        .collect();
    for change in changes {
        if let Some(file) = index
            .get(&key(&change.path))
            .and_then(|at| out.get_mut(*at))
        {
            if file.edits == 0 {
                file.edits = 1;
                file.seen_by_git = true;
            }
            file.created |= change.created;
        } else {
            index.insert(key(&change.path), out.len());
            out.push(FileTouch {
                path: change.path.clone(),
                reads: 0,
                edits: 1,
                created: change.created,
                added: 0,
                removed: 0,
                last_at_ms: 0,
                by_helper: false,
                via_shell: false,
                seen_by_git: true,
            });
        }
    }
    out
}
