//! Starting programs in new sessions: shells and agents, and finding the program to run.

use super::panes::next_size;
use super::LAUNCHERS;
use crate::app::App;
use crate::pane::Kind;
use dawsha_core::message::Message;

pub(super) fn start(app: &mut App, index: usize) {
    start_with(app, index, Vec::new());
}

/// Starts launcher `index` with `extra` arguments after the program (such as a resume flag).
pub(super) fn start_with(app: &mut App, index: usize, extra: Vec<String>) {
    let cwd = app.settings.folder.clone().unwrap_or_default();
    spawn_launcher(app, index, extra, cwd);
}

/// Starts a launcher with the protocol correlation ID for the pending Ask agent question.
pub(super) fn start_for_ask(app: &mut App, index: usize, request: u64) {
    let cwd = app.settings.folder.clone().unwrap_or_default();
    let Some((kind, var, default)) = LAUNCHERS.get(index).copied() else {
        app.ask_prompt = None;
        app.ask_request = None;
        app.ask_launching = false;
        app.ask_session = None;
        app.ask_wait = None;
        app.ask_folder = None;
        app.status = "That agent could not be started.".into();
        return;
    };
    let configured = std::env::var(var)
        .ok()
        .filter(|program| !program.is_empty());
    let program = match kind {
        Kind::Shell => configured
            .or_else(|| app.settings.shell.clone())
            .unwrap_or_else(default_shell),
        _ => configured.unwrap_or_else(|| default.to_string()),
    };
    let (cols, rows) = next_size(app);
    let (program, args) = match kind {
        Kind::Shell => (program, Vec::new()),
        _ => ("cmd.exe".to_string(), vec!["/k".into(), program]),
    };
    app.send(Message::SpawnAsk {
        request,
        program,
        args,
        cols,
        rows,
        cwd,
    });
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
