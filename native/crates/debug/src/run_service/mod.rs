//! The run service: starts, stops and restarts apps, and decides what each start may do (runService.ts).
#![allow(clippy::result_large_err)]
//! Process work lives in `io`; the app records and their events in `apps`.

pub mod apps;
mod checks;
pub mod io;
mod starts;
mod stops;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use dawsha_services::dev_ports::port_in_use;
use dawsha_services::run_commands::RunCommand;
use dawsha_services::run_launch::prepare_run_command;
use dawsha_services::run_paths::run_path;

use crate::build_lane::BuildLane;
use crate::configs::{list_configs, ResolvedConfig};
use crate::dap::launcher::AdapterOpener;
use crate::launch::{build_launch_request, LaunchInput, LaunchResult};
use crate::model::default_exception_filters;
use crate::model::{
    AppStatus, BuildProblem, ConfigKind, DebugEvent, ExceptionFilter, OutputCategory, PortOwner,
    RunApp, RunMode, RunOptions, RunOutcome, Severity, ToolchainId, TrustPrompt, TrustReason,
    MAX_RUNNING,
};
use crate::permission::explain_debug_error;
use crate::run_parsers::{port_of, rewrite_port, tail_line};
use crate::sessions::DebugSessions;
use crate::test_config::test_debug_config;
use crate::toolchain::Toolchain;
use crate::trust::{config_hash, TrustStore, TrustedFields};
use crate::DebugResult;
use apps::{active_of, apps_event, is_active, prune_finished, Rec};
use io::{spawn_app, Spawner};

const HOT_READY: Duration = Duration::from_secs(120);
const STOP_WAIT: Duration = Duration::from_secs(6);
const RESTART_WAIT: Duration = Duration::from_secs(6);
const STOP_FAILURE_MESSAGE: &str = "Could not stop this app. Try Stop again.";
const SOURCE_EXTENSIONS: [&str; 14] = [
    ".cs", ".csproj", ".razor", ".cshtml", ".ts", ".tsx", ".js", ".mjs", ".cjs", ".jsx", ".py",
    ".json", ".props", ".targets",
];

/// Whether a saved path can change a running program's source behavior.
pub fn is_source_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    SOURCE_EXTENSIONS
        .iter()
        .any(|extension| lower.ends_with(extension))
}

/// Answers which process owns a port and stops it.
pub trait PortsPort: Send + Sync {
    /// The owner of a listening port, if any.
    fn owner(&self, port: u16) -> Option<PortOwner>;
    /// Stops the owner of a port, if it still is that process.
    fn stop(&self, pid: u32, port: u16) -> bool;
}

/// What the run service is built from.
pub struct RunDeps {
    pub emit: Arc<dyn Fn(DebugEvent) + Send + Sync>,
    pub toolchain: Arc<dyn Toolchain>,
    pub sessions: Arc<DebugSessions>,
    pub opener: Arc<dyn AdapterOpener>,
    pub ports: Arc<dyn PortsPort>,
    /// Approved hashes of committed configurations; without it every configuration runs.
    pub trust: Option<Arc<TrustStore>>,
    pub spawner: Arc<dyn Spawner>,
    /// Ends a process tree by pid.
    pub killer: Arc<dyn Fn(u32) -> DebugResult<()> + Send + Sync>,
    pub lane: BuildLane,
    /// The fake DAP adapter script when DAWSHA_FAKE_DAP is on.
    pub fake_adapter: Option<String>,
    /// How long a start waits to see an app fail at once.
    pub early_exit: Duration,
}

pub(crate) struct State {
    pub apps: Vec<Rec>,
    pub closed: bool,
}

