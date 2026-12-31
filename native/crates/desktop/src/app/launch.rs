//! Starting programs in new sessions: shells and agents, and finding the program to run.

use super::panes::next_size;
use super::LAUNCHERS;
use crate::agent_program;
use crate::app::App;
use crate::pane::Kind;
use crate::worktree_setup::{Account, Opening};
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
/// Returns the command as the supervisor names it, or None when there is no such launcher or its program was not found.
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
    spawn(app, index, extra, cwd, request, None, Opening::default())
}

/// As [`spawn_request`] on a chosen Claude account, without the full access flag when `capped`, whatever the settings say.
pub(super) fn spawn_capped(
    app: &mut App,
    index: usize,
    extra: Vec<String>,
    cwd: String,
    request: Option<u64>,
    capped: bool,
    account: Account,
) -> Option<String> {
    let opening = Opening {
        capped,
        account,
        ..Opening::default()
    };
    spawn(app, index, extra, cwd, request, None, opening)
}

/// Starts launcher `index` in `cwd` the way one dialog asked, for this launch only.
pub(super) fn spawn_opening(app: &mut App, index: usize, cwd: String, opening: Opening) {
    let args = &mut app.start.args;
    let asked = args.iter().position(|(folder, _)| *folder == cwd);
    let extra = asked.map(|at| args.remove(at).1).unwrap_or_default();
    spawn(app, index, extra, cwd, None, None, opening);
}

/// Starts a launcher at the size a phone asked for.
pub(super) fn spawn_launcher_sized(
    app: &mut App,
    index: usize,
    extra: Vec<String>,
    cwd: String,
    size: Option<(u16, u16)>,
) -> Option<String> {
    spawn(app, index, extra, cwd, None, size, Opening::default())
}

