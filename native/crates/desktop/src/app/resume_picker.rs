//! The Resume list's selection, keys and previews. The previews are read off the window's thread.

use super::resume_closed::{Ask, ClosedMsg, ClosedUi};
use super::{position, App, Layout, Msg, ResumeEntry};
use dawsha_agents::scan::Agent;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_sessions::{Project, ResumeQuery, ResumeSession, SessionHomes};
use iced::keyboard::{self, key::Named, Key, Modifiers};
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
    /// The running pane that is asked about before a session takes its place.
    pub confirm: Option<(SessionId, ResumeEntry)>,
    /// The pane the session being checked will take the place of.
    pub replacing: Option<SessionId>,
    pub closed: ClosedUi,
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
    /// Resumes the session in the focused pane's place.
    Here(ResumeEntry),
    ConfirmReplace,
    CancelReplace,
    Closed(ClosedMsg),
}

/// The sessions the filters and the search leave, in the order they are listed.
pub fn visible(app: &App) -> Vec<&ResumeEntry> {
    let query = app.resume_query.trim().to_lowercase();
    let left: Vec<&ResumeEntry> = app
        .resumable
        .iter()
        .flatten()
        .filter(|entry| {
            let id = &entry.session.id;
            !super::side_chat::is_copy(id, &app.side_chats.markers)
                && app
                    .resume_project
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
        .collect();
    // A chat that went from agent to agent is one entry.
    let listed = left.iter().map(|e| e.session.id.as_str()).collect();
    let earlier = super::chat_memory::earlier_legs(app, &listed);
    left.into_iter()
        .filter(|entry| !earlier.contains(&entry.session.id))
        .collect()
}

fn automatic(app: &App, id: &str) -> bool {
    app.resume_ui.details.get(id).is_some_and(|session| {
        dawsha_agents::text::is_automatic_session(session.first_prompt.as_deref())
    })
}

/// The agent's word in the saved settings.
pub fn agent_id(agent: Agent) -> &'static str {
    match agent {
        Agent::Claude => "claude",
        Agent::Codex => "codex",
        Agent::Agy => "agy",
    }
}

/// The name the owner gave the saved session, else the one the agent recorded.
pub fn title_of(app: &App, entry: &ResumeEntry) -> String {
    app.settings
        .care
        .kept(agent_id(entry.session.agent), &entry.session.id)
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
        PickerMsg::Here(entry) => return here(app, entry),
        PickerMsg::ConfirmReplace => {
            if let Some((old, entry)) = app.resume_ui.confirm.take() {
                return replace(app, old, entry);
            }
        }
        PickerMsg::CancelReplace => app.resume_ui.confirm = None,
        PickerMsg::Closed(message) => return super::resume_closed::update(app, message),
        PickerMsg::New => {
            app.show_resume = false;
            return super::update(app, Msg::ToggleNew);
        }
    }
    Task::none()
}

/// The session takes the focused pane's place, after asking when something still runs there. An open session is
/// gone to instead, and a pane of another project is left alone.
fn here(app: &mut App, entry: ResumeEntry) -> Task<Msg> {
    if let Some(task) = focus_open(app, &entry.session.id) {
        return task;
    }
    let Some(pane) = app.panes.get(app.focused) else {
        return super::update(app, Msg::Resume(entry));
    };
    let folder = pane
        .launch
        .as_ref()
        .map(|launch| launch.cwd.as_str())
        .or(pane.folder.as_deref());
    if !folder.is_some_and(|folder| crate::recent::same(folder, &entry.folder)) {
        app.status =
            "The focused pane belongs to another project, so the session opened in a new pane."
                .into();
        return super::update(app, Msg::Resume(entry));
    }
    let old = pane.snapshot.session;
    if pane.ended() {
        return replace(app, old, entry);
    }
    app.resume_ui.confirm = Some((old, entry));
    Task::none()
}

fn replace(app: &mut App, old: SessionId, entry: ResumeEntry) -> Task<Msg> {
    let task = super::resume::resume(app, &entry);
    app.resume_ui.replacing = Some(old);
    task
}

/// Where a session that replaces a pane goes once it has started.
#[derive(Debug, Clone)]
pub struct Place {
    command: String,
    at: usize,
    rank: SessionId,
}

