//! Session recording for the supervisor: the recorder that writes open sessions, the folder they go to, and the
//! list and delete a window asks for. Recording is off until a window turns it on; sessions started after that
//! are recorded, as in the Electron app.

use crate::session::SpawnSpec;
use dawsha_core::ids::SessionId;
use dawsha_core::recording::RecordingEntry;
use dawsha_recordings::limits::Limits;
use dawsha_recordings::{Clock, Recorder, RecordingStart, RecordingStore, Size, SystemClock};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const LIMITS_EVERY: Duration = Duration::from_secs(30);
const SWEEP_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// The clean-up of old recordings: at start, once a day and when the person changes a limit.
#[derive(Default)]
pub struct Sweep {
    read_at: Option<Instant>,
    ran: Option<(Instant, Limits)>,
}

impl Sweep {
    /// Reads the chosen limits now and then, and cleans up off the session loop when due.
    pub fn tick(&mut self, folder: &Path, recorder: &Recorder) {
        if self.read_at.is_some_and(|at| at.elapsed() < LIMITS_EVERY) {
            return;
        }
        self.read_at = Some(Instant::now());
        let limits = Limits::read_from(&crate::paths::data_dir().join("settings.json"));
        let due = self
            .ran
            .is_none_or(|(at, ran)| ran != limits || at.elapsed() >= SWEEP_EVERY);
        if !due {
            return;
        }
        self.ran = Some((Instant::now(), limits));
        if !limits.any() {
            return;
        }
        let folder = folder.to_path_buf();
        let live = recorder.active_ids();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_millis()).ok())
            .unwrap_or(0);
        std::thread::spawn(move || {
            dawsha_recordings::limits::clean(&folder, now, limits, &live);
        });
    }
}

/// The Electron recordings folder, so the native app lists the same files as Electron does.
pub fn default_folder() -> PathBuf {
    dawsha_recordings::paths::recordings_dir()
}

/// A recorder that writes into `root` with the system clock. It records nothing until it is enabled.
pub fn new_recorder(root: PathBuf) -> Recorder {
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
    Recorder::new(root, clock)
}

/// The recorder's name for a session.
pub fn key(session: SessionId) -> String {
    session.0.to_string()
}

/// The agent a tab runs, named from its program as Electron names it: `claude`, `codex`, `agy` or `shell`. An agent
/// installed as a script runs through `cmd.exe /c`; a `/k` tab stays open after its command, so it is a shell.
pub fn agent_for(spec: &SpawnSpec) -> String {
    let stem = |program: &str| {
        Path::new(program)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let mut stem_of_program = stem(&spec.program);
    if stem_of_program == "cmd" && !spec.args.iter().any(|arg| arg.eq_ignore_ascii_case("/k")) {
        stem_of_program = spec
            .args
            .iter()
            .find(|arg| !arg.starts_with('/') && arg.as_str() != "call")
            .map_or(stem_of_program, |script| stem(script));
    }
    let stem = stem_of_program;
    match stem.as_str() {
        "claude" | "codex" | "agy" => stem,
        _ => "shell".to_string(),
    }
}

/// What a session is called until the person names it.
fn agent_title(agent: &str) -> &'static str {
    match agent {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "agy" => "Antigravity",
        _ => "Shell",
    }
}

/// Logs a recorder error. Recording must never stop a session, so the error goes no further.
pub fn note(result: io::Result<()>) {
    if let Err(e) = result {
        crate::paths::log(&format!("recording failed: {e}"));
    }
}

/// Starts recording a session that was just spawned. Does nothing while recording is off.
pub fn start(recorder: &mut Recorder, session: SessionId, spec: &SpawnSpec, cwd: &str) {
    let agent = agent_for(spec);
    let settings = crate::paths::data_dir().join("settings.json");
    let project = dawsha_recordings::projects::holding(&settings, cwd);
    let (project_id, project_name) = project.map_or((None, String::new()), |p| (Some(p.0), p.1));
    let info = RecordingStart {
        project_id,
        project_name,
        title: agent_title(&agent).to_string(),
        agent,
        cwd: cwd.to_string(),
    };
    let size = Size {
        cols: u32::from(spec.cols),
        rows: u32::from(spec.rows),
    };
    note(recorder.start(&key(session), info, size).map(|_| ()));
}

/// The recordings in `folder`, newest first.
pub fn list(folder: &Path, live: &HashSet<String>) -> Vec<RecordingEntry> {
    RecordingStore::new(folder.to_path_buf())
        .list(live)
        .into_iter()
        .map(|listed| RecordingEntry {
            id: listed.meta.id,
            title: listed.meta.title,
            project_name: listed.meta.project_name,
            agent: listed.meta.agent,
            cwd: listed.meta.cwd,
            started_at: listed.meta.started_at,
            ended_at: listed.meta.ended_at,
            bytes: listed.bytes,
            live: listed.live,
        })
        .collect()
}

/// Deletes the named recordings from `folder`, skipping those still being written. Returns how many went.
pub fn delete(folder: &Path, live: &HashSet<String>, ids: &[String]) -> u32 {
    let closed: Vec<String> = ids
        .iter()
        .filter(|id| !live.contains(*id))
        .cloned()
        .collect();
    u32::try_from(RecordingStore::new(folder.to_path_buf()).remove(&closed)).unwrap_or(u32::MAX)
}
