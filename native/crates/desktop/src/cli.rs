//! Routes local CLI commands to the native window's existing messages.

use crate::app::{self, App, Layout, Msg};
use dawsha_cli::{CliCommand, Reply, Request};
use iced::Task;
use std::path::Path;
use std::sync::mpsc::Sender;

/// Applies a CLI request on the window thread and replies to the waiting command process.
pub fn handle(app: &mut App, request: Request, reply: Sender<Reply>) -> Task<Msg> {
    let parsed = dawsha_cli::parse(&request.args, &request.cwd);
    let (result, task) = match parsed {
        Err(error) => (
            Reply {
                ok: false,
                exit: 2,
                out: format!("dawsha: {error}"),
            },
            Task::none(),
        ),
        Ok(CliCommand::Open) => (success("Opened Dawsha"), Task::none()),
        Ok(CliCommand::OpenLayout { name, .. }) => match Layout::from_name(&name) {
            Some(layout) => (
                success(format!("Opened {name}")),
                app::update(app, Msg::SetLayout(layout)),
            ),
            None => (Reply::preview("open"), Task::none()),
        },
        Ok(CliCommand::Start {
            target,
            path,
            agent,
            ..
        }) => {
            let Some(path) = path else {
                let _ = reply.send(Reply::preview("start"));
                return Task::none();
            };
            match safe_folder(&path) {
                Some(folder) => {
                    let index = match agent.as_deref() {
                        None | Some("claude") => 1,
                        Some("codex") => 2,
                        Some("agy") => 3,
                        Some("shell") => 0,
                        Some(_) => 1,
                    };
                    let folder = folder.display().to_string();
                    let first = app::update(app, Msg::UseFolder(folder.clone()));
                    let second = app::update(app, Msg::Start(index));
                    let name = target.unwrap_or_else(|| path_name(&path));
                    (
                        success(format!("Started a session in {name}")),
                        Task::batch([first, second]),
                    )
                }
                None => (
                    failure("The folder is unavailable or is outside the allowed location."),
                    Task::none(),
                ),
            }
        }
        Ok(CliCommand::Missions) => (
            success("Opened Missions"),
            app::update(app, Msg::SetLayout(Layout::Missions)),
        ),
        Ok(command) => (Reply::preview(&format!("{command:?}")), Task::none()),
    };
    let _ = reply.send(result);
    task
}

fn success(out: impl Into<String>) -> Reply {
    Reply {
        ok: true,
        exit: 0,
        out: out.into(),
    }
}

fn failure(out: impl Into<String>) -> Reply {
    Reply {
        ok: false,
        exit: 1,
        out: out.into(),
    }
}

fn safe_folder(path: &str) -> Option<std::path::PathBuf> {
    let candidate = Path::new(path).canonicalize().ok()?;
    candidate.is_dir().then_some(candidate)
}

fn path_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_string()
}
