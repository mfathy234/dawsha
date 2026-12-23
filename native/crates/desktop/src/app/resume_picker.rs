//! The Resume list's selection, keys and previews. The previews are read off the window's thread.

use super::{position, App, Layout, Msg, ResumeEntry};
use dawsha_agents::scan::Agent;
use dawsha_sessions::{Project, ResumeQuery, ResumeSession, SessionHomes};
use iced::keyboard::{self, key::Named, Key};
use iced::Task;
use std::collections::HashMap;
use std::time::Duration;

const SEARCH_DELAY: Duration = Duration::from_millis(120);
const DETAILS_MAX: usize = 200;

/// The search field, which takes the keys while the list is open.
pub fn search_id() -> iced::widget::Id {
    iced::widget::Id::new("resume-search")
}

/// What the Resume list keeps besides the sessions themselves.
#[derive(Debug, Default)]
pub struct ResumeUi {
    pub selected: usize,
    /// The preview facts of each listed session, by its id.
    pub details: HashMap<String, ResumeSession>,
    /// The sessions whose text holds the search words.
    pub found_in_text: std::collections::HashSet<String>,
    pub request: u64,
    /// Show the sessions other tools started.
    pub automatic: bool,
}

#[derive(Debug, Clone)]
pub enum PickerMsg {
    Select(usize),
    Move(i8),
    ChooseSelected,
    NextAgent,
    Automatic(bool),
    Details(u64, Vec<ResumeSession>),
    New,
}

/// The sessions the filters and the search leave, in the order they are listed.
pub fn visible(app: &App) -> Vec<&ResumeEntry> {
    let query = app.resume_query.trim().to_lowercase();
    app.resumable
        .iter()
        .flatten()
        .filter(|entry| {
            let id = &entry.session.id;
            app.resume_project
                .as_deref()
                .is_none_or(|folder| crate::recent::same(folder, &entry.folder))
                && app
                    .resume_agent
                    .is_none_or(|agent| agent == entry.session.agent)
                && (app.resume_ui.automatic || !automatic(app, id))
                && (query.is_empty()
                    || title_of(app, entry).to_lowercase().contains(&query)
                    || entry.folder.to_lowercase().contains(&query)
                    || app.resume_ui.found_in_text.contains(id))
        })
        .collect()
}

fn automatic(app: &App, id: &str) -> bool {
    app.resume_ui.details.get(id).is_some_and(|session| {
        dawsha_agents::text::is_automatic_session(session.first_prompt.as_deref())
    })
}

/// The name the owner gave the saved session, else the one the agent recorded.
pub fn title_of(app: &App, entry: &ResumeEntry) -> String {
    let agent = match entry.session.agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    };
    app.settings
        .care
        .kept(agent, &entry.session.id)
        .and_then(|(name, _)| name)
        .unwrap_or_else(|| entry.session.title.clone())
}

/// The number, from 1, of the pane that already runs this session.
pub fn open_pane(app: &App, id: &str) -> Option<usize> {
    app.panes
        .iter()
        .position(|pane| !pane.ended() && pane.agent_session.as_deref() == Some(id))
        .map(|at| at + 1)
}

/// Goes to the pane that runs the session, if one does.
pub(super) fn focus_open(app: &mut App, id: &str) -> Option<Task<Msg>> {
    let at = open_pane(app, id)? - 1;
    let session = app.panes[at].snapshot.session;
    let at = position(app, session)?;
    app.show_resume = false;
    let shown = super::update(app, Msg::SetLayout(Layout::Focus));
    let focused = super::update(app, Msg::Focus(at));
    Some(Task::batch([shown, focused]))
}

pub(super) fn update(app: &mut App, message: PickerMsg) -> Task<Msg> {
    match message {
        PickerMsg::Select(index) => app.resume_ui.selected = index,
        PickerMsg::Move(step) => {
            let count = visible(app).len();
            if count > 0 {
                let at = app.resume_ui.selected.min(count - 1);
                app.resume_ui.selected =
                    (at as isize + step as isize).rem_euclid(count as isize) as usize;
            }
        }
        PickerMsg::ChooseSelected => {
            let count = visible(app).len();
            let entry = visible(app)
                .get(app.resume_ui.selected.min(count.saturating_sub(1)))
                .map(|entry| (*entry).clone());
            if let Some(entry) = entry {
                return super::update(app, Msg::Resume(entry));
            }
        }
        PickerMsg::NextAgent => {
            app.resume_agent = match app.resume_agent {
                None => Some(Agent::Claude),
                Some(Agent::Claude) => Some(Agent::Codex),
                Some(Agent::Codex) => Some(Agent::Agy),
                Some(Agent::Agy) => None,
            };
            app.resume_ui.selected = 0;
        }
        PickerMsg::Automatic(on) => app.resume_ui.automatic = on,
        PickerMsg::Details(request, sessions) => {
            if request == app.resume_ui.request && app.show_resume {
                for session in sessions {
                    if session.match_excerpt.is_some() {
                        app.resume_ui.found_in_text.insert(session.id.clone());
                    }
                    app.resume_ui.details.insert(session.id.clone(), session);
                }
            }
        }
        PickerMsg::New => {
            app.show_resume = false;
            return super::update(app, Msg::ToggleNew);
        }
    }
    Task::none()
}

/// Reads the previews, and searches the logs' text for the typed words, after a short pause.
pub(super) fn load_details(app: &mut App) -> Task<Msg> {
    app.resume_ui.request = app.resume_ui.request.saturating_add(1);
    app.resume_ui.found_in_text.clear();
    let request = app.resume_ui.request;
    let Some(homes) = app
        .locations
        .sessions
        .clone()
        .or_else(SessionHomes::from_env)
    else {
        return Task::none();
    };
    let folders: Vec<String> = app
        .resumable
        .iter()
        .flatten()
        .map(|entry| entry.folder.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if folders.is_empty() {
        return Task::none();
    }
    let text = app.resume_query.trim().to_string();
    Task::perform(
        async move {
            std::thread::sleep(SEARCH_DELAY);
            let projects: Vec<Project> = folders
                .into_iter()
                .map(|folder| Project {
                    id: folder.clone(),
                    name: crate::recent::label(&folder),
                    folder,
                })
                .collect();
            let query = ResumeQuery {
                search_content: !text.is_empty(),
                query: (!text.is_empty()).then_some(text),
                limit: Some(DETAILS_MAX),
                ..ResumeQuery::default()
            };
            dawsha_sessions::list_all_sessions(&projects, &query, &homes)
        },
        move |sessions| Msg::Picker(PickerMsg::Details(request, sessions)),
    )
}

/// The keys of the open list; None leaves the key to the search field.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    if !app.show_resume {
        return None;
    }
    let keyboard::Event::KeyPressed {
        key: Key::Named(named),
        ..
    } = event
    else {
        return None;
    };
    let message = match named {
        Named::ArrowDown => Msg::Picker(PickerMsg::Move(1)),
        Named::ArrowUp => Msg::Picker(PickerMsg::Move(-1)),
        Named::Enter => Msg::Picker(PickerMsg::ChooseSelected),
        Named::Tab => Msg::Picker(PickerMsg::NextAgent),
        Named::Escape => Msg::ToggleResume,
        _ => return None,
    };
    Some(super::update(app, message))
}
