//! The Workshop page: who works in which room now, whom the person chose and whether they walk inside. It only shows
//! sessions and opens them; a question an agent asks is answered in its session.

use super::sessions::SessionsMsg;
use super::{sidebar, App, Layout, Msg};
use crate::frame::model::{project_color, sort_projects, State};
use crate::pane::{Kind, Pane};
use crate::workshop::facts::{rooms, Room, Who, Worker};
use crate::workshop::StageMsg;
use dawsha_core::message::HistoryRow;
use iced::Task;

/// What the page remembers while it is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkshopState {
    pub walking: bool,
    pub picked: Option<Who>,
    /// Who stands before the person, inside.
    pub near: Option<Who>,
    pub resets: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkshopMsg {
    Stage(StageMsg),
    /// Goes inside, or leaves.
    Walk(bool),
    /// Back to the first view.
    Reset,
    /// Shows the session in its terminal.
    Open(u64),
}

fn worker(app: &App, session: &crate::frame::model::Session, pane: &Pane) -> Worker {
    let id = pane.snapshot.session;
    let steps = app.todo_feed.get(&id);
    Worker {
        id: session.id,
        name: session.title.clone(),
        kind: pane.kind,
        state: session.state,
        limited: super::limit_switch::is_limited(app, id),
        done: steps.map_or(0, |steps| steps.done),
        total: steps.map_or(0, |steps| steps.total),
        helpers: super::news::at_work(app, session.id),
    }
}

/// The rooms with their workers, and how many sessions found no desk. Terminals without an agent have none.
pub fn building(app: &App) -> (Vec<Room>, usize) {
    let sessions = sidebar::sessions(app);
    let projects = sort_projects(
        &sidebar::projects(app),
        app.settings.sidebar.sort,
        &sessions,
    );
    let held = projects.iter().map(|project| {
        let mine = sessions.iter().filter(|s| s.project == project.id);
        let desks = mine.filter_map(|session| {
            let pane = app.panes.get(session.pane)?;
            let works = pane.kind != Kind::Shell && session.state != State::Exited;
            (works && app.awake(session.pane)).then(|| worker(app, session, pane))
        });
        Room {
            name: project.name.clone(),
            color: project_color(&project.name, project.color.as_deref()),
            desks: desks.collect(),
        }
    });
    rooms(held.collect())
}

/// The last rows on a session's screen in their colours, without the empty ones and the frames around them.
pub fn screen(app: &App, session: u64, most: usize) -> (Kind, Vec<HistoryRow>) {
    let mut panes = app.panes.iter();
    let Some(pane) = panes.find(|pane| pane.snapshot.session.0 == session) else {
        return (Kind::Shell, Vec::new());
    };
    // Scrolled back, the colours held are those of the older rows.
    let styles = match pane.offset {
        0 => pane.snapshot.styles.as_slice(),
        _ => &[],
    };
    let says = |(_, line): &(usize, &String)| line.chars().any(char::is_alphanumeric);
    let rows: Vec<_> = pane.live_lines().iter().enumerate().filter(says).collect();
    let from = rows.len().saturating_sub(most);
    let row = |&(at, line): &(usize, &String)| HistoryRow {
        text: line.clone(),
        runs: styles.get(at).cloned().unwrap_or_default(),
        ..HistoryRow::default()
    };
    (pane.kind, rows[from..].iter().map(row).collect())
}

/// Leaving the page also leaves the walk.
pub(super) fn left(app: &mut App) {
    app.workshop = WorkshopState::default();
}

pub(super) fn update(app: &mut App, message: WorkshopMsg) -> Task<Msg> {
    let state = &mut app.workshop;
    match message {
        WorkshopMsg::Stage(StageMsg::Pick(picked)) => state.picked = picked,
        WorkshopMsg::Stage(StageMsg::Near(near)) => state.near = near,
        WorkshopMsg::Stage(StageMsg::Leave) | WorkshopMsg::Walk(false) => {
            (state.walking, state.picked) = (false, None);
        }
        WorkshopMsg::Walk(true) => (state.walking, state.picked) = (true, None),
        WorkshopMsg::Reset => {
            state.resets += 1;
            (state.walking, state.picked) = (false, None);
        }
        WorkshopMsg::Open(session) => {
            let at = |pane: &Pane| pane.snapshot.session.0 == session;
            let Some(index) = app.panes.iter().position(at) else {
                app.workshop.picked = None;
                return Task::none();
            };
            let shown = super::update(app, Msg::Sessions(SessionsMsg::Show));
            return Task::batch([shown, super::update(app, Msg::Focus(index))]);
        }
    }
    Task::none()
}

/// Whether the page is the one on screen with nothing over it, so the keys are the walk's.
pub fn has_keys(app: &App) -> bool {
    app.layout == Layout::Workshop && !app.show_settings && !app.dialog_open()
}
