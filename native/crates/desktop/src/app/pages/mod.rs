//! The messages and state of the Usage, Projects and Inbox pages.

mod inbox;
mod instructions;
mod projects;
mod tasks;
mod usage;

pub(crate) use inbox::key as inbox_key;
pub use inbox::{Detail, InboxMsg, InboxState, REPLY_ID};
pub(super) use instructions::switch as switch_instructions;
pub use instructions::{plan, InstructionsMsg, InstructionsState, FILES};
pub use projects::{default_agent, ProjectsMsg, ProjectsState, Tab, AGENTS};
pub use tasks::{current, session_key, Ask, TasksMsg, TasksState};
pub use usage::{UsageMsg, UsageState};

use super::{App, Layout, Msg};
use iced::Task;

/// A message of one of the full pages.
#[derive(Debug, Clone)]
pub enum PageMsg {
    Usage(UsageMsg),
    Projects(ProjectsMsg),
    Tasks(TasksMsg),
    Instructions(InstructionsMsg),
    Inbox(InboxMsg),
    /// The catch-up dialog's "Open inbox".
    InboxFromCatchUp,
    /// Open or close the top bar's list of limits by agent.
    ToggleLimits,
}

/// What the full pages have loaded and what is open on them.
#[derive(Default)]
pub struct Pages {
    pub usage: UsageState,
    pub projects: ProjectsState,
    pub tasks: TasksState,
    pub instructions: InstructionsState,
    pub inbox: InboxState,
    /// Whether the top bar's list of limits by agent is open.
    pub limits_open: bool,
}

pub(super) fn update(app: &mut App, message: PageMsg) -> Task<Msg> {
    match message {
        PageMsg::Usage(message) => usage::update(app, message),
        PageMsg::Projects(message) => projects::update(app, message),
        PageMsg::Tasks(message) => tasks::update(app, message),
        PageMsg::Instructions(message) => instructions::update(app, message),
        PageMsg::Inbox(message) => inbox::update(app, message),
        PageMsg::InboxFromCatchUp => {
            let dismissed = super::update(app, Msg::DismissCatchUp);
            let shown = super::update(app, Msg::SetLayout(Layout::Inbox));
            Task::batch([dismissed, shown])
        }
        PageMsg::ToggleLimits => {
            app.pages.limits_open = !app.pages.limits_open;
            Task::none()
        }
    }
}

/// Starts what a page needs when `layout` is chosen.
pub(super) fn show(app: &mut App, layout: Layout) -> Option<Task<Msg>> {
    app.pages.limits_open = false;
    match layout {
        Layout::Usage => Some(usage::read(app)),
        Layout::Inbox => Some(inbox::show(app)),
        Layout::Projects => {
            app.pages.projects.menu = None;
            let tab = app.pages.projects.tab;
            Some(projects::update(app, ProjectsMsg::Show(tab)))
        }
        _ => None,
    }
}

/// Keeps the page on screen up to date.
pub(super) fn tick(app: &mut App) -> Task<Msg> {
    match app.layout {
        Layout::Usage => usage::tick(app),
        Layout::Inbox => inbox::tick(app),
        _ => Task::none(),
    }
}