fn spawn(
    app: &mut App,
    index: usize,
    mut extra: Vec<String>,
    cwd: String,
    request: Option<u64>,
    size: Option<(u16, u16)>,
    opening: Opening,
) -> Option<String> {
    let (kind, var, default) = LAUNCHERS.get(index).copied()?;
    // Settled before anything else: a session never starts on another account than the one meant.
    let claude_home = match (kind == Kind::Claude)
        .then(|| super::own_account::folder_for(app, &opening.account, &extra))
        .transpose()
    {
        Ok(home) => home.flatten(),
        Err(why) => {
            app.status = why;
            return None;
        }
    };
    // Claude does not ask by itself. First, so that no flag takes it for one of its values.
    let signs_in = claude_home
        .as_deref()
        .is_some_and(super::own_account::signs_in);
    if signs_in {
        extra.insert(0, "/login".into());
    }
    if kind == Kind::Codex {
        super::chat_memory::keep_local(app, &mut extra);
    }
    if !opening.read_only && app.settings.mission_agent_access {
        if let Some(entry) = &app.mcp_entry {
            extra.extend(crate::mcp_attach::args(entry, kind));
        }
    }
    if !opening.read_only {
        extra.extend(app.http_agents.start_args(app.settings.http.access, kind));
        extra.extend(super::session_tools::start_args(app, kind));
        let factory = super::factory_agents::launch_args(app, kind, &cwd, &extra);
        extra.extend(factory);
        let own = super::app_tools::launch_args(app, kind, &extra);
        extra.extend(own);
        let facts = super::knowledge_agents::launch_args(app, kind, &cwd);
        super::knowledge_started::launching(app, kind, &cwd, &facts);
        extra.extend(facts);
    }
    let configured = std::env::var(var).ok().filter(|p| !p.is_empty());
    let mut access = app.settings.full_access;
    if opening.full_access {
        access.set(kind, true);
    }
    // A command put in place of the agent gets no flags of ours, as in Dawsha 1.
    if !opening.capped && super::starts_with_full_access(access, index) {
        crate::settings_start::add_full_access(&mut extra, kind, access);
    }
    let (program, args) = match kind {
        Kind::Shell => {
            let selected = configured.or_else(|| app.settings.shell.clone());
            #[cfg(target_os = "macos")]
            if selected.is_none() && extra.is_empty() {
                extra.push("-l".into());
            }
            (selected.unwrap_or_else(default_shell), extra)
        }
        // Nothing can start without the supervisor, so nothing is looked for.
        _ if app.link.is_none() => (default.to_string(), extra),
        _ => {
            // The path from Settings, when it still names a program.
            let saved = &app.settings.more.agy_path;
            let configured = configured.or_else(|| {
                (kind == Kind::Antigravity && is_program(std::path::Path::new(saved)))
                    .then(|| saved.clone())
            });
            let search = agent_program::this_pc();
            match agent_program::find(kind, configured.as_deref(), &extra, &search) {
                Ok(found) => {
                    let args = found.before.into_iter().chain(extra).collect();
                    (found.program, args)
                }
                Err(why) => {
                    app.status = why;
                    return None;
                }
            }
        }
    };
    let (cols, rows) = size.unwrap_or_else(|| next_size(app));
    let command = std::iter::once(program.as_str())
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    if request.is_none() {
        // The sign-in is on the terminal, which a chat would hide.
        let chat = if signs_in { Some(false) } else { opening.chat };
        super::quiet::starting(app, kind, chat);
    }
    app.send(match (claude_home, request) {
        (Some(claude_home), request) => Message::SpawnAs {
            request,
            program,
            args,
            cols,
            rows,
            cwd,
            claude_home,
        },
        (None, Some(request)) => Message::SpawnAsk {
            request,
            program,
            args,
            cols,
            rows,
            cwd,
        },
        (None, None) => Message::Spawn {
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

/// The default shell for this computer.
fn default_shell() -> String {
    #[cfg(target_os = "macos")]
    {
        std::env::var("SHELL")
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "/bin/zsh".into())
    }
    #[cfg(not(target_os = "macos"))]
    {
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
}

/// A new shell tab that runs `words` and stays open; `/d /k` is how [`crate::pane::kind_of`] knows it is no agent. The words are Dawsha's own commands, never typed text.
/// It starts in the home folder: `cmd.exe` looks in its own folder first, so a project's `npm.cmd` could run instead.
pub(super) fn spawn_shell_command(app: &mut App, words: Vec<String>) {
    let (cols, rows) = next_size(app);
    let Some(cwd) = std::env::var_os("USERPROFILE").and_then(|home| home.into_string().ok()) else {
        app.status = "Could not find the home folder, so nothing was run.".to_string();
        return;
    };
    #[cfg(target_os = "macos")]
    let (program, args) = (
        "/bin/zsh".to_string(),
        vec![
            "-lc".to_string(),
            format!(
                "{}; exec /bin/zsh -l",
                words
                    .split(|word| word == "&")
                    .map(|command| command.join(" "))
                    .collect::<Vec<_>>()
                    .join(" && ")
            ),
        ],
    );
    #[cfg(not(target_os = "macos"))]
    let (program, args) = (
        "cmd.exe".to_string(),
        ["/d", "/k"]
            .map(str::to_string)
            .into_iter()
            .chain(words)
            .collect(),
    );
    app.send(Message::Spawn {
        program,
        args,
        cols,
        rows,
        cwd,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn full_access_ticked_for_one_launch_does_not_reach_the_next_in_that_folder() {
        let mut app = App::new(None, String::new(), Settings::default());
        let claude = LAUNCHERS
            .iter()
            .position(|(kind, ..)| *kind == Kind::Claude)
            .unwrap();
        let cwd = String::from("C:/work/app");
        let once = Opening {
            chat: None,
            full_access: true,
            ..Opening::default()
        };
        let ticked = spawn(&mut app, claude, Vec::new(), cwd.clone(), None, None, once);
        let next = spawn_launcher(&mut app, claude, Vec::new(), cwd);
        assert!(ticked.unwrap().contains("--dangerously-skip-permissions"));
        assert!(!next.unwrap().contains("--dangerously-skip-permissions"));
    }

    #[test]
    fn a_resumed_and_a_restored_claude_session_get_the_facts_file() {
        let base = std::env::temp_dir().join(format!("dawsha-resume-{}", std::process::id()));
        let project = base.join("shop");
        std::fs::create_dir_all(&project).expect("folder");
        let program = base.join("dawsha.exe");
        std::fs::write(&program, b"x").expect("program");
        let mut app = App::new(None, String::new(), Settings::default());
        app.session_tools.entries = crate::mcp_attach::prepare_session(&base, program).ok();
        app.knowledge.folder = Some(base.join("data"));
        let claude = LAUNCHERS
            .iter()
            .position(|(kind, ..)| *kind == Kind::Claude)
            .unwrap();
        let cwd = project.display().to_string();
        let resume = vec!["--resume".to_string(), "abc".to_string()];
        let resumed = spawn_launcher(&mut app, claude, resume.clone(), cwd.clone());
        let restored = spawn_request(&mut app, claude, resume, cwd, Some(1));
        for command in [resumed, restored] {
            let command = command.expect("started");
            assert!(command.contains("--resume abc"), "{command}");
            assert!(
                command.contains("--append-system-prompt-file="),
                "{command}"
            );
        }
        // What is left of a temp folder does not fail a test.
        let _ = std::fs::remove_dir_all(&base);
    }
}
