//! Run command types, the relative-path guard and the local override sanitiser (shared/runCommands.ts).

use serde_json::Value;

/// Package managers Dawsha can drive for detected scripts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunManager {
    Npm,
    Pnpm,
    Yarn,
    Bun,
}

impl RunManager {
    /// Parses the lowercase manager name used in settings and package metadata.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "npm" => Some(Self::Npm),
            "pnpm" => Some(Self::Pnpm),
            "yarn" => Some(Self::Yarn),
            "bun" => Some(Self::Bun),
            _ => None,
        }
    }

    /// The executable name used on the command line.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Npm => "npm",
            Self::Pnpm => "pnpm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }
}

/// A project checkout a run belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunTarget {
    pub project_id: String,
    pub folder: String,
}

/// A command the user wrote by hand for one checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunCustomCommand {
    pub id: String,
    pub name: String,
    pub cwd: String,
    pub shell_command: String,
}

/// The saved local commands of one checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOverride {
    pub project_id: String,
    pub folder: String,
    pub commands: Vec<RunCustomCommand>,
}

/// A command that can be started: detected from a project file or saved by the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunCommand {
    pub framework: Option<String>,
    pub id: String,
    pub name: String,
    pub cwd: String,
    pub source: String,
    pub display: String,
    pub executable: Option<String>,
    pub args: Option<Vec<String>>,
    pub shell_command: Option<String>,
}

/// Length in UTF-16 code units, the measure the settings limits are written in.
pub fn js_len(value: &str) -> usize {
    value.encode_utf16().count()
}

fn text_ok(value: &str, max: usize) -> bool {
    !value.is_empty() && js_len(value) <= max && !value.contains('\0')
}

/// True when a path is relative to the checkout and never names `..` or `.git`.
pub fn safe_run_relative_path(value: &str) -> bool {
    if !text_ok(value, 2048) || has_drive_or_root(value) {
        return false;
    }
    !value
        .split(['\\', '/'])
        .any(|part| part == ".." || part.to_lowercase() == ".git")
}

fn has_drive_or_root(value: &str) -> bool {
    let bytes = value.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let root = matches!(bytes.first(), Some(b'\\') | Some(b'/'));
    drive || root
}

/// Keeps only well-formed overrides, dropping anything that could not run safely.
pub fn sanitize_run_overrides(value: &Value) -> Vec<RunOverride> {
    let Some(entries) = value.as_array() else {
        return Vec::new();
    };
    entries
        .iter()
        .take(200)
        .filter_map(sanitize_entry)
        .collect()
}

fn sanitize_entry(entry: &Value) -> Option<RunOverride> {
    let project_id = entry.get("projectId")?.as_str()?;
    let folder = entry.get("folder")?.as_str()?;
    let commands = entry.get("commands")?.as_array()?;
    if !text_ok(project_id, 200) || !text_ok(folder, 4096) {
        return None;
    }
    let mut ids: Vec<&str> = Vec::new();
    let kept: Vec<RunCustomCommand> = commands
        .iter()
        .take(50)
        .filter_map(|command| sanitize_command(command, &mut ids))
        .collect();
    Some(RunOverride {
        project_id: project_id.to_string(),
        folder: folder.to_string(),
        commands: kept,
    })
}

fn sanitize_command<'a>(command: &'a Value, ids: &mut Vec<&'a str>) -> Option<RunCustomCommand> {
    let id = command.get("id")?.as_str()?;
    let name = command.get("name")?.as_str()?;
    let cwd = command.get("cwd")?.as_str()?;
    let shell = command.get("shellCommand")?.as_str()?;
    if !text_ok(id, 512)
        || ids.contains(&id)
        || !text_ok(name, 200)
        || !safe_run_relative_path(cwd)
        || !text_ok(shell, 8192)
    {
        return None;
    }
    ids.push(id);
    Some(RunCustomCommand {
        id: id.to_string(),
        name: name.to_string(),
        cwd: cwd.to_string(),
        shell_command: shell.to_string(),
    })
}
