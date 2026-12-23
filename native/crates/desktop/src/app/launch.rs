//! Starting programs in new sessions: shells and agents, and finding the program to run.

use super::panes::next_size;
use super::LAUNCHERS;
use crate::app::App;
use crate::pane::Kind;
use dawsha_core::message::Message;

pub(super) fn start(app: &mut App, index: usize) {
    start_with(app, index, Vec::new());
}

/// Starts the named agent launcher without depending on its position in the top-bar list.
pub(super) fn start_kind(app: &mut App, kind: Kind) {
    if let Some(index) = super::LAUNCHERS
        .iter()
        .position(|(candidate, _, _)| *candidate == kind)
    {
        start(app, index);
    }
}

/// Starts launcher `index` with `extra` arguments after the program (such as a resume flag).
pub(super) fn start_with(app: &mut App, index: usize, extra: Vec<String>) {
    let cwd = app.settings.folder.clone().unwrap_or_default();
    spawn_launcher(app, index, extra, cwd);
}

/// Starts launcher `index` in `cwd`, with `extra` arguments after the program.
/// Returns the command as the supervisor names it, or None when there is no such launcher.
pub(super) fn spawn_launcher(
    app: &mut App,
    index: usize,
    extra: Vec<String>,
    cwd: String,
) -> Option<String> {
    spawn_request(app, index, extra, cwd, None)
}

/// As [`spawn_launcher`]; with a request id the supervisor also says which session answered it.
pub(super) fn spawn_request(
    app: &mut App,
    index: usize,
    extra: Vec<String>,
    cwd: String,
    request: Option<u64>,
) -> Option<String> {
    spawn(app, index, extra, cwd, request, None)
}

/// Starts a launcher at the size a phone asked for.
pub(super) fn spawn_launcher_sized(
    app: &mut App,
    index: usize,
    extra: Vec<String>,
    cwd: String,
    size: Option<(u16, u16)>,
) -> Option<String> {
    spawn(app, index, extra, cwd, None, size)
}

fn spawn(
    app: &mut App,
    index: usize,
    mut extra: Vec<String>,
    cwd: String,
    request: Option<u64>,
    size: Option<(u16, u16)>,
) -> Option<String> {
    let (kind, var, default) = LAUNCHERS.get(index).copied()?;
    if app.settings.mission_agent_access {
        if let Some(entry) = &app.mcp_entry {
            extra.extend(crate::mcp_attach::args(entry, kind));
        }
    }
    extra.extend(app.http_agents.start_args(app.settings.http.access, kind));
    let configured = std::env::var(var).ok().filter(|p| !p.is_empty());
    let over = super::start_flow::take_override(app, &cwd, kind);
    let mut access = app.settings.full_access;
    if over.as_ref().is_some_and(|over| over.full_access) {
        access.set(kind, true);
    }
    // A command put in place of the agent gets no flags of ours, as in Electron.
    if configured.is_none() {
        crate::settings_start::add_full_access(&mut extra, kind, access);
    }
    let program = match kind {
        Kind::Shell => configured
            .or_else(|| app.settings.shell.clone())
            .unwrap_or_else(default_shell),
        // The path from Settings, when it still names a program.
        Kind::Antigravity => configured.unwrap_or_else(|| {
            let saved = &app.settings.more.agy_path;
            if is_program(std::path::Path::new(saved)) {
                saved.clone()
            } else {
                default.to_string()
            }
        }),
        _ => configured.unwrap_or_else(|| default.to_string()),
    };
    let (cols, rows) = size.unwrap_or_else(|| next_size(app));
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
    let command = std::iter::once(program.as_str())
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    if request.is_none() {
        super::quiet::starting(app, kind, over.and_then(|over| over.chat));
    }
    app.send(match request {
        Some(request) => Message::SpawnAsk {
            request,
            program,
            args,
            cols,
            rows,
            cwd,
        },
        None => Message::Spawn {
            program,
            args,
            cols,
            rows,
            cwd,
        },
    });
    Some(command)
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

/// A new shell tab that runs `words` and stays open. The words are Dawsha's own commands, never typed text.
/// It starts in the home folder: `cmd.exe` looks in its own folder first, so a project's `npm.cmd` could run instead.
pub(super) fn spawn_shell_command(app: &mut App, words: Vec<String>) {
    let (cols, rows) = next_size(app);
    let Some(cwd) = std::env::var_os("USERPROFILE").and_then(|home| home.into_string().ok()) else {
        app.status = "Could not find the home folder, so nothing was run.".to_string();
        return;
    };
    app.send(Message::Spawn {
        program: "cmd.exe".to_string(),
        args: std::iter::once("/k".to_string()).chain(words).collect(),
        cols,
        rows,
        cwd,
    });
}
