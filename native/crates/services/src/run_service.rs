//! The run command service: validates a checkout, detects and saves commands, and starts only what the user selected (main/runCommands/service.ts).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::error::{ServiceError, ServiceResult};
use crate::known_folder::{known_project_folder, ProjectFolder};
use crate::run_commands::{
    js_len, sanitize_run_overrides, RunCommand, RunCustomCommand, RunManager, RunOverride,
    RunTarget,
};
use crate::run_discovery::{discover_run_commands, DiscoveryOptions};
use crate::run_paths::run_path;
use crate::run_processes::{PortRoot, RunProcesses, RunSnapshot};

const MAX_SELECTIONS: usize = 40;
const SELECTION_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_LOCAL_COMMANDS: usize = 50;
const LOCAL_SOURCE: &str = "Local override";

/// What the service needs from the settings store: the configured projects and the saved local commands.
pub trait RunStore {
    /// The configured projects with their folders.
    fn projects(&self) -> Vec<ProjectFolder>;
    /// The raw saved overrides, exactly as stored; the service sanitises them on read.
    fn saved_overrides(&self) -> Value;
    /// Replaces every saved override.
    fn save_overrides(&self, overrides: Vec<RunOverride>) -> ServiceResult<()>;
}

/// The result of a detection pass, with the selection id that `start` needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDiscovery {
    pub selection_id: String,
    pub commands: Vec<RunCommand>,
    pub warnings: Vec<String>,
    pub limited: bool,
    pub overrides: Vec<RunCustomCommand>,
}

#[derive(Debug, Clone)]
struct Selection {
    target: RunTarget,
    commands: Vec<RunCommand>,
    at: Instant,
}

/// Checks a text field the way the IPC boundary does: non-empty, bounded, no NUL.
fn valid_text(value: &str, max: usize) -> bool {
    !value.is_empty() && js_len(value) <= max && !value.contains('\0')
}

