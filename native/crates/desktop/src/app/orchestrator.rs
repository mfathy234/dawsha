//! The Orchestrator in the window: the runs the screens read, and what the person asks of them. The window is the only
//! one that starts anything.

mod state;

use super::{prefs::change_settings, App, Msg};
use dawsha_orchestrator::Action;
use iced::Task;

pub use state::{Place, State};

#[derive(Debug, Clone)]
pub enum OrchestratorMsg {
    /// Something the person asked for on a screen or on the phone.
    Do(Action),
    /// The setting that turns the whole feature on.
    Enable(bool),
    /// One tool of the `dawsha-orchestrator` server, on or off.
    Tool(String, bool),
}

pub(super) fn update(app: &mut App, message: OrchestratorMsg) -> Task<Msg> {
    match message {
        OrchestratorMsg::Do(_) => {}
        OrchestratorMsg::Enable(on) => change_settings(app, |s| s.orchestrator.enabled = on),
        OrchestratorMsg::Tool(name, on) => {
            change_settings(app, |s| {
                s.orchestrator = s.orchestrator.with_tool(&name, on)
            });
        }
    }
    Task::none()
}
