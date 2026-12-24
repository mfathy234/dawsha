//! Classifies agent tool calls: which files they read or edit, which command they run, and what each edit wrote.

use crate::edit_change::{change_from_edit, change_from_patch, EditChange};
use crate::transcript::{first_string, present, to_text};
use serde_json::Value;

/// One file an edit call changed, with the lines it added and removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditPart {
    pub path: String,
    pub added: u64,
    pub removed: u64,
}

/// What a tool call does to the timeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    Read { paths: Vec<String> },
    Edit { edits: Vec<EditPart> },
    Command { command: String },
}

const EDIT_TOOLS: &[&str] = &[
    "edit",
    "multiedit",
    "write",
    "notebookedit",
    "replace",
    "write_file",
    "edit_file",
    "create_file",
    "str_replace_editor",
    "str_replace_based_edit_tool",
];
const PATCH_TOOLS: &[&str] = &["apply_patch", "applypatch"];
const READ_TOOLS: &[&str] = &[
    "read",
    "notebookread",
    "glob",
    "grep",
    "ls",
    "read_file",
    "read_many_files",
    "list_directory",
    "search_file_content",
    "grep_search",
    "view",
];
const COMMAND_TOOLS: &[&str] = &[
    "bash",
    "shell",
    "run_shell_command",
    "exec_command",
    "local_shell",
    "shell_command",
    "execute_bash",
    "powershell",
];
const SHELL_WRAPPERS: &[&str] = &["bash", "sh", "zsh", "pwsh", "powershell", "cmd"];
const PATCH_BEGIN: &str = "*** Begin Patch";

/// The number of lines in a text: a trailing line break does not start a new line, and an empty text has none.
pub fn line_count(text: &str) -> u64 {
    if text.is_empty() {
        return 0;
    }
    let body = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    u64::try_from(body.matches('\n').count() + 1).unwrap_or(u64::MAX)
}

fn is_wrapper(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    // Codex names the shell by its full path.
    let file = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    let base = file.strip_suffix(".exe").unwrap_or(file);
    SHELL_WRAPPERS.contains(&base)
}

/// The command a shell tool runs: its string, or its argv with a shell wrapper removed.
pub fn command_text(input: &Value) -> String {
    if let Some(text) = input.as_str() {
        return text.to_string();
    }
    if !input.is_object() {
        return String::new();
    }
    match present(input, &["command", "cmd"]) {
        Some(Value::Array(items)) => {
            let parts: Vec<String> = items.iter().map(to_text).collect();
            match parts.as_slice() {
                [wrapper, flag, .., last]
                    if parts.len() >= 3 && is_wrapper(wrapper) && flag.starts_with('-') =>
                {
                    last.clone()
                }
                _ => parts.join(" "),
            }
        }
        Some(other) => other.as_str().unwrap_or("").to_string(),
        None => String::new(),
    }
}

/// The path an edit or read input names, from whichever field the tool used; empty when it names none.
fn input_path(input: &Value) -> String {
    first_string_present(
        input,
        &[
            "file_path",
            "path",
            "absolute_path",
            "notebook_path",
            "filePath",
            "dir_path",
        ],
    )
}

/// Like `first_string`, but skips keys whose value is an empty string.
fn first_string_present(input: &Value, keys: &[&str]) -> String {
    keys.iter()
        .map(|key| first_string(input, &[*key]))
        .find(|text| !text.is_empty())
        .unwrap_or("")
        .to_string()
}

/// Files, added lines and removed lines named by an apply_patch body.
pub fn parse_patch(patch: &str) -> Vec<EditPart> {
    let mut parts: Vec<EditPart> = Vec::new();
    for line in patch.lines() {
        if let Some(path) = patch_header(line) {
            parts.push(EditPart {
                path,
                added: 0,
                removed: 0,
            });
        } else if let Some(current) = parts.last_mut() {
            if line.starts_with('+') && !line.starts_with("+++") {
                current.added = current.added.saturating_add(1);
            } else if line.starts_with('-') && !line.starts_with("---") {
                current.removed = current.removed.saturating_add(1);
            }
        }
    }
    parts
}

