//! The Missions engine as the window runs it: the store in the native data folder, the permit that checks the recent folders,
//! the worker CLIs and the verifier, plus the list read and the New mission save. Every function here does file or process
//! work and is called from a background task, never from the window's thread.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dawsha_missions::engine::{MissionEngine, Permission, Permit, RunnerExecutor, ShellVerifier};
use dawsha_missions::inventory::{read_inventory, ProjectRef};
use dawsha_missions::paths::same_location;
use dawsha_missions::planning::{analyze, screen_text, source_text};
use dawsha_missions::provider::CliWorkers;
use dawsha_missions::quota::LimitStore;
use dawsha_missions::workers::{resolve_workers, worker_preset, Role};
use dawsha_missions::{validate_plan, MissionStore, MissionTask, Phase, Worker, AGENTS};

use super::wizard::{agent_workers, plan_for, validate, WizardDraft};
use super::{Engine, Loaded};

/// The folder under the native data folder where the mission store lives, as Electron keeps it under its profile.
pub const MISSIONS_FOLDER: &str = "missions";
/// The mission store's file name.
pub const STORE_FILE: &str = "missions.sqlite";

/// The folder the mission store and its scratch checkouts live in.
pub fn missions_dir() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join(MISSIONS_FOLDER)
}

/// Lets a worker take a task only when its preset matches and the task's project is one of the recent folders.
pub struct RecentPermit {
    /// The recent folders, kept current by the window.
    pub folders: Arc<Mutex<Vec<String>>>,
}

impl Permit for RecentPermit {
    fn permit(&self, worker: &Worker, task: &MissionTask, phase: Phase) -> Option<Permission> {
        let preset = worker_preset(&worker.id, Some(&worker.provider))?;
        if phase == Phase::Work && preset.role == Role::Review {
            return None;
        }
        if worker.model.as_deref().unwrap_or("") != preset.model {
            return None;
        }
        let folders = self.folders.lock().ok()?;
        let known = folders
            .iter()
            .any(|folder| same_location(Path::new(folder), Path::new(&task.repo)));
        known.then(|| Permission {
            instructions: preset.instructions.into(),
            model: preset.model.into(),
        })
    }
}

/// Finds a program by name on a PATH value. On Windows the name gets `.exe`; npm `.cmd` shims are not followed.
pub fn find_on_path(name: &str, path: &OsStr, windows: bool) -> Option<PathBuf> {
    let file = if windows {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(path)
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

/// The worker CLI for a worker's provider, found on PATH. Only the three agent providers are ever looked up.
fn locate_worker(worker: &Worker) -> Result<PathBuf, String> {
    if !AGENTS.contains(&worker.provider.as_str()) {
        return Err("Choose Claude, Codex or Antigravity.".into());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    find_on_path(&worker.provider, &path, cfg!(windows)).ok_or_else(|| {
        format!(
            "Could not find the {} command on this computer.",
            worker.provider
        )
    })
}

/// Starts the engine over the store in `root`. No quota reading is known yet, so no worker starts until one is.
pub fn start(root: &Path, folders: Arc<Mutex<Vec<String>>>) -> Result<MissionEngine, String> {
    std::fs::create_dir_all(root)
        .map_err(|e| format!("Could not create the missions folder: {e}"))?;
    let store = MissionStore::open(&root.join(STORE_FILE))?;
    let codex_home = dawsha_agents::scan::codex_home()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let provider = CliWorkers {
        locate: Box::new(locate_worker),
        codex_home,
        lookup: Box::new(|name: &str| std::env::var(name).ok()),
    };
    MissionEngine::new(
        store,
        root.to_path_buf(),
        Box::new(LimitStore::new),
        Arc::new(RecentPermit { folders }),
        Arc::new(RunnerExecutor {
            provider: Arc::new(provider),
        }),
        Arc::new(ShellVerifier),
    )
}

/// The engine already started, or a new one started now.
pub fn ensure(
    existing: Option<Engine>,
    root: &Path,
    folders: Arc<Mutex<Vec<String>>>,
) -> Result<Engine, String> {
    match existing {
        Some(engine) => Ok(engine),
        None => start(root, folders).map(|engine| Engine(Arc::new(engine))),
    }
}

/// Reads the missions through the engine, starting it first when no read has yet.
pub fn load(
    existing: Option<Engine>,
    root: &Path,
    folders: Arc<Mutex<Vec<String>>>,
) -> Result<Loaded, String> {
    let engine = ensure(existing, root, folders)?;
    let missions = engine.0.list()?;
    Ok(Loaded { engine, missions })
}

/// Saves a New mission draft as a draft plan, the way the Electron save does: the repository is read again, the goal is
/// planned against its files, the workers are resolved and the plan is validated and stored. Nothing starts.
pub fn create_draft(
    existing: Option<Engine>,
    root: &Path,
    folders: Arc<Mutex<Vec<String>>>,
    recent: &[String],
    draft: &WizardDraft,
) -> Result<(Engine, String), String> {
    validate(draft, recent)?;
    let engine = ensure(existing, root, folders)?;
    let folder = draft.folder.clone().unwrap_or_default();
    let project = ProjectRef {
        id: folder.clone(),
        folder: PathBuf::from(&folder),
    };
    let inventory = read_inventory(&[project], &folder)?;
    let source = source_text(&draft.goal)?;
    let analysis = analyze(&source, std::slice::from_ref(&inventory))?;
    let workers = resolve_workers(&agent_workers(&draft.agent)?, false)?;
    let plan = plan_for(
        analysis,
        &inventory.root,
        &inventory.head,
        workers,
        draft.cap,
    );
    validate_plan(&plan)?;
    let json = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
    screen_text(&json)?;
    let mut store = MissionStore::open(&root.join(STORE_FILE))?;
    let id = store.create(plan)?;
    Ok((engine, id))
}