/// Shared state of the service: the app records and the dependencies. Reader threads hold it too.
pub(crate) struct Inner {
    pub deps: RunDeps,
    state: Mutex<State>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Inner {
    /// Runs `work` on the app list under the lock, then emits what it queued after releasing it.
    pub(crate) fn with_apps<R>(
        &self,
        work: impl FnOnce(&mut Vec<Rec>, &mut Vec<DebugEvent>) -> R,
    ) -> R {
        let mut events = Vec::new();
        let result = {
            let mut state = lock(&self.state);
            work(&mut state.apps, &mut events)
        };
        for event in events {
            (self.deps.emit)(event);
        }
        result
    }

    /// Runs `work` on one app, if it is still listed.
    pub(crate) fn find<R>(
        &self,
        id: &str,
        work: impl FnOnce(&mut Rec, &mut Vec<DebugEvent>) -> R,
    ) -> Option<R> {
        self.with_apps(|apps, events| {
            apps.iter_mut()
                .find(|rec| rec.app.id == id)
                .map(|rec| work(rec, events))
        })
    }

    /// Sends the current app list.
    pub(crate) fn publish(&self) {
        self.with_apps(|apps, events| events.push(apps_event(apps)));
    }

    /// Appends output for an app and publishes the list when its address was just learned.
    pub(crate) fn output(&self, id: &str, text: &str, category: OutputCategory) {
        let learned = self
            .find(id, |rec, events| rec.append(text, category, events))
            .unwrap_or(false);
        if learned {
            self.publish();
        }
    }
}

/// A start that passed every check and is ready to create its app.
struct Plan {
    root: PathBuf,
    config: ResolvedConfig,
    options: RunOptions,
    args: String,
    url: Option<String>,
    env: Vec<(String, String)>,
}

static COUNTER: AtomicU64 = AtomicU64::new(1);

fn new_app_id() -> String {
    format!(
        "app-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::SeqCst)
    )
}

/// The run service. Cloning shares it.
#[derive(Clone)]
pub struct RunService {
    inner: Arc<Inner>,
}

fn command_of(config: &ResolvedConfig, args: &str) -> RunCommand {
    let display = format!("{} {args}", config.base.command).trim().to_string();
    let base = RunCommand {
        framework: None,
        id: config.base.id.clone(),
        name: config.base.name.clone(),
        cwd: config.base.cwd.clone(),
        source: config.base.source.clone(),
        display,
        executable: None,
        args: None,
        shell_command: None,
    };
    if config.base.kind == ConfigKind::Custom {
        return RunCommand {
            shell_command: Some(format!("{} {args}", config.base.command).trim().to_string()),
            ..base
        };
    }
    RunCommand {
        executable: Some(config.base.command.clone()),
        args: Some(crate::config_detect::split_command_line(args)),
        ..base
    }
}

fn fields_of(config: &ResolvedConfig) -> TrustedFields {
    TrustedFields {
        command: config.base.command.clone(),
        args: config.base.args.clone(),
        cwd: config.base.cwd.clone(),
        env: config.base.env.clone(),
    }
}

impl RunService {
    /// A run service with its dependencies.
    pub fn new(deps: RunDeps) -> Self {
        Self {
            inner: Arc::new(Inner {
                deps,
                state: Mutex::new(State {
                    apps: Vec::new(),
                    closed: false,
                }),
            }),
        }
    }

    /// Every app the service knows, oldest first.
    pub fn list(&self) -> Vec<RunApp> {
        self.inner
            .with_apps(|apps, _| apps.iter().map(|rec| rec.app.clone()).collect())
    }

    /// The retained output of an app and its sequence number.
    pub fn output(&self, app_id: &str) -> (String, u64) {
        self.inner
            .find(app_id, |rec, _| (rec.ring.clone(), rec.seq))
            .unwrap_or_default()
    }

    /// Starts a configuration, or a single test, in `mode`.
    pub fn run(
        &self,
        folder: &str,
        config_id: &str,
        mode: RunMode,
        options: RunOptions,
    ) -> RunOutcome {
        match self.plan(folder, config_id, mode, options) {
            Ok(plan) => self.execute_plan(plan, mode),
            Err(outcome) => outcome,
        }
    }

