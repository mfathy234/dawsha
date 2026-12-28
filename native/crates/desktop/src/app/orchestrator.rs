//! The Orchestrator in the window: the runs the screens read, and what the person asks of them. The window is the only
//! one that starts anything.

mod actions;
mod change;
pub mod checks;
pub mod factory;
pub mod finish;
pub mod git;
pub mod launch;
mod moving;
pub(crate) mod phone;
mod saver;
pub mod shots;
mod state;
mod tools;
mod watch;
pub mod weeding;

use super::{prefs::change_settings, App, Msg};
use crate::mcp_attach::{self, McpEntry};
use dawsha_orchestrator::store::{Loaded, Store};
use dawsha_orchestrator::Action;
use iced::Task;
use std::path::PathBuf;

pub(super) use state::BUSY;
pub use state::{Place, State};

/// Said when the plan waits for the person; it goes away once they agree.
pub(crate) const PLAN_READY: &str = "The plan is ready for you to read.";

/// Said when a question waits for the person; it goes away with the answer.
pub(crate) const ASKS_YOU: &str = "The Orchestrator has a question for you.";

/// Says that a question waits, unless its page is in front of the person already.
fn notice_question(app: &mut App, run: &str) {
    if !app.orch_page_on_screen(run) {
        app.status = ASKS_YOU.into();
    }
}

pub(super) use moving::move_task;
pub(crate) use tools::request;
pub use watch::tick;

#[derive(Debug, Clone)]
pub enum OrchestratorMsg {
    /// Something the person asked for on a screen or on the phone.
    Do(Action),
    /// The setting that turns the whole feature on.
    Enable(bool),
    /// One tool of the `dawsha-orchestrator` server, on or off.
    Tool(String, bool),
    /// The saved runs and rules were read.
    Loaded(Box<Loaded>, PathBuf),
    /// The server's entries were written.
    Attached(Result<(McpEntry, McpEntry), String>),
    /// A session's branch, worktree and start arguments are ready, or why not.
    Prepared(u64, Result<launch::Prepared, String>),
    /// A finished task's files and checks were looked at.
    Inspected(String, String, Result<finish::Inspected, String>),
    /// The merge folder of a dismissed run was taken off the disk, or why not.
    Removed(Option<String>),
    /// A task's branch was merged into the run's.
    Merged(String, String, Result<git::Merged, String>),
    /// A picture was read, or a clean-up checked or kept.
    Factory(factory::FactoryMsg),
}

fn folder() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("orchestrator")
}

/// Reads the saved runs and writes the server's entries, once, as the window starts.
pub fn prepare() -> Task<Msg> {
    let folder = folder();
    let read = folder.clone();
    let load = crate::work::perform(
        async move { Box::new(Store::new(read).load()) },
        move |loaded| Msg::Orchestrator(OrchestratorMsg::Loaded(loaded, folder.clone())),
    );
    let attach = crate::work::perform(
        async {
            let program = std::env::current_exe()
                .map_err(|error| format!("Could not find Dawsha's own folder: {error}"))?
                .with_file_name(if cfg!(windows) {
                    "dawsha.exe"
                } else {
                    "dawsha"
                });
            mcp_attach::prepare_orchestrator(&dawsha_supervisor::paths::data_dir(), program)
        },
        |result| Msg::Orchestrator(OrchestratorMsg::Attached(result)),
    );
    Task::batch([load, attach])
}

/// Something typed into a session, so a start under way never presses Enter over the person's words. The answer to a
/// question on screen, such as whether to trust the folder, leaves no words behind and does not count.
pub(super) fn note_input(app: &mut App, session: dawsha_core::ids::SessionId, bytes: &[u8]) {
    if app.orchestrator.engine.launches.is_empty() || launch::asks(app, session) {
        return;
    }
    let engine = &mut app.orchestrator.engine;
    // Reports and arrow keys start with an escape; typed or pasted words do not count as those.
    let words = bytes.first().is_some_and(|b| *b != 0x1b) || bytes.starts_with(b"\x1b[200~");
    if !engine.pasting && words {
        engine.typed.insert(session);
    }
}

/// Where the supervisor's answer to a start of ours goes.
pub(super) fn spawned(app: &mut App, request: u64, session: Option<dawsha_core::ids::SessionId>) {
    launch::spawned(app, request, session);
}

pub(super) fn update(app: &mut App, message: OrchestratorMsg) -> Task<Msg> {
    match message {
        OrchestratorMsg::Do(action) => return actions::carry_out(app, action),
        OrchestratorMsg::Enable(on) => change_settings(app, |s| s.orchestrator.enabled = on),
        OrchestratorMsg::Tool(name, on) => {
            change_settings(app, |s| {
                s.orchestrator = s.orchestrator.with_tool(&name, on)
            });
        }
        OrchestratorMsg::Loaded(loaded, folder) => {
            if let Some(problem) = loaded.problems.first() {
                app.status = problem.clone();
            }
            app.orchestrator
                .take_in(*loaded, saver::Saver::new(Store::new(folder)));
        }
        OrchestratorMsg::Attached(Ok(entries)) => app.orchestrator.engine.entries = Some(entries),
        OrchestratorMsg::Attached(Err(error)) => app.status = error,
        OrchestratorMsg::Prepared(request, result) => launch::prepared(app, request, result),
        OrchestratorMsg::Inspected(run, task, result) => {
            return finish::inspected(app, &run, &task, result);
        }
        OrchestratorMsg::Removed(error) => {
            if let Some(error) = error {
                app.status = error;
            }
        }
        OrchestratorMsg::Merged(run, task, result) => {
            return finish::merged(app, &run, &task, result);
        }
        OrchestratorMsg::Factory(message) => return factory::update(app, message),
    }
    Task::none()
}
