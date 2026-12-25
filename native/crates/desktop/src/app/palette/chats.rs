//! The search side of the palette: the kinds and filters, the chats and files that match, the preview of the chosen
//! chat, and opening or resuming it.

use super::{close, scroll_task, CommandMsg, Palette};
use crate::app::{App, Layout, Msg, ResumeEntry};
use crate::chat_search;
use crate::commands::Command;
use crate::palette::{Group, Row};
use dawsha_agents::scan::{Agent, Resumable};
use dawsha_sessions::search::{Filter, Found, Hit, Line, Refresh};
use dawsha_sessions::Project;
use iced::Task;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// The first refresh waits this long after the window opened.
const START_AFTER: Duration = Duration::from_secs(20);
/// How long a jump to a line waits for the chat to be read.
const JUMP_FOR: Duration = Duration::from_secs(8);
/// Projects whose files are listed when no project is chosen.
const FILE_PROJECTS: usize = 6;
const FILES_ALONE: usize = 40;
const FILES_AMONG: usize = 5;
const CHATS_AMONG: usize = 6;
const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// What the palette lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kinds {
    #[default]
    Everything,
    Chats,
    Commands,
    Files,
}

impl Kinds {
    pub const ALL: [(Kinds, &'static str); 4] = [
        (Kinds::Everything, "Everything"),
        (Kinds::Chats, "Chats"),
        (Kinds::Commands, "Commands"),
        (Kinds::Files, "Files"),
    ];
}

/// An open filter list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterMenu {
    Project,
    Agent,
}

/// The agent filter's words and the index's names for them.
pub const AGENTS: [(&str, &str); 3] = [
    ("claude", "Claude"),
    ("codex", "Codex"),
    ("agy", "Antigravity"),
];

/// A file that matches.
#[derive(Debug, Clone)]
pub struct FileHit {
    pub folder: String,
    pub path: String,
}

/// Each listed project's folder and its files.
pub type Listing = Arc<Vec<(String, Vec<String>)>>;

/// What a search answers.
#[derive(Debug, Clone)]
pub struct Results {
    pub found: Found,
    pub files: Vec<FileHit>,
    pub listing: Option<Listing>,
}

/// The palette's search state.
#[derive(Debug, Clone, Default)]
pub struct Search {
    pub kind: Kinds,
    /// The chosen project's id and name.
    pub project: Option<(String, String)>,
    pub agent: Option<&'static str>,
    pub menu: Option<FilterMenu>,
    pub found: Found,
    pub files: Vec<FileHit>,
    listing: Option<Listing>,
    request: u64,
    /// The messages of the previewed chat, and which match they are around.
    pub lines: Vec<Line>,
    lines_for: Option<(String, i64, bool)>,
    /// The preview shows the chat around the match, not only the match.
    pub full: bool,
    pub error: Option<String>,
}

/// A line to scroll to once the chat of a pane is read.
#[derive(Debug, Clone)]
pub struct Jump {
    session: dawsha_core::ids::SessionId,
    text: String,
    until: Instant,
}

#[derive(Debug, Clone)]
pub enum SearchMsg {
    Kind(Kinds),
    Menu(Option<FilterMenu>),
    Project(Option<(String, String)>),
    Agent(Option<&'static str>),
    Answered(u64, Result<Results, String>),
    Read(String, i64, bool, Result<Vec<Line>, String>),
    Indexed(Result<Refresh, String>),
    ReadIt,
    Resume,
    Enable(bool),
}

fn send(message: SearchMsg) -> Msg {
    Msg::Commands(CommandMsg::Chats(message))
}

fn projects(app: &App) -> Vec<Project> {
    crate::app::sidebar::projects(app)
        .into_iter()
        .filter(|project| {
            !project.folder.is_empty()
                && dawsha_core::local_path::is_local(std::path::Path::new(&project.folder))
        })
        .map(|project| Project {
            id: project.id,
            name: project.name,
            folder: project.folder,
        })
        .collect()
}

/// Brings the index up to date, unless it is off, already running, or the window has nowhere to keep it.
pub(crate) fn reindex(app: &mut App) -> Task<Msg> {
    if !app.settings.chat_search {
        return Task::none();
    }
    let Some(homes) = app
        .locations
        .sessions
        .clone()
        .or_else(dawsha_sessions::SessionHomes::from_env)
    else {
        return Task::none();
    };
    let projects = projects(app);
    let Some((folder, stop)) = app.chat_search.begin() else {
        return Task::none();
    };
    crate::work::perform(
        chat_search::refresh(folder, projects, homes, stop),
        |done| send(SearchMsg::Indexed(done)),
    )
}

/// The one refresh after start, and the jump that waits for a chat to be read. Costs nothing otherwise.
pub(crate) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    if !app.chat_search.first_done && app.chat_search.folder.is_some() {
        let started = *app.chat_search.started.get_or_insert(now);
        if now.duration_since(started) >= START_AFTER {
            app.chat_search.first_done = true;
            return reindex(app);
        }
    }
    jump(app, now)
}

