//! The runs and the rules on disk, in the app's own data folder: one JSON file per run. A damaged file is set aside and
//! reported, never overwritten.

use crate::factory::{is_picture, Finding, Shot, Weed, ROUNDS_MAX, SHOTS_MAX, WEEDS_MAX};
use crate::flow::check_agent;
use crate::model::{Run, Task};
use crate::paths;
use crate::rules::Rules;
use crate::steps::{is_commit, FINDINGS_MAX, WEED_FILES};
use dawsha_core::local_path::is_local;
use std::fs;
use std::path::{Path, PathBuf};

const RULES_FILE: &str = "rules.json";
const FILE_MAX: u64 = 4 * 1024 * 1024;
/// The most runs read back.
const RUNS_MAX: usize = 100;
/// The most characters kept of a line and of a longer text an agent wrote.
const TEXT_MAX: usize = 300;
const LONG_MAX: usize = 1_200;

#[derive(Debug, Clone)]
pub struct Store {
    folder: PathBuf,
}

/// What was on disk, and the files that could not be read.
#[derive(Debug, Clone, Default)]
pub struct Loaded {
    pub runs: Vec<Run>,
    pub rules: Rules,
    pub problems: Vec<String>,
}

fn safe_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A branch name git cannot read as an option or a range.
fn branch(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('-')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-/".contains(c))
}

fn short(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// A picture's id as far as it is one Dawsha made.
fn picture(id: &str) -> String {
    Some(id)
        .filter(|id| is_picture(id))
        .unwrap_or_default()
        .to_string()
}

fn shots(task: &Task) -> Vec<Shot> {
    let skip = task.shots.len().saturating_sub(SHOTS_MAX);
    task.shots
        .iter()
        .skip(skip)
        .map(|shot| Shot {
            title: short(&shot.title, TEXT_MAX),
            note: short(&shot.note, TEXT_MAX),
            picture: picture(&shot.picture),
            ..shot.clone()
        })
        .collect()
}

fn findings(run: &Run) -> Vec<Finding> {
    let task = |id: &Option<String>| id.clone().filter(|id| safe_id(id));
    run.findings
        .iter()
        .filter(|finding| safe_id(&finding.id))
        .take(FINDINGS_MAX)
        .map(|finding| Finding {
            title: short(&finding.title, TEXT_MAX),
            what: short(&finding.what, LONG_MAX),
            steps: short(&finding.steps, LONG_MAX),
            picture: finding.picture.clone().filter(|id| is_picture(id)),
            about: task(&finding.about),
            fix: task(&finding.fix),
            check: finding.check.as_deref().map(|line| short(line, TEXT_MAX)),
            ..finding.clone()
        })
        .collect()
}

fn weeds(run: &Run) -> Vec<Weed> {
    run.weeds
        .iter()
        .filter(|weed| safe_id(&weed.id) && is_commit(&weed.commit))
        .take(WEEDS_MAX)
        .map(|weed| Weed {
            title: short(&weed.title, TEXT_MAX),
            files: weed
                .files
                .iter()
                .take(WEED_FILES)
                .filter_map(|file| paths::clean(file))
                .collect(),
            ..weed.clone()
        })
        .collect()
}

/// A run read back keeps only what the rules of a plan would let in.
fn sanitized(run: Run) -> Option<Run> {
    let local = |path: &str| is_local(Path::new(path));
    let agents = [&run.planner, &run.small, &run.hard];
    if !safe_id(&run.id)
        || run.project.is_empty()
        || !local(&run.project)
        || !branch(&run.branch)
        || agents.iter().any(|agent| check_agent(agent).is_err())
    {
        return None;
    }
    let tasks = run
        .tasks
        .iter()
        .filter(|task| safe_id(&task.id))
        .map(|task| Task {
            may_change: task
                .may_change
                .iter()
                .filter_map(|p| paths::clean(p))
                .collect(),
            worktree: task.worktree.clone().filter(|w| local(w)),
            branch: task.branch.clone().filter(|b| branch(b)),
            agent: if check_agent(&task.agent).is_ok() {
                task.agent.clone()
            } else {
                run.planner.clone()
            },
            shots: shots(task),
            ..task.clone()
        })
        .collect();
    Some(Run {
        tasks,
        round: run.round.min(ROUNDS_MAX),
        findings: findings(&run),
        weeds: weeds(&run),
        ..run
    })
}

/// Where a picture of a run is kept: `shots/<run>/<id>.jpg` in the Orchestrator's folder. None unless both names are
/// ones Dawsha made, so nothing an agent wrote ever becomes part of a path.
pub fn shot_file(folder: &Path, run: &str, id: &str) -> Option<PathBuf> {
    (safe_id(run) && is_picture(id)).then(|| shots_folder(folder, run).join(format!("{id}.jpg")))
}

fn shots_folder(folder: &Path, run: &str) -> PathBuf {
    folder.join("shots").join(run)
}

/// Takes the pictures of a run off the disk. Reads and writes the disk: never on the window's thread.
pub fn remove_shots(folder: &Path, run: &str) -> Result<(), String> {
    if !safe_id(run) {
        return Ok(());
    }
    match fs::remove_dir_all(shots_folder(folder, run)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("Could not remove the run's pictures: {error}"))
        }
        _ => Ok(()),
    }
}