fn custom_command(command: &RunCustomCommand) -> RunCommand {
    RunCommand {
        framework: None,
        id: command.id.clone(),
        name: command.name.clone(),
        cwd: command.cwd.clone(),
        source: LOCAL_SOURCE.to_string(),
        display: command.shell_command.clone(),
        executable: None,
        args: None,
        shell_command: Some(command.shell_command.clone()),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Coordinates detection, saved overrides and runs for the project checkouts Dawsha knows about.
pub struct RunCommandService<S: RunStore> {
    store: S,
    runs: RunProcesses,
    selections: Mutex<Vec<(String, Selection)>>,
    closed: AtomicBool,
}

impl<S: RunStore> RunCommandService<S> {
    /// Creates the service over a store and a run registry.
    pub fn new(store: S, runs: RunProcesses) -> Self {
        Self {
            store,
            runs,
            selections: Mutex::new(Vec::new()),
            closed: AtomicBool::new(false),
        }
    }

    fn ensure_open(&self) -> ServiceResult<()> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(ServiceError::new("Run manager is closed."));
        }
        Ok(())
    }

    /// Validates a project and checkout pair and returns the canonical target.
    pub fn target(&self, project_id: &str, folder: &str) -> ServiceResult<RunTarget> {
        self.ensure_open()?;
        if !valid_text(project_id, 200) || !valid_text(folder, 4096) {
            return Err(ServiceError::new(
                "Select a configured project and checkout.",
            ));
        }
        let configured: Vec<ProjectFolder> = self
            .store
            .projects()
            .into_iter()
            .filter(|p| p.id == project_id)
            .collect();
        let canonical = known_project_folder(&configured, folder).ok_or_else(|| {
            ServiceError::new("This checkout is not available for the selected project.")
        })?;
        let inside_git = canonical
            .components()
            .any(|part| part.as_os_str().to_string_lossy().to_lowercase() == ".git");
        if inside_git {
            return Err(ServiceError::new("Git metadata cannot be a run checkout."));
        }
        Ok(RunTarget {
            project_id: project_id.to_string(),
            folder: canonical.to_string_lossy().into_owned(),
        })
    }

    fn overrides_for(&self, target: &RunTarget) -> Vec<RunCustomCommand> {
        sanitize_run_overrides(&self.store.saved_overrides())
            .into_iter()
            .find(|entry| entry.project_id == target.project_id && entry.folder == target.folder)
            .map(|entry| entry.commands)
            .unwrap_or_default()
    }

    /// Detects commands in a checkout, layering the saved local commands over them, and records a selection.
    pub fn discover(
        &self,
        project_id: &str,
        folder: &str,
        config: Option<&str>,
        manager: Option<&str>,
    ) -> ServiceResult<RunDiscovery> {
        let target = self.target(project_id, folder)?;
        let mut options = DiscoveryOptions::default();
        if let Some(config) = config {
            if !valid_text(config, 2048) {
                return Err(ServiceError::new("Choose a valid configuration."));
            }
            options.config = Some(config.to_string());
        }
        if let Some(manager) = manager {
            options.manager = Some(
                RunManager::parse(manager)
                    .ok_or_else(|| ServiceError::new("Choose a supported package manager."))?,
            );
        }
        let detected = discover_run_commands(&PathBuf::from(&target.folder), &options)?;
        let overrides = self.overrides_for(&target);
        let mut commands = detected.commands;
        for command in &overrides {
            let custom = custom_command(command);
            match commands.iter().position(|c| c.id == command.id) {
                Some(index) => commands[index] = custom,
                None => commands.push(custom),
            }
        }
        self.ensure_open()?;
        let selection_id = crate::run_processes::new_run_id();
        self.remember(
            selection_id.clone(),
            Selection {
                target,
                commands: commands.clone(),
                at: Instant::now(),
            },
        );
        Ok(RunDiscovery {
            selection_id,
            commands,
            warnings: detected.warnings,
            limited: detected.limited,
            overrides,
        })
    }

    fn remember(&self, id: String, selection: Selection) {
        let mut selections = lock(&self.selections);
        selections.push((id, selection));
        while selections.len() > MAX_SELECTIONS {
            selections.remove(0);
        }
    }

    /// Saves the user's local commands for a checkout. `raw_commands` is the JSON array the renderer sent.
    pub fn save(&self, project_id: &str, folder: &str, raw_commands: &Value) -> ServiceResult<()> {
        let target = self.target(project_id, folder)?;
        let Some(items) = raw_commands.as_array() else {
            return Err(ServiceError::new("Use at most 50 local commands."));
        };
        if items.len() > MAX_LOCAL_COMMANDS {
            return Err(ServiceError::new("Use at most 50 local commands."));
        }
        let wrapped = json!([{ "projectId": target.project_id, "folder": target.folder, "commands": raw_commands }]);
        let clean = sanitize_run_overrides(&wrapped)
            .into_iter()
            .next()
            .filter(|entry| entry.commands.len() == items.len())
            .ok_or_else(|| {
                ServiceError::new("Command name, working directory, or shell command is invalid.")
            })?;
        for command in &clean.commands {
            run_path(&PathBuf::from(&target.folder), &command.cwd, true)?;
        }
        let mut entries: Vec<RunOverride> = sanitize_run_overrides(&self.store.saved_overrides())
            .into_iter()
            .filter(|entry| entry.project_id != target.project_id || entry.folder != target.folder)
            .collect();
        self.ensure_open()?;
        entries.push(clean);
        self.store.save_overrides(entries)
    }

    /// Starts a command the user selected in a recent detection pass. Anything else is refused.
    pub fn start(&self, selection_id: &str, command_id: &str) -> ServiceResult<RunSnapshot> {
        self.ensure_open()?;
        if !valid_text(selection_id, 100) || !valid_text(command_id, 512) {
            return Err(ServiceError::new("Select a command and detect again."));
        }
        let selected = {
            let selections = lock(&self.selections);
            selections
                .iter()
                .find(|(id, _)| id == selection_id)
                .map(|(_, selection)| selection.clone())
                .filter(|selection| selection.at.elapsed() <= SELECTION_TTL)
                .ok_or_else(|| {
                    ServiceError::new("Command selection expired. Detect commands again.")
                })?
        };
        let target = self.target(&selected.target.project_id, &selected.target.folder)?;
        let mut command = selected
            .commands
            .iter()
            .find(|c| c.id == command_id)
            .cloned()
            .ok_or_else(|| {
                ServiceError::new("Selected command is unavailable. Detect commands again.")
            })?;
        if let Some(saved) = self
            .overrides_for(&target)
            .into_iter()
            .find(|c| c.id == command.id)
        {
            command = custom_command(&saved);
        } else if command.shell_command.is_some() {
            return Err(ServiceError::new(
                "This local command was removed. Detect commands again.",
            ));
        }
        let root = PathBuf::from(&target.folder);
        let cwd = run_path(&root, &command.cwd, true)?;
        if command.source != LOCAL_SOURCE {
            run_path(&root, &command.source, false)?;
        }
        self.ensure_open()?;
        self.runs.start(&target, &command, &cwd)
    }

    /// Every run, oldest first.
    pub fn list(&self) -> Vec<RunSnapshot> {
        self.runs.list()
    }

    /// The live runs with their process ids, for the dev-port scanner to attribute ports to runs.
    pub fn port_roots(&self) -> Vec<PortRoot> {
        self.runs.port_roots()
    }

    /// Stops one run by id.
    pub fn stop(&self, id: &str) -> ServiceResult<()> {
        if !valid_text(id, 100) {
            return Err(ServiceError::new("Select a run to stop."));
        }
        self.runs.stop(id)
    }

    /// Refuses new work, forgets selections and stops every run.
    pub fn dispose(&self) {
        self.closed.store(true, Ordering::SeqCst);
        lock(&self.selections).clear();
        self.runs.dispose();
    }
}