fn jump(app: &mut App, now: Instant) -> Task<Msg> {
    let Some(wanted) = app.keyboard.jump.as_ref() else {
        return Task::none();
    };
    if now >= wanted.until {
        app.keyboard.jump = None;
        return Task::none();
    }
    if app.chat.active_session() != Some(wanted.session) {
        return Task::none();
    }
    let rows = app.chat.visible_rows();
    let Some(place) = rows.iter().rposition(|row| row.text.contains(&wanted.text)) else {
        return Task::none();
    };
    let skipped = app.chat.row_count().saturating_sub(rows.len());
    let session = wanted.session;
    app.keyboard.jump = None;
    crate::app::chat_view::show_row(app, session, skipped + place)
}

fn filter(search: &Search) -> Filter {
    Filter {
        project: search.project.as_ref().map(|(id, _)| id.clone()),
        agent: search.agent.map(str::to_string),
    }
}

/// Lists, ranks and searches off the window's thread. A later request makes this answer stale.
pub(super) fn run(app: &mut App) -> Task<Msg> {
    let folders: Vec<(String, String)> = projects(app)
        .into_iter()
        .map(|project| (project.id, project.folder))
        .collect();
    let folder = app
        .settings
        .chat_search
        .then(|| app.chat_search.folder.clone())
        .flatten();
    let Some(palette) = app.keyboard.palette.as_mut() else {
        return Task::none();
    };
    let search = &mut palette.search;
    search.request += 1;
    let request = search.request;
    let query = palette.query.trim().to_string();
    let kind = search.kind;
    let wants_chats = kind == Kinds::Chats || (kind == Kinds::Everything && !query.is_empty());
    let wants_files = kind == Kinds::Files || (kind == Kinds::Everything && !query.is_empty());
    if !wants_chats && !wants_files {
        return Task::none();
    }
    let filter = filter(search);
    let listing = search.listing.clone();
    let wanted: Vec<String> = folders
        .into_iter()
        .filter(|(id, _)| filter.project.as_ref().is_none_or(|wanted| wanted == id))
        .map(|(_, folder)| folder)
        .take(FILE_PROJECTS)
        .collect();
    let most = if kind == Kinds::Files {
        FILES_ALONE
    } else {
        FILES_AMONG
    };
    crate::work::perform(
        async move {
            let found = match folder.filter(|_| wants_chats) {
                Some(folder) => chat_search::find(&folder, &query, &filter)?,
                None => Found::default(),
            };
            let listing = wants_files.then(|| listing.unwrap_or_else(|| list(&wanted)));
            let files = listing
                .as_ref()
                .map(|listing| ranked(listing, &query, most))
                .unwrap_or_default();
            Ok(Results {
                found,
                files,
                listing,
            })
        },
        move |result| send(SearchMsg::Answered(request, result)),
    )
}

fn list(folders: &[String]) -> Listing {
    let listed = folders
        .iter()
        .filter_map(|folder| {
            let listing = dawsha_files::list_project(folder, false).ok()?;
            Some((folder.clone(), listing.files))
        })
        .collect();
    Arc::new(listed)
}

fn ranked(listing: &[(String, Vec<String>)], query: &str, most: usize) -> Vec<FileHit> {
    let mut hits = Vec::new();
    for (folder, files) in listing {
        let best = crate::file_rank::rank(files, query, most);
        hits.extend(best.into_iter().map(|path| FileHit {
            folder: folder.clone(),
            path,
        }));
    }
    hits.truncate(most);
    hits
}

fn entry(id: String, group: &'static str, run: SearchMsg) -> Command {
    Command {
        id,
        title: String::new(),
        group,
        keywords: None,
        hint: None,
        mark: None,
        search_only: false,
        keys: Vec::new(),
        scope_grid: false,
        run: vec![send(run)],
    }
}

