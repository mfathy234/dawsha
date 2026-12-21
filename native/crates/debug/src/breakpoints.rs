//! Breakpoints and exception choices per project, in their own file (breakpointStore.ts). Writes happen on `flush`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde_json::{json, Map, Value};

use crate::model::{
    default_exception_filters, ExceptionFilter, SavedBreakpoints, SourceBreakpoint,
};
use crate::store_file::{folder_key, read_json, write_atomic};
use crate::{fail, DebugResult};

const MAX_PROJECTS: usize = 200;
const MAX_BREAKPOINTS: usize = 2000;
const EXCEPTION_IDS: [&str; 2] = ["all", "uncaught"];

#[derive(Debug, Clone, Default)]
struct Project {
    files: Vec<(String, Vec<SourceBreakpoint>)>,
    exceptions: Option<Vec<String>>,
}

#[derive(Default)]
struct Loaded {
    projects: Option<BTreeMap<String, Project>>,
    dirty: bool,
}

/// Breakpoints per project. Changes are kept in memory until `flush`.
pub struct BreakpointStore {
    file: PathBuf,
    state: Mutex<Loaded>,
}

fn clean_items(value: &Value) -> Vec<SourceBreakpoint> {
    let Some(list) = value.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|entry| {
            let line = entry
                .get("line")
                .and_then(Value::as_u64)
                .filter(|line| *line >= 1)
                .and_then(|line| usize::try_from(line).ok())?;
            let text = |key: &str, max: usize| {
                entry
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(|text| text.chars().take(max).collect::<String>())
            };
            Some(SourceBreakpoint {
                line,
                enabled: entry
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                condition: text("condition", 2000),
                hit_condition: text("hitCondition", 200),
                log_message: text("logMessage", 2000),
            })
        })
        .collect()
}

fn item_json(item: &SourceBreakpoint) -> Value {
    let mut object = Map::new();
    object.insert("line".to_string(), json!(item.line));
    object.insert("enabled".to_string(), json!(item.enabled));
    if let Some(condition) = &item.condition {
        object.insert("condition".to_string(), json!(condition));
    }
    if let Some(hit) = &item.hit_condition {
        object.insert("hitCondition".to_string(), json!(hit));
    }
    if let Some(message) = &item.log_message {
        object.insert("logMessage".to_string(), json!(message));
    }
    Value::Object(object)
}

fn parse(value: &Value) -> BTreeMap<String, Project> {
    let mut projects = BTreeMap::new();
    let Some(entries) = value.get("projects").and_then(Value::as_object) else {
        return projects;
    };
    for (key, entry) in entries.iter().take(MAX_PROJECTS) {
        let files: Vec<(String, Vec<SourceBreakpoint>)> = entry
            .get("files")
            .and_then(Value::as_object)
            .map(|files| {
                files
                    .iter()
                    .map(|(path, items)| (path.clone(), clean_items(items)))
                    .filter(|(_, items)| !items.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let exceptions = entry
            .get("exceptions")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(|id| id.as_str().map(str::to_string))
                    .collect()
            });
        projects.insert(key.clone(), Project { files, exceptions });
    }
    projects
}

fn serialize(projects: &BTreeMap<String, Project>) -> String {
    let mut out = Map::new();
    for (key, project) in projects {
        let mut files = Map::new();
        for (path, items) in &project.files {
            files.insert(
                path.clone(),
                Value::Array(items.iter().map(item_json).collect()),
            );
        }
        let mut entry = Map::new();
        entry.insert("files".to_string(), Value::Object(files));
        if let Some(exceptions) = &project.exceptions {
            entry.insert("exceptions".to_string(), json!(exceptions));
        }
        out.insert(key.clone(), Value::Object(entry));
    }
    json!({ "projects": out }).to_string()
}

impl BreakpointStore {
    /// A store kept in `file`; nothing is read until it is first used.
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            state: Mutex::new(Loaded::default()),
        }
    }

    fn with_projects<R>(
        &self,
        mutating: bool,
        work: impl FnOnce(&mut BTreeMap<String, Project>) -> R,
    ) -> R {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if state.projects.is_none() {
            state.projects = Some(
                read_json(&self.file)
                    .map(|value| parse(&value))
                    .unwrap_or_default(),
            );
        }
        let projects = state.projects.get_or_insert_with(BTreeMap::new);
        let result = work(projects);
        if mutating {
            state.dirty = true;
        }
        result
    }

    /// The saved breakpoints and exception choices of a folder.
    pub fn get(&self, folder: &str) -> DebugResult<SavedBreakpoints> {
        let key = folder_key(folder);
        Ok(self.with_projects(false, |projects| {
            let project = projects.get(&key).cloned().unwrap_or_default();
            let enabled = project.exceptions;
            let exceptions = default_exception_filters()
                .into_iter()
                .map(|filter: ExceptionFilter| ExceptionFilter {
                    enabled: enabled
                        .as_ref()
                        .map_or(filter.enabled, |ids| ids.contains(&filter.id)),
                    ..filter
                })
                .collect();
            SavedBreakpoints {
                files: project.files,
                exceptions,
            }
        }))
    }

    /// Replaces the breakpoints of one file. An empty list removes the file.
    pub fn set_file(
        &self,
        folder: &str,
        file: &str,
        items: Vec<SourceBreakpoint>,
    ) -> DebugResult<()> {
        let key = folder_key(folder);
        let items = clean_items(&Value::Array(items.iter().map(item_json).collect()));
        self.with_projects(true, |projects| {
            let mut files: Vec<(String, Vec<SourceBreakpoint>)> = projects
                .get(&key)
                .map(|project| project.files.clone())
                .unwrap_or_default();
            files.retain(|(name, _)| name != file);
            if !items.is_empty() {
                files.push((file.to_string(), items));
            }
            let total: usize = files.iter().map(|(_, list)| list.len()).sum();
            if total > MAX_BREAKPOINTS {
                return fail("Too many breakpoints in this project.");
            }
            projects.entry(key).or_default().files = files;
            Ok(())
        })
    }

    /// Saves which exception filters are on for a folder. Unknown ids are dropped.
    pub fn set_exceptions(&self, folder: &str, enabled: Vec<String>) -> DebugResult<()> {
        let key = folder_key(folder);
        let kept: Vec<String> = enabled
            .into_iter()
            .filter(|id| EXCEPTION_IDS.contains(&id.as_str()))
            .collect();
        self.with_projects(true, |projects| {
            projects.entry(key).or_default().exceptions = Some(kept);
        });
        Ok(())
    }

    /// Writes the store if it changed since the last write.
    pub fn flush(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !state.dirty {
            return;
        }
        let Some(projects) = state.projects.as_ref() else {
            return;
        };
        let text = serialize(projects);
        if write_atomic(&self.file, &text).is_ok() {
            state.dirty = false;
        }
    }
}
