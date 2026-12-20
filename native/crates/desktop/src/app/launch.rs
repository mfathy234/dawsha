//! Starting programs in new sessions: shells and agents, and finding the program to run.

use super::panes::next_size;
use super::LAUNCHERS;
use crate::app::App;
use crate::pane::Kind;
use crate::worktree_launch::{create_worktree, short_id, started_text, NO_FOLDER};
use dawsha_core::message::Message;
use dawsha_workspace::SessionWorktree;
use std::time::SystemTime;

pub(super) fn start(app: &mut App, index: usize) {
    start_with(app, index, Vec::new());
}

/// Starts launcher `index` with `extra` arguments after the program (such as a resume flag).
pub(super) fn start_with(app: &mut App, index: usize, extra: Vec<String>) {
    let cwd = app.settings.folder.clone().unwrap_or_default();
    spawn_launcher(app, index, extra, cwd);
}

/// Starts launcher `index` in `cwd`, with `extra` arguments after the program.
pub(super) fn spawn_launcher(app: &mut App, index: usize, extra: Vec<String>, cwd: String) {
    let Some((kind, var, default)) = LAUNCHERS.get(index).copied() else {
        return;
    };
    let configured = std::env::var(var).ok().filter(|p| !p.is_empty());
    let program = match kind {
        Kind::Shell => configured
            .or_else(|| app.settings.shell.clone())
            .unwrap_or_else(default_shell),
        _ => configured.unwrap_or_else(|| default.to_string()),
    };
    let (cols, rows) = next_size(app);
    let (program, args) = match kind {
        Kind::Shell => (program, extra),
        // Agents are npm scripts or .cmd files on Windows; cmd.exe finds and runs either.
        _ => (
            "cmd.exe".to_string(),
            ["/k".to_string(), program]
                .into_iter()
                .chain(extra)
                .collect(),
        ),
    };
    app.send(Message::Spawn {
        program,
        args,
        cols,
        rows,
        cwd,
    });
}

/// A real program file. The Microsoft Store puts empty placeholder files (app execution aliases)
/// on PATH for apps that are not installed, such as `pwsh.exe`; those cannot be started.
pub fn is_program(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// PowerShell 7 when it is installed, otherwise the Windows PowerShell every Windows has.
fn default_shell() -> String {
    let on_path = |exe: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| is_program(&d.join(exe))))
    };
    if on_path("pwsh.exe") {
        "pwsh.exe".into()
    } else {
        "powershell.exe".into()
    }
}

/// Makes a new worktree of the chosen folder off the window's thread; the agent starts in it once it is made.
pub(super) fn start_in_worktree(app: &mut App, index: usize) -> iced::Task<crate::app::Msg> {
    let Some(folder) = app
        .settings
        .folder
        .clone()
        .filter(|folder| !folder.is_empty())
    else {
        app.status = NO_FOLDER.to_string();
        return iced::Task::none();
    };
    let short = short_id(SystemTime::now());
    iced::Task::perform(
        async move { create_worktree(&folder, &short) },
        move |result| crate::app::Msg::WorktreeMade(index, result),
    )
}

/// The worktree is made: the agent starts in its folder, or the reason it could not be made is shown.
pub(super) fn worktree_made(app: &mut App, index: usize, result: Result<SessionWorktree, String>) {
    match result {
        Ok(made) => {
            app.status = started_text(&made.branch);
            spawn_launcher(app, index, Vec::new(), made.path);
        }
        Err(error) => app.status = error,
    }
}