/// The groups the palette shows: the commands' own, then files and chats, as the chosen kind asks.
pub(super) fn arrange(
    search: &Search,
    query: &str,
    commands: (Vec<Command>, Vec<Group>),
) -> (Vec<Command>, Vec<Group>) {
    let typed = !query.trim().is_empty();
    let (mut items, mut groups) = match search.kind {
        Kinds::Everything | Kinds::Commands => commands,
        Kinds::Chats | Kinds::Files => Default::default(),
    };
    if search.kind == Kinds::Files || (search.kind == Kinds::Everything && typed) {
        let rows: Vec<Row> = search
            .files
            .iter()
            .enumerate()
            .map(|(number, file)| {
                let mut command = entry(format!("file:{number}"), "Files", SearchMsg::Menu(None));
                command.title = file.path.clone();
                command.hint = Some(crate::recent::label(&file.folder));
                items.push(command);
                Row {
                    index: items.len() - 1,
                    indexes: crate::file_rank::matched(query, &file.path),
                }
            })
            .collect();
        if !rows.is_empty() {
            groups.push(Group {
                label: "Files".into(),
                rows,
            });
        }
    }
    if search.kind == Kinds::Chats || (search.kind == Kinds::Everything && typed) {
        let most = if search.kind == Kinds::Chats {
            chat_search::SHOWN
        } else {
            CHATS_AMONG
        };
        let week = chrono::Utc::now().timestamp_millis() - WEEK_MS;
        for (label, recent) in [("This week", true), ("Earlier", false)] {
            let rows: Vec<Row> = search
                .found
                .hits
                .iter()
                .enumerate()
                .take(most)
                .filter(|(_, hit)| (hit.at >= week) == recent)
                .map(|(number, _)| {
                    items.push(entry(format!("chat:{number}"), label, SearchMsg::ReadIt));
                    Row {
                        index: items.len() - 1,
                        indexes: Vec::new(),
                    }
                })
                .collect();
            if !rows.is_empty() {
                groups.push(Group {
                    label: label.into(),
                    rows,
                });
            }
        }
    }
    (items, groups)
}

/// The hit a row stands for.
pub fn hit_of<'a>(search: &'a Search, command: &Command) -> Option<&'a Hit> {
    let number: usize = command.id.strip_prefix("chat:")?.parse().ok()?;
    search.found.hits.get(number)
}

/// The hit of the chosen row.
pub fn chosen(palette: &Palette) -> Option<&Hit> {
    hit_of(&palette.search, palette.command(palette.selected)?)
}

/// Reads the messages of the chosen chat for the preview, once per choice.
pub(super) fn preview(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.chat_search.folder.clone() else {
        return Task::none();
    };
    let Some(palette) = app.keyboard.palette.as_ref() else {
        return Task::none();
    };
    let Some(hit) = chosen(palette) else {
        return Task::none();
    };
    let (path, seq, full) = (hit.path.clone(), hit.seq, palette.search.full);
    let key = (path.clone(), seq, full);
    if palette.search.lines_for.as_ref() == Some(&key) {
        return Task::none();
    }
    let Some(palette) = app.keyboard.palette.as_mut() else {
        return Task::none();
    };
    palette.search.lines_for = Some(key);
    palette.search.lines.clear();
    crate::work::perform(
        async move {
            let read = chat_search::around(&folder, &path, seq, full);
            (path, read)
        },
        move |(path, read)| send(SearchMsg::Read(path, seq, full, read)),
    )
}

/// Takes what was chosen among the chats and files; None when the row is a plain command.
pub(super) fn open_row(app: &mut App, number: usize) -> Option<Task<Msg>> {
    let palette = app.keyboard.palette.as_mut()?;
    let id = palette.command(number)?.id.clone();
    if let Some(at) = id.strip_prefix("file:") {
        let file = palette.search.files.get(at.parse::<usize>().ok()?)?.clone();
        return Some(open_file(app, &file));
    }
    if !id.starts_with("chat:") {
        return None;
    }
    palette.selected = number;
    Some(open_chat(app))
}

fn open_file(app: &mut App, file: &FileHit) -> Task<Msg> {
    let closed = close(app);
    app.files.pending_open = Some((file.path.clone(), None, None));
    let folder = crate::app::folders::use_folder(app, &file.folder);
    let shown = crate::app::update(app, Msg::SetLayout(Layout::Files));
    closed.chain(Task::batch([folder, shown]))
}

/// An open chat is shown at the line; a closed one is read here.
fn open_chat(app: &mut App) -> Task<Msg> {
    let Some(hit) = app.keyboard.palette.as_ref().and_then(chosen).cloned() else {
        return Task::none();
    };
    let Some(at) = crate::app::resume_picker::open_pane(app, &hit.session) else {
        if let Some(palette) = app.keyboard.palette.as_mut() {
            palette.search.full = true;
        }
        return preview(app);
    };
    let closed = close(app);
    let Some(session) = app.panes.get(at - 1).map(|pane| pane.snapshot.session) else {
        return closed;
    };
    let shown = crate::app::update(app, Msg::SetLayout(Layout::Chat));
    let focused = crate::app::position(app, session)
        .map_or_else(Task::none, |at| crate::app::update(app, Msg::Focus(at)));
    app.keyboard.jump = Some(Jump {
        session,
        text: needle(&hit.text),
        until: Instant::now() + JUMP_FOR,
    });
    closed.chain(Task::batch([shown, focused]))
}

