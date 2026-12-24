//! Shell command history: save finished commands and load the project's saved commands away from the window thread.

use super::{App, Msg};
use dawsha_core::local_path::is_local;
use dawsha_store::shell_history::{ShellHistory, ShellHistoryEntry};
use iced::Task;
use std::io;
use std::path::{Path, PathBuf};

/// State for the shell history picker.
#[derive(Debug, Default)]
pub struct ShellHistoryState {
    /// Whether the picker is open.
    pub open: bool,
    /// The folder whose history is loaded.
    pub folder: Option<String>,
    /// The saved commands, newest first.
    pub entries: Option<Vec<ShellHistoryEntry>>,
    /// Whether the first read is still running.
    pub loading: bool,
    /// The newest load request; late project results are ignored.
    pub request: u64,
    /// Whether the damaged history notice was already shown this run.
    pub recovery_reported: bool,
}

/// Loads this project's history from Dawsha's data folder.
pub(super) fn load(folder: String, request: u64) -> Task<Msg> {
    let project = folder.clone();
    crate::work::perform(
        async move {
            let root = dawsha_supervisor::paths::data_dir();
            let history = ShellHistory::open(&root)
                .map_err(|error| format!("Could not read shell history: {error}"))?;
            let project = project_key(Path::new(&folder));
            Ok::<_, String>((history.list(&project), history.recovered()))
        },
        move |entries| Msg::ShellHistoryLoaded {
            folder: project,
            request,
            entries,
        },
    )
}

/// Records a command reported as finished by the shell integration.
pub(super) fn command_finished(
    _session: dawsha_core::ids::SessionId,
    command: String,
    cwd: String,
) -> Task<Msg> {
    crate::work::perform(
        async move {
            let root: PathBuf = dawsha_supervisor::paths::data_dir();
            let mut history = ShellHistory::open(&root)
                .map_err(|error| format!("Could not read shell history: {error}"))?;
            let project_id = project_key(Path::new(&cwd));
            history
                .add(&project_id, &command, &cwd, crate::services::now_millis())
                .map_err(|error| format!("Could not save shell history: {error}"))?;
            Ok::<_, String>(history.recovered())
        },
        Msg::ShellHistorySaved,
    )
}

/// The current project's folder, or the supervisor's default folder when none is selected.
pub(super) fn project_folder(app: &App) -> String {
    app.panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
        .or_else(|| app.settings.folder.clone())
        .unwrap_or_default()
}

/// Resolves a folder to its project key, grouping subfolders and linked Git worktrees together.
pub fn project_key(folder: &Path) -> String {
    project_key_with(
        folder,
        |path| path.canonicalize(),
        |path| path.is_dir(),
        |path| std::fs::read_to_string(path),
    )
}

/// [`project_key`] with the three file calls supplied by the caller.
pub fn project_key_with(
    folder: &Path,
    mut canonicalize: impl FnMut(&Path) -> io::Result<PathBuf>,
    mut is_dir: impl FnMut(&Path) -> bool,
    mut read: impl FnMut(&Path) -> io::Result<String>,
) -> String {
    let unresolved = folder.to_string_lossy().into_owned();
    if !is_local(folder) {
        return unresolved;
    }
    let folder = match canonicalize(folder) {
        Ok(resolved) if is_local(&resolved) => resolved,
        _ => return unresolved,
    };
    for ancestor in folder.ancestors() {
        let dot_git = ancestor.join(".git");
        if is_dir(&dot_git) {
            return ancestor.to_string_lossy().into_owned();
        }
        let Ok(contents) = read(&dot_git) else {
            continue;
        };
        let Some(git_dir) = contents.trim().strip_prefix("gitdir:") else {
            continue;
        };
        let git_dir = PathBuf::from(git_dir.trim());
        if !is_local(&git_dir) {
            break;
        }
        let git_dir = if git_dir.is_absolute() {
            git_dir
        } else {
            ancestor.join(git_dir)
        };
        let Ok(common) = read(&git_dir.join("commondir")) else {
            continue;
        };
        if !is_local(Path::new(common.trim())) {
            break;
        }
        let common = git_dir.join(common.trim());
        if !is_local(&common) {
            break;
        }
        if let Ok(common) = canonicalize(&common) {
            if let Some(root) = common.parent() {
                return root.to_string_lossy().into_owned();
            }
        }
    }
    folder.to_string_lossy().into_owned()
}