fn patch_header(line: &str) -> Option<String> {
    let rest = line.strip_prefix("*** ")?;
    ["Update", "Add", "Delete"].iter().find_map(|word| {
        let path = rest.strip_prefix(word)?.strip_prefix(" File:")?.trim();
        (!path.is_empty()).then(|| path.to_string())
    })
}

fn edit_parts(name: &str, input: &Value) -> Vec<EditPart> {
    let path = input_path(input);
    if path.is_empty() {
        return Vec::new();
    }
    let pair = |source: &Value| {
        (
            line_count(first_string(
                source,
                &["new_string", "newString", "new_str", "new_source"],
            )),
            line_count(first_string(
                source,
                &["old_string", "oldString", "old_str"],
            )),
        )
    };
    if let Some(items) = input.get("edits").and_then(Value::as_array) {
        let (added, removed) = items
            .iter()
            .filter(|item| item.is_object())
            .map(pair)
            .fold((0u64, 0u64), |(a, r), (pa, pr)| {
                (a.saturating_add(pa), r.saturating_add(pr))
            });
        return vec![EditPart {
            path,
            added,
            removed,
        }];
    }
    let writes = name == "write"
        || name.starts_with("write")
        || name == "create_file"
        || name.contains("replace_editor");
    if let Some(content) = present(input, &["content", "file_text"]).and_then(Value::as_str) {
        if writes {
            return vec![EditPart {
                path,
                added: line_count(content),
                removed: 0,
            }];
        }
    }
    let (added, removed) = pair(input);
    vec![EditPart {
        path,
        added,
        removed,
    }]
}

/// The patch text of an apply_patch call, whichever field the agent put it in.
pub fn patch_body(input: &Value) -> String {
    if let Some(text) = input.as_str() {
        return text.to_string();
    }
    first_string(input, &["input", "patch", "diff"]).to_string()
}

/// The change each edit of a tool call wrote, in the order `classify_tool` lists its files.
pub fn tool_changes(raw_name: &str, input: &Value) -> Vec<Option<EditChange>> {
    let name = raw_name.to_ascii_lowercase();
    if PATCH_TOOLS.contains(&name.as_str()) {
        return change_from_patch(&patch_body(input));
    }
    if EDIT_TOOLS.contains(&name.as_str()) {
        return vec![change_from_edit(&name, input)];
    }
    if COMMAND_TOOLS.contains(&name.as_str()) {
        let command = command_text(input);
        return if command.contains(PATCH_BEGIN) {
            change_from_patch(&command)
        } else {
            Vec::new()
        };
    }
    Vec::new()
}

/// What a tool call does to the timeline: reads, edits, a command, or nothing worth showing.
pub fn classify_tool(raw_name: &str, input: &Value) -> Option<Tool> {
    let name = raw_name.to_ascii_lowercase();
    if PATCH_TOOLS.contains(&name.as_str()) {
        let edits = parse_patch(&patch_body(input));
        return (!edits.is_empty()).then_some(Tool::Edit { edits });
    }
    if EDIT_TOOLS.contains(&name.as_str()) {
        let edits = edit_parts(&name, input);
        return (!edits.is_empty()).then_some(Tool::Edit { edits });
    }
    if READ_TOOLS.contains(&name.as_str()) {
        return read_tool(input);
    }
    if COMMAND_TOOLS.contains(&name.as_str()) {
        return command_tool(input);
    }
    None
}

fn read_tool(input: &Value) -> Option<Tool> {
    let listed: Vec<String> = input
        .get("paths")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(to_text).collect())
        .unwrap_or_default();
    let single = match input_path(input) {
        path if path.is_empty() => first_string(input, &["pattern"]).to_string(),
        path => path,
    };
    let paths = if !listed.is_empty() {
        listed
    } else if single.is_empty() {
        Vec::new()
    } else {
        vec![single]
    };
    (!paths.is_empty()).then_some(Tool::Read { paths })
}

fn command_tool(input: &Value) -> Option<Tool> {
    let command = command_text(input).trim().to_string();
    if command.is_empty() {
        return None;
    }
    if command.contains(PATCH_BEGIN) {
        let edits = parse_patch(&command);
        if !edits.is_empty() {
            return Some(Tool::Edit { edits });
        }
    }
    Some(Tool::Command { command })
}