impl Store {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn write(&self, name: &str, text: &str) -> Result<(), String> {
        let file = self.folder.join(name);
        let temp = self
            .folder
            .join(format!("{name}.{}.tmp", std::process::id()));
        fs::create_dir_all(&self.folder)
            .and_then(|()| fs::write(&temp, text))
            .and_then(|()| fs::rename(&temp, &file))
            .map_err(|error| format!("Could not save the Orchestrator's work: {error}"))
    }

    pub fn save(&self, run: &Run) -> Result<(), String> {
        if !safe_id(&run.id) {
            return Err("Could not save the Orchestrator's work.".into());
        }
        let text = serde_json::to_string_pretty(run).map_err(|error| error.to_string())?;
        self.write(&format!("run-{}.json", run.id), &text)
    }

    pub fn save_rules(&self, rules: &Rules) -> Result<(), String> {
        let text = serde_json::to_string_pretty(rules).map_err(|error| error.to_string())?;
        self.write(RULES_FILE, &text)
    }

    pub fn remove(&self, id: &str) -> Result<(), String> {
        if !safe_id(id) {
            return Ok(());
        }
        match fs::remove_file(self.folder.join(format!("run-{id}.json"))) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Could not remove the run: {error}"))
            }
            _ => Ok(()),
        }
    }

    fn read<T: serde::de::DeserializeOwned>(&self, file: &Path) -> Option<T> {
        let small = fs::metadata(file).is_ok_and(|m| m.len() <= FILE_MAX);
        small
            .then(|| fs::read(file).ok())
            .flatten()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
    }

    /// Renames a file that cannot be read, to a name nothing holds.
    fn set_aside(&self, file: &Path, problems: &mut Vec<String>) {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let free = (1..100)
            .map(|n| self.folder.join(format!("{name}.damaged-{n}")))
            .find(|path| !path.exists());
        let kept = free.is_some_and(|free| fs::rename(file, free).is_ok());
        problems.push(if kept {
            format!("{name} is damaged. It was set aside in the Orchestrator's folder.")
        } else {
            format!("{name} is damaged and could not be set aside.")
        });
    }

    pub fn load(&self) -> Loaded {
        let mut loaded = Loaded::default();
        let rules = self.folder.join(RULES_FILE);
        if rules.exists() {
            match self.read(&rules) {
                Some(found) => loaded.rules = found,
                None => self.set_aside(&rules, &mut loaded.problems),
            }
        }
        let files = fs::read_dir(&self.folder)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                name.starts_with("run-") && name.ends_with(".json")
            });
        for file in files {
            match self.read::<Run>(&file).and_then(sanitized) {
                Some(run) => loaded.runs.push(run),
                None => self.set_aside(&file, &mut loaded.problems),
            }
        }
        loaded
            .runs
            .sort_by(|a, b| (a.created, &a.id).cmp(&(b.created, &b.id)));
        let skip = loaded.runs.len().saturating_sub(RUNS_MAX);
        loaded.runs.drain(..skip);
        loaded
    }
}

/// A new run's id.
pub fn new_id() -> String {
    uuid::Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(12)
        .collect()
}

/// The file of a kept picture of `run` in the store's `folder`, when both names are ones Dawsha made and it is there.
pub fn shot_file(folder: &Path, run: &str, id: &str) -> Option<PathBuf> {
    if !safe_id(run) || !crate::factory::is_picture(id) || !is_local(folder) {
        return None;
    }
    let file = folder.join("shots").join(run).join(format!("{id}.jpg"));
    file.is_file().then_some(file)
}