    /// Every check before an app is started. A failed check is the outcome to return.
    fn plan(
        &self,
        folder: &str,
        config_id: &str,
        mode: RunMode,
        options: RunOptions,
    ) -> Result<Plan, RunOutcome> {
        if lock(&self.inner.state).closed {
            return Err(RunOutcome::Error("Dawsha is closing.".to_string()));
        }
        let root = fs::canonicalize(folder)
            .map(dawsha_services::run_paths::plain_path)
            .map_err(|error| RunOutcome::Error(error.to_string()))?;
        let root_text = root.to_string_lossy().to_string();
        if options.test.is_some() && mode != RunMode::Debug {
            return Err(RunOutcome::Error(
                "A single test can only be debugged.".to_string(),
            ));
        }
        let config = match &options.test {
            Some(target) => test_debug_config(&root, target).map_err(RunOutcome::Error)?,
            None => list_configs(&root_text)
                .map_err(|error| RunOutcome::Error(error.message().to_string()))?
                .0
                .into_iter()
                .find(|item| item.base.id == config_id)
                .ok_or_else(|| {
                    RunOutcome::Error(
                        "That configuration is no longer there. Pick another one.".to_string(),
                    )
                })?,
        };
        self.check_trust(&root_text, &config)?;
        if mode == RunMode::Debug && !config.base.can_debug {
            return Err(RunOutcome::Error(format!(
                "{} cannot be debugged.",
                config.base.name
            )));
        }
        if mode == RunMode::Hot && !config.base.can_hot {
            return Err(RunOutcome::Error(format!(
                "{} does not support Hot Reload.",
                config.base.name
            )));
        }
        self.check_limits(&root_text, &config, mode)?;
        let rewrite = options.port.map(|port| {
            rewrite_port(
                config.base.kind,
                config.base.url.as_deref(),
                &config.base.args,
                port,
            )
        });
        let args = rewrite
            .as_ref()
            .map(|r| r.args.clone())
            .unwrap_or_else(|| config.base.args.clone());
        let url = rewrite
            .as_ref()
            .and_then(|r| r.url.clone())
            .or_else(|| config.base.url.clone());
        let mut env = config.base.env.clone();
        if let Some(rewrite) = &rewrite {
            env.retain(|(key, _)| !rewrite.env.iter().any(|(name, _)| name == key));
            env.extend(rewrite.env.iter().cloned());
        }
        if rewrite.is_none()
            && config.base.kind == ConfigKind::Net
            && config.base.url.is_some()
            && !env.iter().any(|(key, _)| key == "ASPNETCORE_URLS")
            && !config.base.custom
        {
            env.push((
                "ASPNETCORE_URLS".to_string(),
                config.base.url.clone().unwrap_or_default(),
            ));
        }
        let port = options.port.or_else(|| port_of(config.base.url.as_deref()));
        if let Some(port) = port {
            if config.base.kind != ConfigKind::Docker
                && (config.base.kind == ConfigKind::Net || config.base.url.is_some())
            {
                if let Some(owner) = self.inner.deps.ports.owner(port) {
                    return Err(RunOutcome::PortInUse {
                        config_id: config.base.id.clone(),
                        port,
                        owner: Some(owner),
                    });
                }
            }
        }
        if mode == RunMode::Debug {
            self.check_debugger(&config)?;
        }
        Ok(Plan {
            root,
            config,
            options,
            args,
            url,
            env,
        })
    }

    /// Creates the app record and runs the plan on it.
    fn execute_plan(&self, plan: Plan, mode: RunMode) -> RunOutcome {
        let id = new_app_id();
        let folder = plan.root.to_string_lossy().to_string();
        let status = if plan.config.base.kind == ConfigKind::Net && plan.config.project.is_some() {
            AppStatus::Building
        } else {
            AppStatus::Starting
        };
        let app = RunApp {
            id: id.clone(),
            config_id: plan.config.base.id.clone(),
            folder: folder.clone(),
            name: plan.config.base.app.clone(),
            kind: plan.config.base.kind,
            mode,
            status,
            url: plan.url.clone(),
            started_at: io::now_ms(),
            pid: None,
            session_id: None,
            exit_code: None,
            restart_needed: false,
        };
        let options = plan.options.clone();
        let config = plan.config.clone();
        self.inner.with_apps(|apps, events| {
            prune_finished(apps);
            apps.push(Rec::new(app, config, options));
            events.push(apps_event(apps));
        });
        match self.execute(&id, &plan, mode) {
            Ok(outcome) => outcome,
            Err(message) => {
                self.abort(&id);
                let shown = if mode == RunMode::Debug {
                    explain_debug_error(&message)
                } else {
                    message
                };
                RunOutcome::Error(shown)
            }
        }
    }

    fn execute(&self, id: &str, plan: &Plan, mode: RunMode) -> Result<RunOutcome, String> {
        let project = plan.config.project.clone();
        match (mode, project) {
            (RunMode::Debug, _) => self.debug_start(id, plan),
            (RunMode::Hot, Some(project)) => self.hot_start(id, plan, &project),
            (_, project) => {
                let mut args = plan.args.clone();
                if let (ConfigKind::Net, Some(project)) = (plan.config.base.kind, project) {
                    if args.starts_with("run") && !args.contains("--no-build") {
                        let Some(problems) = self.lane_build(id, &plan.root, &project) else {
                            return Ok(self.stopped_early(id));
                        };
                        if has_errors(&problems) {
                            return Ok(self.fail_build(id, problems));
                        }
                        args = args.replacen("run", "run --no-build", 1);
                    }
                }
                self.launch_plain(id, plan, &args)?;
                self.early_outcome(id, mode, plan)
            }
        }
    }

    fn fail_build(&self, id: &str, problems: Vec<BuildProblem>) -> RunOutcome {
        self.fail_exit(id);
        RunOutcome::BuildFailed {
            app_id: id.to_string(),
            problems,
        }
    }

    /// Marks an app failed with exit code 1 and its process finished.
    fn fail_exit(&self, id: &str) {
        self.inner.find(id, |rec, events| {
            rec.set_status(AppStatus::Failed, Some(Some(1)));
            rec.saw_exit = true;
            rec.exited.set();
            events.push(apps_event(&[]));
        });
        self.inner.publish();
    }