/// Stops and removes the pane a resumed session takes the place of, once that session is sure to start.
pub(super) fn close_replaced(app: &mut App) -> Option<(usize, SessionId)> {
    let old = app.resume_ui.replacing.take()?;
    let at = position(app, old)?;
    let rank = app.panes[at].rank;
    if !app.panes[at].ended() {
        app.send(Message::Kill { session: old });
    }
    super::panes::remove_pane(app, at);
    Some((at, rank))
}

/// Remembers the place for the pane that `command` will open.
pub(super) fn keep_place(
    app: &mut App,
    place: Option<(usize, SessionId)>,
    command: Option<String>,
) {
    app.resume_place = place
        .zip(command)
        .map(|((at, rank), command)| Place { command, at, rank });
}

/// Moves the pane just added to the place kept for it.
pub(super) fn take_place(app: &mut App, session: SessionId) {
    let opened = app.commands.get(&session);
    if app.resume_place.as_ref().map(|place| &place.command) != opened {
        return;
    }
    let Some(place) = app.resume_place.take() else {
        return;
    };
    let Some(mut pane) = app.panes.pop() else {
        return;
    };
    pane.rank = place.rank;
    let at = place.at.min(app.panes.len());
    app.panes.insert(at, pane);
    app.focused = at;
    crate::pane::name_panes(&mut app.panes);
    super::panes::resize_all(app);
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
    crate::work::perform(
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

/// The keys that act on closed sessions, and the keys their field and questions take.
fn closed_key(app: &mut App, key: &Key, modifiers: Modifiers) -> Option<Task<Msg>> {
    let escape = matches!(key, Key::Named(Named::Escape));
    let ui = &mut app.resume_ui.closed;
    if ui.ask.is_some() || ui.menu.is_some() {
        if escape {
            ui.ask = None;
            ui.menu = None;
        }
        return Some(Task::none());
    }
    if ui.rename.is_some() {
        if escape {
            ui.rename = None;
        }
        // Enter belongs to the name field.
        return Some(Task::none());
    }
    let Key::Named(named) = key else {
        return None;
    };
    let entry = super::resume_closed::selected_closed(app)?;
    let message = match named {
        Named::F2 => ClosedMsg::Rename(entry),
        Named::ContextMenu => ClosedMsg::Menu(entry),
        _ if app.resume_query.is_empty()
            && (*named == Named::Delete || crate::input::command_delete(key, modifiers)) =>
        {
            ClosedMsg::Ask(Ask::Remove(entry))
        }
        _ => return None,
    };
    Some(super::resume_closed::update(app, message))
}

/// The keys of the open list; None leaves the key to the search field.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let tab_key = modifiers.control()
        && !modifiers.shift()
        && !modifiers.alt()
        && matches!(key, Key::Character(value) if value.eq_ignore_ascii_case("r"));
    if app.show_new && tab_key {
        return Some(super::update(app, Msg::ToggleResume));
    }
    if !app.show_resume {
        return None;
    }
    if app.resume_ui.confirm.is_some() {
        // The question owns the keys until it is answered.
        let escape = matches!(key, Key::Named(Named::Escape));
        return Some(match escape {
            true => update(app, PickerMsg::CancelReplace),
            false => Task::none(),
        });
    }
    if tab_key {
        return Some(update(app, PickerMsg::New));
    }
    if let Some(task) = closed_key(app, key, *modifiers) {
        return Some(task);
    }
    let Key::Named(named) = key else {
        return None;
    };
    let message = match named {
        Named::ArrowDown => Msg::Picker(PickerMsg::Move(1)),
        Named::ArrowUp => Msg::Picker(PickerMsg::Move(-1)),
        Named::Enter if modifiers.shift() => {
            let entry = visible(app)
                .get(app.resume_ui.selected)
                .map(|entry| (*entry).clone())?;
            Msg::Picker(PickerMsg::Here(entry))
        }
        Named::Enter => Msg::Picker(PickerMsg::ChooseSelected),
        Named::Tab => Msg::Picker(PickerMsg::NextAgent),
        Named::Escape => Msg::ToggleResume,
        _ => return None,
    };
    Some(super::update(app, message))
}