/// Enough of a message's first line to find its row, stopping short of anything that was masked.
fn needle(text: &str) -> String {
    let line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let clear = line.split("[masked]").next().unwrap_or(line);
    clear.chars().take(60).collect()
}

fn resume(app: &mut App) -> Task<Msg> {
    let Some(hit) = app.keyboard.palette.as_ref().and_then(chosen).cloned() else {
        return Task::none();
    };
    let Some(folder) = projects(app)
        .into_iter()
        .find(|project| project.id == hit.project)
        .map(|project| project.folder)
    else {
        return Task::none();
    };
    let agent = match hit.agent.as_str() {
        "codex" => Agent::Codex,
        "agy" => Agent::Agy,
        _ => Agent::Claude,
    };
    let closed = close(app);
    let at = u64::try_from(hit.at).unwrap_or(0);
    let entry = ResumeEntry {
        folder,
        session: Resumable {
            agent,
            id: hit.session,
            title: hit.title,
            modified: SystemTime::UNIX_EPOCH + Duration::from_millis(at),
        },
    };
    closed.chain(crate::app::update(app, Msg::Resume(entry)))
}

/// Shows the list again from the start, after the kind or a filter changed.
fn again(app: &mut App) -> Task<Msg> {
    super::relist(app);
    let asked = run(app);
    Task::batch([scroll_task(app), asked, preview(app)])
}

pub(super) fn update(app: &mut App, message: SearchMsg) -> Task<Msg> {
    match message {
        SearchMsg::Indexed(done) => {
            app.chat_search.finished();
            if !app.settings.chat_search {
                return forget(app);
            }
            if let Err(error) = &done {
                app.status = error.clone();
            }
            if done.is_ok_and(|done| done.added > 0) {
                return run(app);
            }
        }
        SearchMsg::Enable(on) => {
            crate::app::change_settings(app, |s| s.chat_search = on);
            if on {
                return reindex(app);
            }
            app.chat_search.cancel();
            // A running refresh deletes the index when it ends.
            if !app.chat_search.running() {
                return forget(app);
            }
        }
        SearchMsg::Kind(kind) => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                palette.search.kind = kind;
                palette.search.menu = None;
            }
            return again(app);
        }
        SearchMsg::Menu(menu) => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                palette.search.menu = menu;
            }
        }
        SearchMsg::Project(project) => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                palette.search.project = project;
                palette.search.menu = None;
                palette.search.listing = None;
                palette.search.files.clear();
                palette.search.found = Found::default();
            }
            return again(app);
        }
        SearchMsg::Agent(agent) => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                palette.search.agent = agent;
                palette.search.menu = None;
                palette.search.found = Found::default();
            }
            return again(app);
        }
        SearchMsg::Answered(request, result) => {
            let Some(palette) = app
                .keyboard
                .palette
                .as_mut()
                .filter(|p| p.search.request == request)
            else {
                return Task::none();
            };
            match result {
                Ok(results) => {
                    palette.search.found = results.found;
                    palette.search.files = results.files;
                    palette.search.listing = results.listing.or(palette.search.listing.take());
                    palette.search.error = None;
                }
                Err(error) => palette.search.error = Some(error),
            }
            super::relist(app);
            return preview(app);
        }
        SearchMsg::Read(path, seq, full, read) => {
            let Some(palette) = app.keyboard.palette.as_mut() else {
                return Task::none();
            };
            if palette.search.lines_for.as_ref() == Some(&(path, seq, full)) {
                match read {
                    Ok(lines) => palette.search.lines = lines,
                    Err(error) => palette.search.error = Some(error),
                }
            }
        }
        SearchMsg::ReadIt => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                palette.search.full = !palette.search.full;
            }
            return preview(app);
        }
        SearchMsg::Resume => return resume(app),
    }
    Task::none()
}

fn forget(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.chat_search.folder.clone() else {
        return Task::none();
    };
    if let Some(palette) = app.keyboard.palette.as_mut() {
        palette.search.found = Found::default();
        palette.search.lines.clear();
        palette.search.lines_for = None;
    }
    crate::work::perform(
        async move {
            dawsha_sessions::search::remove(&folder)
                .map_err(|error| format!("The chat index could not be deleted: {error}"))
        },
        |result| match result {
            Ok(()) => Msg::Commands(CommandMsg::Forgotten(None)),
            Err(error) => Msg::Commands(CommandMsg::Forgotten(Some(error))),
        },
    )
}
