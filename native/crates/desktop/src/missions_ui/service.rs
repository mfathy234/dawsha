//! The Missions engine as the window runs it: the store in the native data folder, the permit that checks the recent folders,
//! the worker CLIs and the verifier, plus the list read and the New mission save. Every function here does file or process
//! work and is called from a background task, never from the window's thread.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use dawsha_missions::engine::{MissionEngine, Permission, Permit, RunnerExecutor, ShellVerifier};
use dawsha_missions::inventory::{read_inventory, ProjectRef};
use dawsha_missions::paths::same_location;
use dawsha_missions::planning::screen_text;
use dawsha_missions::provider::CliWorkers;
use dawsha_missions::store::now_ms;
use dawsha_missions::workers::{resolve_workers, worker_preset, Role};
use dawsha_missions::{validate_plan, MissionStore, MissionTask, Phase, Plan, Worker};

use super::locator::{locate, override_var, search_from_env};
use super::quota::{snapshot, Readings};
use super::wizard::{agent_workers, inspect_repositories, plan_for, validate, WizardDraft};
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

/// The worker CLI for a worker's provider: the override the window honours, else the native program on PATH or in the
/// installer folders. Shims are never run.
fn locate_worker(worker: &Worker) -> Result<PathBuf, String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    let lookup = |name: &str| std::env::var(name).ok();
    let search = search_from_env(&path, &lookup, home.as_deref());
    let override_value = override_var(&worker.provider).and_then(lookup);
    locate(&worker.provider, override_value.as_deref(), &search)
}

/// Starts the engine over the store in `root`. Workers start only on a fresh quota reading from `readings`, as in Electron.
pub fn start(
    root: &Path,
    folders: Arc<Mutex<Vec<String>>>,
    readings: &Readings,
) -> Result<MissionEngine, String> {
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
        Box::new({
            let readings = readings.clone();
            move || snapshot(&readings)
        }),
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
    readings: &Readings,
) -> Result<Engine, String> {
    match existing {
        Some(engine) => Ok(engine),
        None => start(root, folders, readings).map(|engine| Engine(Arc::new(engine))),
    }
}

/// Reads the missions through the engine, starting it first when no read has yet. The read also lets the engine dispatch, so a
/// worker starts once a fresh quota reading is there.
pub fn load(
    existing: Option<Engine>,
    root: &Path,
    folders: Arc<Mutex<Vec<String>>>,
    readings: &Readings,
) -> Result<Loaded, String> {
    let engine = ensure(existing, root, folders, readings)?;
    engine.0.tick();
    let missions = engine.0.list()?;
    Ok(Loaded { engine, missions })
}

/// Saves a New mission draft as a draft plan, the way the Electron save does: the repository is read again, the goal is
/// planned against its files, the workers are resolved and the plan is validated and stored. Nothing starts.
pub fn create_draft(
    existing: Option<Engine>,
    root: &Path,
    folders: Arc<Mutex<Vec<String>>>,
    readings: &Readings,
    recent: &[String],
    draft: &WizardDraft,
) -> Result<(Engine, String), String> {
    validate(draft, recent)?;
    let engine = ensure(existing, root, folders, readings)?;
    let plan = draft_plan(draft)?;
    let mut store = MissionStore::open(&root.join(STORE_FILE))?;
    let id = store.create(plan)?;
    Ok((engine, id))
}

/// Saves an edited mission as a new plan for the same mission, the way the Electron save does: the plan is made from the goal
/// as `create_draft` makes it, then stored over the mission's current revision. Nothing starts.
pub fn replan_draft(
    existing: Option<Engine>,
    root: &Path,
    folders: Arc<Mutex<Vec<String>>>,
    readings: &Readings,
    recent: &[String],
    draft: &WizardDraft,
    mission: (&str, i64),
) -> Result<(Engine, String), String> {
    validate(draft, recent)?;
    let engine = ensure(existing, root, folders, readings)?;
    let plan = draft_plan(draft)?;
    let mut store = MissionStore::open(&root.join(STORE_FILE))?;
    store.replan(mission.0, mission.1, plan)?;
    Ok((engine, mission.0.to_string()))
}

/// The plan a draft makes: its goal is read against its repository, the workers are resolved and the plan is validated.
fn draft_plan(draft: &WizardDraft) -> Result<Plan, String> {
    let selected = if draft.repositories.is_empty() {
        draft.folder.iter().cloned().collect::<Vec<_>>()
    } else {
        draft.repositories.clone()
    };
    let projects: Vec<ProjectRef> = selected
        .iter()
        .map(|folder| ProjectRef {
            id: folder.clone(),
            folder: PathBuf::from(folder),
        })
        .collect();
    let inventory: Vec<_> = projects
        .iter()
        .map(|project| read_inventory(std::slice::from_ref(project), &project.id))
        .collect::<Result<_, _>>()?;
    let analysis = inspect_repositories(draft, &selected)?;
    let workers = resolve_workers(&agent_workers(&draft.agent)?, false)?;
    let mut plan = plan_for(
        analysis,
        inventory
            .first()
            .map(|repo| repo.root.as_str())
            .unwrap_or_default(),
        inventory
            .first()
            .map(|repo| repo.head.as_str())
            .unwrap_or_default(),
        workers,
        draft.cap,
    );
    plan.bases = Some(
        inventory
            .iter()
            .map(|repo| (repo.root.clone(), repo.head.clone()))
            .collect::<BTreeMap<_, _>>(),
    );
    validate_plan(&plan)?;
    let json = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
    screen_text(&json)?;
    Ok(plan)
}

/// Records a merged task in the store, after its merge has reached git. The merge itself is already done when this runs.
pub fn record_merge(root: &Path, mission_id: &str, task_id: &str) -> Result<(), String> {
    let mut store = MissionStore::open(&root.join(STORE_FILE))?;
    store.merged(mission_id, task_id, now_ms())
}
