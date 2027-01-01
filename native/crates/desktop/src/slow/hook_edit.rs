//! Turns a hook off, or moves it to the end of the reply, in a project's own Claude settings only. The file as it was
//! is kept, and Undo puts it back byte for byte.

use crate::system_words::THIS_PC;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const SETTINGS: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];
const FILE_MAX: u64 = 1024 * 1024;

/// What to do with the hook or server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Remove the hook's entry.
    TurnOff { event: String, command: String },
    /// Move an after-each-tool hook to the end of the reply.
    AtEnd { command: String },
    /// Turn off a server of the project's `.mcp.json`.
    ServerOff { server: String },
}

/// What puts one file back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undo {
    pub file: PathBuf,
    /// The copy of the file from before; None when the change made the file.
    backup: Option<PathBuf>,
    /// What the change wrote, so a later edit by someone else is not thrown away.
    written: Vec<u8>,
}

fn refused(folder: &Path) -> String {
    format!("{} is not a folder on {THIS_PC}.", folder.display())
}

/// A settings file inside the project folder, refusing network folders and links that lead out.
fn inside(folder: &Path, relative: &str) -> Result<PathBuf, String> {
    if !dawsha_core::local_path::is_local(folder) || !dawsha_core::local_path::stays_local(folder) {
        return Err(refused(folder));
    }
    let file = folder.join(relative);
    let root = fs::canonicalize(folder).map_err(|_| refused(folder))?;
    let held = if file.exists() {
        &file
    } else {
        file.parent()
            .filter(|parent| parent.exists())
            .unwrap_or(folder)
    };
    if !dawsha_core::local_path::stays_local(held)
        || !fs::canonicalize(held).is_ok_and(|real| real.starts_with(&root))
    {
        return Err(format!("{} leads outside the project.", file.display()));
    }
    Ok(file)
}

fn parsed(file: &Path) -> Option<(Vec<u8>, Value)> {
    if fs::metadata(file).ok()?.len() > FILE_MAX {
        return None;
    }
    let bytes = fs::read(file).ok()?;
    let value = serde_json::from_slice(&bytes).ok()?;
    Some((bytes, value))
}

fn holds(settings: &Value, event: &str, command: &str) -> bool {
    settings["hooks"][event]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|group| group["hooks"].as_array().into_iter().flatten())
        .any(|hook| hook["command"].as_str() == Some(command))
}

/// The settings files of the project that define this hook, as they are named for the person.
pub fn defined_in(folder: &Path, event: &str, command: &str) -> Vec<&'static str> {
    SETTINGS
        .into_iter()
        .filter(|relative| {
            inside(folder, relative)
                .ok()
                .and_then(|file| parsed(&file))
                .is_some_and(|(_, value)| holds(&value, event, command))
        })
        .collect()
}

