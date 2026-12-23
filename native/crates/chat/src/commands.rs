//! Lists built-in and custom slash commands from project and user folders.

use std::fs;
use std::path::{Path, PathBuf};

/// A command completion row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Slash command name without the leading slash.
    pub name: String,
    /// Short description extracted from the Markdown file.
    pub description: String,
    /// `built-in`, `project`, or `user`.
    pub scope: String,
}

/// Lists built-in commands first, followed by custom commands in Electron order.
pub fn list_with_skills(
    agent: &str,
    folder: &Path,
    user_root: &Path,
    skills: &[Command],
) -> Vec<Command> {
    let builtins: &[(&str, &str)] = match agent {
        "claude" => &[
            ("/help", "Show help"),
            ("/clear", "Clear conversation"),
            ("/compact", "Compact conversation"),
            ("/model", "Choose a model"),
            ("/review", "Review code"),
            ("/resume", "Resume a session"),
            ("/init", "Initialize project guidance"),
            ("/memory", "Edit memory"),
            ("/cost", "Show token usage"),
            ("/context", "Show context usage"),
            ("/agents", "Manage agents"),
            ("/mcp", "Manage MCP servers"),
            ("/permissions", "Manage permissions"),
            ("/config", "Open settings"),
            ("/status", "Show session status"),
            ("/rewind", "Rewind conversation"),
        ],
        "codex" => &[
            ("/model", "Choose a model"),
            ("/approvals", "Change approval policy"),
            ("/review", "Review code"),
            ("/new", "Start a new session"),
            ("/init", "Initialize project guidance"),
            ("/compact", "Compact conversation"),
            ("/diff", "Show working tree diff"),
            ("/mention", "Mention a file"),
            ("/status", "Show session status"),
            ("/mcp", "Manage MCP servers"),
            ("/logout", "Sign out"),
            ("/quit", "Exit Codex"),
        ],
        _ => &[],
    };
    let mut rows: Vec<Command> = builtins
        .iter()
        .map(|(name, description)| Command {
            name: (*name).into(),
            description: (*description).into(),
            scope: "built-in".into(),
        })
        .collect();
    rows.extend(list(agent, folder, user_root));
    if agent == "claude" {
        rows.extend(
            skills
                .iter()
                .filter(|skill| skill.scope == "skill" || skill.scope == "shared")
                .cloned(),
        );
    }
    rows.retain(|item| !item.name.is_empty() && !item.name.contains(".."));
    rows
}

/// Lists commands with the same Claude project/user and Codex user roots as Electron.
pub fn list(agent: &str, folder: &Path, user_root: &Path) -> Vec<Command> {
    let mut rows = Vec::new();
    if agent == "claude" {
        scan(
            &folder.join(".claude/commands"),
            "project",
            "",
            0,
            &mut rows,
        );
        scan(&user_root.join("commands"), "user", "", 0, &mut rows);
    } else if agent == "codex" {
        scan(&user_root.join("prompts"), "user", "", 0, &mut rows);
    }
    rows
}

fn scan(root: &Path, scope: &str, prefix: &str, depth: usize, rows: &mut Vec<Command>) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path: PathBuf = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let next = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}:{name}")
            };
            scan(&path, scope, &next, depth + 1, rows);
        } else if path.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if stem.contains("..") {
                continue;
            }
            let name = if prefix.is_empty() {
                stem.to_string()
            } else {
                format!("{prefix}:{stem}")
            };
            let description = fs::read_to_string(path)
                .map(|text| description(&text))
                .unwrap_or_default();
            rows.push(Command {
                name,
                description,
                scope: scope.into(),
            });
        }
    }
}

/// The front matter's `description`, else the first line of the body that says something.
fn description(text: &str) -> String {
    let (front, body) = front_matter(text);
    let found = front_description(&front).or_else(|| {
        body.lines()
            .find(|line| {
                !line.trim().is_empty() && !line.starts_with('#') && !line.starts_with("---")
            })
            .map(str::to_string)
    });
    let line = found.unwrap_or_default();
    line.trim()
        .trim_matches(['\'', '"'])
        .chars()
        .take(180)
        .collect()
}

/// The lines between a leading `---` pair, and the text after them. Without the pair, everything is body.
fn front_matter(text: &str) -> (Vec<&str>, &str) {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|line| line.trim_end() == "---") else {
        return (Vec::new(), text);
    };
    let mut used = first.len();
    let mut front = Vec::new();
    for line in lines {
        used += line.len();
        if line.starts_with("---") {
            return (front, &text[used..]);
        }
        front.push(line.trim_end());
    }
    (Vec::new(), text)
}

/// A plain value, or a block scalar (`>`, `|`) whose text sits on the indented lines that follow.
fn front_description(front: &[&str]) -> Option<String> {
    let at = front
        .iter()
        .position(|line| line.starts_with("description:"))?;
    let inline = front[at]["description:".len()..].trim();
    let block = matches!(inline, ">" | "|" | ">-" | "|-" | ">+" | "|+");
    let value = if block {
        front[at + 1..]
            .iter()
            .take_while(|line| line.trim().is_empty() || line.starts_with([' ', '\t']))
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        inline.to_string()
    };
    (!value.is_empty()).then_some(value)
}