    fn stopped_early(&self, id: &str) -> RunOutcome {
        self.inner.find(id, |rec, _| {
            rec.lane = None;
            rec.finish(AppStatus::Exited, None);
        });
        self.inner.publish();
        RunOutcome::Error("Stopped before it started.".to_string())
    }

    fn cancelled(&self, id: &str) -> bool {
        self.inner.find(id, |rec, _| rec.cancelled).unwrap_or(true)
    }

    fn set_status(&self, id: &str, status: AppStatus) {
        self.inner.find(id, |rec, _| rec.set_status(status, None));
        self.inner.publish();
    }

    fn remove(&self, id: &str) {
        self.inner.with_apps(|apps, events| {
            apps.retain(|rec| rec.app.id != id);
            events.push(apps_event(apps));
        });
    }

    fn app_of(&self, id: &str) -> Option<RunApp> {
        self.inner.find(id, |rec, _| rec.app.clone())
    }

    /// Cleans up after a start that failed: releases the lane and marks the app failed if it has not finished.
    fn abort(&self, id: &str) {
        self.inner.find(id, |rec, _| {
            rec.lane = None;
            if !rec.saw_exit {
                rec.saw_exit = true;
                rec.set_status(AppStatus::Failed, Some(None));
                rec.exited.set();
            }
        });
        self.inner.publish();
    }

    /// Saves approval of a committed configuration as it was prompted: only when the hash still matches.
    pub fn trust_config(&self, folder: &str, config_id: &str, hash: &str) -> bool {
        let Some(trust) = &self.inner.deps.trust else {
            return false;
        };
        let Ok(root) = fs::canonicalize(folder).map(dawsha_services::run_paths::plain_path) else {
            return false;
        };
        let root_text = root.to_string_lossy().to_string();
        let Ok((configs, _)) = list_configs(&root_text) else {
            return false;
        };
        let Some(config) = configs.iter().find(|item| item.base.id == config_id) else {
            return false;
        };
        if !(config.base.custom || config.needs_trust) || config_hash(&fields_of(config)) != hash {
            return false;
        }
        trust.set(&root_text, config_id, hash);
        true
    }

    /// A saved source file: debugged apps of the folder are marked as needing a restart to apply it.
    pub fn file_saved(&self, folder: &str, path: &str) {
        if !is_source_file(path) {
            return;
        }
        self.inner.with_apps(|apps, events| {
            let mut changed = false;
            for rec in apps.iter_mut() {
                if rec.app.folder == folder
                    && rec.app.mode == RunMode::Debug
                    && is_active(rec.app.status)
                    && !rec.app.restart_needed
                {
                    rec.app.restart_needed = true;
                    changed = true;
                }
            }
            if changed {
                events.push(apps_event(apps));
            }
        });
    }

    /// Output and endings from debug sessions feed the app they belong to.
    pub fn on_session_event(&self, event: &DebugEvent) {
        match event {
            DebugEvent::Output {
                app_id,
                text,
                category,
                ..
            } => self.inner.output(app_id, text, *category),
            DebugEvent::Session(snapshot) => {
                let ended = snapshot.state == crate::model::SessionState::Ended;
                let changed = self.inner.find(&snapshot.app_id, |rec, _| {
                    rec.app.session_id = Some(snapshot.id.clone());
                    if ended {
                        let code = rec.app.exit_code.unwrap_or(0);
                        rec.finish(AppStatus::Exited, Some(code));
                        true
                    } else if rec.app.status == AppStatus::Starting {
                        rec.set_status(AppStatus::Running, None);
                        true
                    } else {
                        false
                    }
                });
                if changed == Some(true) {
                    self.inner.publish();
                }
            }
            _ => {}
        }
    }

    /// Ends the process that holds a port.
    pub fn stop_port_owner(&self, pid: u32, port: u16) -> bool {
        self.inner.deps.ports.stop(pid, port)
    }

    /// Stops every app: session apps through their sessions, process apps by killing their trees.
    pub fn dispose(&self) {
        let targets: Vec<(Option<String>, Option<u32>)> = self.inner.with_apps(|apps, _| {
            apps.iter_mut()
                .filter(|rec| is_active(rec.app.status))
                .map(|rec| {
                    rec.cancelled = true;
                    (rec.app.session_id.clone(), rec.pid)
                })
                .collect()
        });
        lock(&self.inner.state).closed = true;
        for (session, pid) in targets {
            if session.is_none() {
                if let Some(pid) = pid {
                    let _ = (self.inner.deps.killer)(pid);
                }
            }
        }
    }
}

fn has_errors(problems: &[BuildProblem]) -> bool {
    problems
        .iter()
        .any(|problem| problem.severity == Severity::Error)
}