/// How a server's name reads as a log folder's.
fn as_folder(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// The name under which the project's `.mcp.json` defines the server of this log folder.
pub fn project_server(folder: &Path, logged: &str) -> Option<String> {
    let (_, value) = parsed(&inside(folder, ".mcp.json").ok()?)?;
    value["mcpServers"]
        .as_object()?
        .keys()
        .find(|name| as_folder(name).eq_ignore_ascii_case(logged))
        .cloned()
}

/// Takes the matching hooks out of one event, dropping groups left empty. Returns the first taken.
fn take_out(settings: &mut Value, event: &str, command: &str) -> Option<Value> {
    let hooks = settings.get_mut("hooks")?.as_object_mut()?;
    let groups = hooks.get_mut(event)?.as_array_mut()?;
    let mut taken = None;
    for group in groups.iter_mut() {
        if let Some(list) = group.get_mut("hooks").and_then(Value::as_array_mut) {
            list.retain(|hook| {
                let found = hook["command"].as_str() == Some(command);
                if found && taken.is_none() {
                    taken = Some(hook.clone());
                }
                !found
            });
        }
    }
    groups.retain(|group| {
        group["hooks"]
            .as_array()
            .is_none_or(|list| !list.is_empty())
    });
    if groups.is_empty() {
        hooks.shift_remove(event);
    }
    taken
}

fn changed(mut settings: Value, change: &Change) -> Option<Value> {
    match change {
        Change::TurnOff { event, command } => {
            take_out(&mut settings, event, command)?;
        }
        Change::AtEnd { command } => {
            let hook = take_out(&mut settings, "PostToolUse", command)?;
            let hooks = settings.get_mut("hooks")?.as_object_mut()?;
            hooks
                .entry("Stop")
                .or_insert_with(|| json!([]))
                .as_array_mut()?
                .push(json!({ "hooks": [hook] }));
        }
        Change::ServerOff { server } => {
            let list = settings
                .as_object_mut()?
                .entry("disabledMcpjsonServers")
                .or_insert_with(|| json!([]))
                .as_array_mut()?;
            if list.iter().any(|held| held.as_str() == Some(server)) {
                return None;
            }
            list.push(json!(server));
        }
    }
    Some(settings)
}

fn write(
    file: &Path,
    before: Option<&[u8]>,
    value: &Value,
    backups: &Path,
) -> Result<Undo, String> {
    let failed = |what: std::io::Error| format!("{} was not changed: {what}", file.display());
    let backup = match before {
        Some(bytes) => {
            fs::create_dir_all(backups).map_err(failed)?;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_nanos());
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let copy = backups.join(format!("{stamp}-{name}"));
            fs::write(&copy, bytes).map_err(failed)?;
            Some(copy)
        }
        None => None,
    };
    let mut written = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    written.push(b'\n');
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    dawsha_store::write_atomic(file, &written).map_err(failed)?;
    Ok(Undo {
        file: file.to_path_buf(),
        backup,
        written,
    })
}

/// Makes the change in the project's settings, keeping what was there in `backups`.
pub fn apply(folder: &Path, change: &Change, backups: &Path) -> Result<Vec<Undo>, String> {
    let mut undone = Vec::new();
    if let Change::ServerOff { .. } = change {
        let file = inside(folder, SETTINGS[1])?;
        let held = parsed(&file);
        if held.is_none() && file.exists() {
            return Err(format!("{} could not be read.", file.display()));
        }
        let (before, value) = match held {
            Some((bytes, value)) => (Some(bytes), value),
            None => (None, Value::Object(Map::new())),
        };
        if let Some(value) = changed(value, change) {
            undone.push(write(&file, before.as_deref(), &value, backups)?);
        }
    } else {
        for relative in SETTINGS {
            let file = inside(folder, relative)?;
            let Some((before, value)) = parsed(&file) else {
                continue;
            };
            if let Some(value) = changed(value, change) {
                undone.push(write(&file, Some(&before), &value, backups)?);
            }
        }
    }
    if undone.is_empty() {
        return Err("The project's settings no longer have it, so nothing was changed.".into());
    }
    Ok(undone)
}

/// Puts the files back as they were, unless one was edited since.
pub fn undo(changes: &[Undo]) -> Result<(), String> {
    for one in changes {
        let now = fs::read(&one.file).unwrap_or_default();
        if now != one.written {
            let kept = one
                .backup
                .as_ref()
                .map(|copy| format!(" The copy from before is {}.", copy.display()))
                .unwrap_or_default();
            return Err(format!(
                "{} was edited since, so it was left as it is.{kept}",
                one.file.display()
            ));
        }
    }
    for one in changes {
        let restored = match &one.backup {
            Some(copy) => {
                fs::read(copy).and_then(|bytes| dawsha_store::write_atomic(&one.file, &bytes))
            }
            None => fs::remove_file(&one.file),
        };
        restored.map_err(|error| format!("{} was not put back: {error}", one.file.display()))?;
    }
    Ok(())
}
