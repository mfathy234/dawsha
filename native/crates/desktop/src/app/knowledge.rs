//! Knowledge as the person works with it: the shown project's facts, the form that adds or changes one, the questions
//! before anything is deleted, and the switches. All reading and writing is done off the window's thread.

use super::{notebook, notebook_links as links, prefs::change_settings, App, Msg};
use crate::knowledge_work::{self as work, Action, Done, Row, Scope, Totals, View};
use crate::pane::Kind;
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_knowledge::{place, Draft, Fact, Kind as FactKind, Source, State as FactState};
use dawsha_knowledge::{BODY_MAX, TITLE_MAX};
use iced::widget::text_editor;
use iced::Task;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// How often the start texts are written again, so age and gone files are noticed.
const REFRESH_EVERY: Duration = Duration::from_secs(600);

/// The one prompt "What did this session learn?" types.
pub const LEARN_PROMPT: &str = "What did you learn in this session that a later session should know about this project? Save at most three facts with knowledge_save, one per call. If there is nothing, say so.";

const TYPED: &str = "Send or clear what you typed first";
const NOT_IDLE: &str = "Wait until this session is idle, then ask it again.";
const NOT_AN_AGENT: &str = "Only a Claude or Codex session can be asked.";

/// What the form will do when it is saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    New,
    Edit(i64),
    Replace(i64),
}

/// The open add or edit form. Nothing is saved before the person saves it.
#[derive(Debug)]
pub struct Form {
    pub target: Target,
    /// The folder of the project the fact belongs to.
    pub project: String,
    pub kind: FactKind,
    pub title: String,
    pub body: text_editor::Content,
    pub why: String,
    /// Paths inside the project, separated by commas.
    pub files: String,
    /// Give it at the start of each session.
    pub pinned: bool,
}

/// A question before something is deleted. Nothing happens before [`KnowledgeMsg::Confirm`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Remove {
        id: i64,
        title: String,
        folder: String,
        name: String,
    },
    DeleteProject {
        /// The project as it was when the question was asked.
        key: String,
        folder: String,
        name: String,
        count: usize,
    },
    EmptyBin {
        folder: String,
        name: String,
        count: usize,
    },
}

fn facts(count: usize) -> String {
    format!("{count} {}", if count == 1 { "fact" } else { "facts" })
}

impl Ask {
    pub fn question(&self) -> String {
        match self {
            Ask::Remove { title, .. } => {
                format!("Remove \"{title}\"? It waits 30 days in the bin.")
            }
            Ask::DeleteProject { name, count, .. } => {
                format!(
                    "Delete all {} of {name}? This cannot be undone.",
                    facts(*count)
                )
            }
            Ask::EmptyBin { name, count, .. } => format!(
                "Delete the {} in the bin of {name} for good?",
                facts(*count)
            ),
        }
    }

    /// [`Ask::button`] under a name the screens may call.
    pub fn go_ahead(&self) -> String {
        self.button()
    }

    /// The words on the button that goes ahead.
    pub fn button(&self) -> String {
        match self {
            Ask::Remove { title, .. } => format!("Remove \"{title}\""),
            Ask::DeleteProject { name, count, .. } => {
                format!("Delete all {} of {name}", facts(*count))
            }
            Ask::EmptyBin { count, .. } => format!("Delete {} for good", facts(*count)),
        }
    }
}

/// Which facts the list shows.
#[derive(Debug, Clone, Default)]
pub struct Shown {
    pub query: String,
    pub kind: Option<FactKind>,
}

/// What the window keeps of Knowledge.
#[derive(Debug, Default)]
pub struct Knowledge {
    /// Where the facts are kept; None reads and writes nothing.
    pub folder: Option<PathBuf>,
    /// The person's home folder, which is never a project.
    pub home: Option<PathBuf>,
    /// The project of each folder a session was launched in, for the pane that is about to appear.
    pub(super) launched: HashMap<String, place::Place>,
    /// The saved project of the pane being restored now.
    pub(super) restoring: Option<place::Place>,
    /// The folder of the project the screens show.
    pub project: Option<String>,
    /// Its facts, once read.
    pub view: Option<View>,
    pub filter: Shown,
    pub selected: Option<i64>,
    pub form: Option<Form>,
    pub ask: Option<Ask>,
    pub bin_open: bool,
    /// Proposals waiting in all projects.
    pub waiting: usize,
    /// Why the last change or read did not happen.
    pub error: Option<String>,
    keys: HashMap<String, String>,
    /// The facts a new session of each project starts with, once read.
    pub starts: Option<HashMap<String, Vec<i64>>>,
    /// What the launches gave, until their panes show.
    pub launching: Vec<super::knowledge_started::Launch>,
    /// The job that saves the add line; its words are cleared when it is kept.
    adding: Option<(u64, String)>,
    /// How many facts each project holds, by its key, as of the last refresh.
    pub counts: HashMap<String, usize>,
    /// How many suggestions wait in each project, by its key.
    pub waits: HashMap<String, usize>,
    /// What each session started with, by its id.
    pub started: HashMap<u64, super::knowledge_started::Started>,
    /// The newest job, so an older one that ends later is ignored.
    asked: u64,
    saving: Option<u64>,
    refreshed: Option<Instant>,
}

impl Knowledge {
    /// The key a project's switches are kept under.
    pub fn key_of(&self, folder: &str) -> String {
        self.keys
            .get(folder)
            .cloned()
            .unwrap_or_else(|| place::key(folder))
    }

    /// How many suggestions wait in the project of `folder`.
    pub fn waits_in(&self, folder: &str) -> usize {
        self.waits.get(&self.key_of(folder)).copied().unwrap_or(0)
    }

    /// The first project that holds a suggestion, by its folder.
    pub fn any_waiting(&self) -> Option<String> {
        let waiting = self.waits.iter().filter(|(_, count)| **count > 0);
        waiting.map(|(folder, _)| folder).min().cloned()
    }

    /// The facts the search field and the kind filter leave, the newest first.
    pub fn listed(&self) -> Vec<&Row> {
        let query = self.filter.query.trim().to_lowercase();
        self.view
            .iter()
            .flat_map(|view| &view.rows)
            .filter(|row| self.filter.kind.is_none_or(|kind| row.fact.kind == kind))
            .filter(|row| {
                let fact = &row.fact;
                query.is_empty()
                    || [&fact.title, &fact.body, &fact.why]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&query))
            })
            .collect()
    }

    pub fn row(&self, id: i64) -> Option<&Row> {
        let view = self.view.as_ref()?;
        view.rows
            .iter()
            .chain(&view.bin)
            .find(|row| row.fact.id == id)
    }
}

/// What the person does with Knowledge.
#[derive(Debug, Clone)]
pub enum KnowledgeMsg {
    /// Show the facts of the project in this folder.
    Show(String),
    Search(String),
    Filter(Option<FactKind>),
    Select(Option<i64>),
    OpenBin(bool),
    AddBlank,
    /// Keep the words of the add line as a fact of the shown project, without the form.
    AddLine(String),
    /// Open the form filled with the text selected in the chat.
    AddFromChat,
    /// Open the form filled with a note, by its id.
    AddFromNote(String),
    EditOpen(i64),
    ReplaceOpen(i64),
    FormProject(String),
    FormKind(FactKind),
    FormTitle(String),
    FormBody(text_editor::Action),
    FormWhy(String),
    FormFiles(String),
    FormPinned(bool),
    FormSave,
    FormCancel,
    Keep(i64),
    /// Keep all the suggested facts the list shows.
    KeepAll(Vec<i64>),
    /// Say no to a proposal. It does not ask: it waits in the bin.
    Decline(i64),
    StillTrue(i64),
    Pin(i64, bool),
    Restore(i64),
    /// Undo one line of a fact's history.
    Undo(i64),
    AskRemove(i64),
    AskDeleteProject(String),
    AskEmptyBin,
    Confirm,
    CancelAsk,
    /// Switch Knowledge for the project in this folder.
    Enabled(String, bool),
    /// Let the project with key `reader` read this one, or not.
    Reader {
        owner: String,
        reader: String,
        allowed: bool,
    },
    Tool(usize, bool),
    AgentOn(Kind, bool),
    GiveAtStart(bool),
    /// How many facts one session may suggest.
    PerSession(u16),
    /// Ask a session to suggest what it learned.
    Learn(u64),
    LearnSubmit(u64),
    Loaded(u64, Result<Box<Done>, String>),
    /// An agent's call was done off the window's thread.
    Answered(Sender<Reply>, Box<super::knowledge_agents::Answer>),
    Refreshed(Result<Totals, String>),
}

fn msg(message: KnowledgeMsg) -> Msg {
    Msg::Knowledge(message)
}

/// What a job needs from the window; None when there is nowhere to keep facts.
fn scope(app: &App, project: String) -> Option<Scope> {
    Some(Scope {
        folder: app.knowledge.folder.clone()?,
        project,
        projects: app.settings.project_folders(),
        home: app.knowledge.home.clone(),
        settings: app.settings.knowledge.clone(),
        selected: app.knowledge.selected,
        now: crate::services::now_millis(),
    })
}

/// Makes a change in a project and reads the shown one again.
fn job(app: &mut App, project: String, action: Action) -> Task<Msg> {
    let Some(scope) = scope(app, project) else {
        return Task::none();
    };
    app.knowledge.asked += 1;
    let asked = app.knowledge.asked;
    crate::work::perform(
        async move { work::run(&scope, &action).map(Box::new) },
        move |done| msg(KnowledgeMsg::Loaded(asked, done)),
    )
}

/// A change in the shown project.
fn change(app: &mut App, action: Action) -> Task<Msg> {
    match app.knowledge.project.clone() {
        Some(project) => job(app, project, action),
        None => Task::none(),
    }
}

/// Reads the shown project again, after an agent changed it.
pub(super) fn reread(app: &mut App) -> Task<Msg> {
    change(app, Action::Read)
}

/// Writes the start texts again and counts what waits.
pub(super) fn refresh(app: &mut App) -> Task<Msg> {
    let Some(scope) = scope(app, String::new()) else {
        return Task::none();
    };
    app.knowledge.refreshed = Some(Instant::now());
    crate::work::perform(async move { work::refresh_all(&scope) }, |totals| {
        msg(KnowledgeMsg::Refreshed(totals))
    })
}

pub(super) fn tick(app: &mut App) -> Task<Msg> {
    super::knowledge_started::record(app);
    let due = app
        .knowledge
        .refreshed
        .is_none_or(|at| at.elapsed() >= REFRESH_EVERY);
    match due {
        true => refresh(app),
        false => Task::none(),
    }
}

fn loaded(app: &mut App, asked: u64, done: Result<Box<Done>, String>) {
    let saving = app.knowledge.saving.take_if(|at| *at == asked).is_some();
    match done {
        Err(error) => app.knowledge.error = Some(error),
        Ok(done) => {
            app.knowledge.waiting = done.waiting;
            if saving && done.refused.is_none() {
                app.knowledge.form = None;
            }
            let words = app.knowledge.adding.take_if(|(at, _)| *at == asked);
            let added = words.is_some();
            if let Some((_, words)) = words.filter(|_| done.refused.is_none()) {
                // Only the field the words came from is emptied.
                for draft in [&mut app.notebook.draft, &mut app.notebook.tab_draft] {
                    if draft.trim() == words {
                        draft.clear();
                    }
                }
            }
            super::knowledge_started::written(app, &done.view);
            let latest = asked == app.knowledge.asked;
            // A refused save says why even when a later read ends first.
            if latest || ((saving || added) && done.refused.is_some()) {
                app.knowledge.error = done.refused;
            }
            if latest {
                app.knowledge.view = Some(done.view);
                hold_selection(app);
            }
        }
    }
}

/// Keeps the open fact the chosen one, so a fact an agent saves later does not take its place.
fn hold_selection(app: &mut App) {
    let held = &app.knowledge;
    if held.selected.is_some_and(|id| held.row(id).is_some()) {
        return;
    }
    let first = held.listed().first().map(|row| row.fact.id);
    app.knowledge.selected = first;
}

/// The first line of a text as a title, and the rest as the body, within the limits.
fn split(text: &str) -> (String, String) {
    let text = text.trim();
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    let title: String = first.trim().chars().take(TITLE_MAX).collect();
    let rest = match first.trim().chars().count() > TITLE_MAX {
        true => text,
        false => rest.trim(),
    };
    (title, rest.chars().take(BODY_MAX).collect())
}

fn blank(project: String, title: String, body: &str) -> Form {
    Form {
        target: Target::New,
        project,
        kind: FactKind::Rule,
        title,
        body: text_editor::Content::with_text(body),
        why: String::new(),
        files: String::new(),
        pinned: true,
    }
}

fn filled(project: String, fact: &Fact, target: Target) -> Form {
    let files: Vec<&str> = fact.files.iter().map(|file| file.path.as_str()).collect();
    Form {
        target,
        kind: fact.kind,
        why: fact.why.clone(),
        files: files.join(", "),
        pinned: fact.pinned,
        ..blank(project, fact.title.clone(), &fact.body)
    }
}

fn open_form(app: &mut App, form: Form) {
    app.notebook.fact_more = false;
    app.knowledge.error = None;
    app.knowledge.form = Some(form);
}

/// The folder a new fact goes to when nothing names one.
fn default_project(app: &App) -> Option<String> {
    app.knowledge
        .project
        .clone()
        .or_else(|| app.settings.folder.clone())
}

fn add_blank(app: &mut App) {
    if let Some(project) = default_project(app) {
        open_form(app, blank(project, String::new(), ""));
    }
}

fn add_from_chat(app: &mut App) {
    let (title, body) = split(&super::chat_select::selected_text(app));
    let project = app
        .chat
        .active_session()
        .and_then(|session| links::pane_project(app, session))
        .or_else(|| default_project(app));
    if let (false, Some(project)) = (title.is_empty(), project) {
        open_form(app, blank(project, title, &body));
    }
}

fn add_from_note(app: &mut App, id: &str) {
    let Some(note) = notebook::find(app, id) else {
        return;
    };
    let (title, body) = split(&format!(
        "{}\n{}",
        note.text,
        crate::note_blocks::for_agents(&note.body)
    ));
    let project = note.project.clone().or_else(|| default_project(app));
    if let Some(project) = project {
        open_form(app, blank(project, title, &body));
    }
}

fn open_existing(app: &mut App, id: i64, replace: bool) {
    let target = match replace {
        true => Target::Replace(id),
        false => Target::Edit(id),
    };
    let form = app
        .knowledge
        .project
        .clone()
        .zip(app.knowledge.row(id))
        .map(|(project, row)| filled(project, &row.fact, target));
    if let Some(form) = form {
        open_form(app, form);
    }
}

fn draft(form: &Form) -> Draft {
    let files = form
        .files
        .split([',', '\n'])
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect();
    Draft {
        kind: form.kind,
        title: form.title.clone(),
        body: form.body.text(),
        why: form.why.clone(),
        files,
        replaces: match form.target {
            Target::Replace(id) => Some(id),
            _ => None,
        },
    }
}

/// Saves the form; it stays open when the save is refused.
fn save(app: &mut App) -> Task<Msg> {
    let Some(form) = &app.knowledge.form else {
        return Task::none();
    };
    let project = form.project.clone();
    let action = match form.target {
        Target::Edit(id) => Action::Edit(id, draft(form)),
        Target::New | Target::Replace(_) => Action::Add(draft(form), form.pinned),
    };
    switch_to(app, &project);
    app.knowledge.saving = Some(app.knowledge.asked + 1);
    job(app, project, action)
}

/// Keeps the add line's words as a rule from the person.
fn add_line(app: &mut App, words: String) -> Task<Msg> {
    let (title, body) = split(&words);
    if title.is_empty() {
        return Task::none();
    }
    let draft = Draft {
        body,
        ..Draft::new(FactKind::Rule, title)
    };
    app.knowledge.adding = Some((app.knowledge.asked + 1, words.trim().to_owned()));
    change(app, Action::Add(draft, true))
}

fn edit_form(app: &mut App, how: impl FnOnce(&mut Form)) {
    if let Some(form) = &mut app.knowledge.form {
        how(form);
    }
}

/// Points the screens at a project; nothing read or asked about another one stays.
fn switch_to(app: &mut App, project: &str) {
    if app.knowledge.project.as_deref() != Some(project) {
        let held = &mut app.knowledge;
        held.view = None;
        held.selected = None;
        held.ask = None;
        held.filter = Shown::default();
        held.bin_open = false;
        held.error = None;
    }
    app.knowledge.project = Some(project.to_owned());
}

fn show(app: &mut App, project: String) -> Task<Msg> {
    switch_to(app, &project);
    job(app, project, Action::Read)
}

/// The shown project's folder and what was read of it.
fn shown_view(app: &App) -> Option<(String, &View)> {
    let folder = app.knowledge.project.clone()?;
    Some((folder, app.knowledge.view.as_ref()?))
}

fn ask_remove(app: &mut App, id: i64) {
    let ask = shown_view(app)
        .zip(app.knowledge.row(id))
        .filter(|(_, row)| row.fact.state != FactState::Removed)
        .map(|((folder, view), row)| Ask::Remove {
            id,
            title: row.fact.title.clone(),
            folder,
            name: view.name.clone(),
        });
    app.knowledge.ask = ask;
}

/// The question to delete a project's facts needs that project read, for the count.
fn ask_delete(app: &mut App, folder: String) {
    let key = app.knowledge.key_of(&folder);
    let read = app.knowledge.view.as_ref().filter(|view| view.key == key);
    let count = match read {
        Some(view) => Some(view.rows.len() + view.bin.len()),
        None => app.knowledge.counts.get(&key).copied(),
    };
    app.knowledge.ask = count.map(|count| Ask::DeleteProject {
        key,
        name: work::name_of(&folder),
        count,
        folder,
    });
}

fn ask_empty(app: &mut App) {
    let ask = shown_view(app)
        .filter(|(_, view)| !view.bin.is_empty())
        .map(|(folder, view)| Ask::EmptyBin {
            folder,
            name: view.name.clone(),
            count: view.bin.len(),
        });
    app.knowledge.ask = ask;
}

fn confirm(app: &mut App) -> Task<Msg> {
    match app.knowledge.ask.take() {
        None => Task::none(),
        Some(Ask::Remove { id, folder, .. }) => job(app, folder, Action::Remove(id)),
        Some(Ask::EmptyBin { folder, .. }) => job(app, folder, Action::EmptyBin),
        Some(Ask::DeleteProject { folder, key, .. }) => {
            change_settings(app, |s| s.knowledge = s.knowledge.without_readers_of(&key));
            job(app, folder, Action::DeleteProject(key))
        }
    }
}

/// Saves a switch, then writes the start texts so the next session follows it.
fn switched(app: &mut App, how: impl FnOnce(&mut crate::settings::Settings)) -> Task<Msg> {
    change_settings(app, how);
    Task::batch([refresh(app), reread(app)])
}

fn enabled(app: &mut App, folder: &str, on: bool) -> Task<Msg> {
    let home = app.knowledge.home.as_deref();
    let key = work::place_of(folder, &app.settings.project_folders(), home).key;
    app.knowledge.keys.insert(folder.to_owned(), key.clone());
    switched(app, |s| s.knowledge = s.knowledge.with_project(&key, on))
}

fn agent_on(app: &mut App, kind: Kind, on: bool) -> Task<Msg> {
    switched(app, |s| match kind {
        Kind::Claude => s.knowledge.claude = on,
        Kind::Codex => s.knowledge.codex = on,
        Kind::Antigravity | Kind::Shell => {}
    })
}

/// Tells the agent what became of its call, and shows what it changed.
fn answered(
    app: &mut App,
    reply: &Sender<Reply>,
    answer: super::knowledge_agents::Answer,
) -> Task<Msg> {
    super::session_tools::answer(app, reply, answer.result);
    match answer.waiting {
        Some(waiting) => {
            app.knowledge.waiting = waiting;
            reread(app)
        }
        None => Task::none(),
    }
}

/// Why a session cannot be asked now.
fn busy(app: &App, session: SessionId) -> Option<String> {
    let pane = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session && !pane.ended());
    let Some(pane) = pane else {
        return Some(crate::prompt_guard::GONE.into());
    };
    if !matches!(pane.kind, Kind::Claude | Kind::Codex) {
        return Some(NOT_AN_AGENT.into());
    }
    let working = super::sidebar::sessions(app)
        .into_iter()
        .any(|s| s.id == session.0 && s.state == crate::frame::model::State::Working);
    super::pr_watch::refusal_of(pane).or_else(|| working.then(|| NOT_IDLE.into()))
}

/// Types the prompt into an idle session; Enter follows after the agent's paste delay.
fn learn(app: &mut App, session: u64) -> Task<Msg> {
    let session = SessionId(session);
    let typed = super::carry_on::drafted(app, session).then(|| TYPED.to_string());
    if let Some(why) = busy(app, session).or(typed) {
        app.status = why;
        return Task::none();
    }
    let kind = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == session)
        .map(|pane| pane.kind);
    let (Some(kind), Some(bytes)) = (kind, crate::chat::composer_bytes(LEARN_PROMPT)) else {
        return Task::none();
    };
    app.send(Message::Input { session, bytes });
    let delay = super::chat::submit_delay_of(kind);
    crate::work::perform(async move { std::thread::sleep(delay) }, move |()| {
        msg(KnowledgeMsg::LearnSubmit(session.0))
    })
}

/// Presses Enter, unless the session started working or asks something since the text was typed.
fn learn_submit(app: &mut App, session: u64) {
    let session = SessionId(session);
    if let Some(why) = busy(app, session) {
        app.status = why;
        return;
    }
    app.send(Message::Input {
        session,
        bytes: crate::chat::SUBMIT.to_vec(),
    });
}

/// Who the session in a pane is, as the facts it suggests record it.
pub fn source_of(app: &App, session: SessionId) -> Option<Source> {
    let pane = app.panes.iter().find(|p| p.snapshot.session == session)?;
    let started = pane.launch.as_ref().map_or(0, |launch| launch.started_at);
    Some(Source {
        agent: pane.kind.agent().unwrap_or_default().to_owned(),
        session: pane.agent_session.clone().unwrap_or_default(),
        pane: format!("{}:{started}", session.0),
        title: pane.name.clone(),
    })
}

fn form_message(app: &mut App, message: KnowledgeMsg) {
    match message {
        KnowledgeMsg::AddBlank => add_blank(app),
        KnowledgeMsg::AddFromChat => add_from_chat(app),
        KnowledgeMsg::AddFromNote(id) => add_from_note(app, &id),
        KnowledgeMsg::EditOpen(id) => open_existing(app, id, false),
        KnowledgeMsg::ReplaceOpen(id) => open_existing(app, id, true),
        KnowledgeMsg::FormProject(project) => edit_form(app, |f| f.project = project),
        KnowledgeMsg::FormKind(kind) => edit_form(app, |f| f.kind = kind),
        KnowledgeMsg::FormTitle(title) => edit_form(app, |f| f.title = title),
        KnowledgeMsg::FormBody(action) => edit_form(app, |f| f.body.perform(action)),
        KnowledgeMsg::FormWhy(why) => edit_form(app, |f| f.why = why),
        KnowledgeMsg::FormFiles(files) => edit_form(app, |f| f.files = files),
        KnowledgeMsg::FormPinned(on) => edit_form(app, |f| f.pinned = on),
        KnowledgeMsg::FormCancel => app.knowledge.form = None,
        _ => {}
    }
}

pub(super) fn update(app: &mut App, message: KnowledgeMsg) -> Task<Msg> {
    match message {
        KnowledgeMsg::Show(project) => return show(app, project),
        KnowledgeMsg::Search(query) => app.knowledge.filter.query = query,
        KnowledgeMsg::Filter(kind) => app.knowledge.filter.kind = kind,
        KnowledgeMsg::Select(id) => {
            app.knowledge.selected = id;
            return reread(app);
        }
        KnowledgeMsg::OpenBin(open) => app.knowledge.bin_open = open,
        KnowledgeMsg::FormSave => return save(app),
        KnowledgeMsg::AddLine(words) => return add_line(app, words),
        KnowledgeMsg::Keep(id) => return change(app, Action::Keep(id)),
        KnowledgeMsg::KeepAll(ids) => return change(app, Action::KeepAll(ids)),
        KnowledgeMsg::Decline(id) => return change(app, Action::Decline(id)),
        KnowledgeMsg::StillTrue(id) => return change(app, Action::StillTrue(id)),
        KnowledgeMsg::Pin(id, on) => return change(app, Action::Pin(id, on)),
        KnowledgeMsg::Restore(id) => return change(app, Action::Restore(id)),
        KnowledgeMsg::Undo(entry) => return change(app, Action::Undo(entry)),
        KnowledgeMsg::AskRemove(id) => ask_remove(app, id),
        KnowledgeMsg::AskDeleteProject(folder) => ask_delete(app, folder),
        KnowledgeMsg::AskEmptyBin => ask_empty(app),
        KnowledgeMsg::Confirm => return confirm(app),
        KnowledgeMsg::CancelAsk => app.knowledge.ask = None,
        KnowledgeMsg::Enabled(folder, on) => return enabled(app, &folder, on),
        KnowledgeMsg::Reader {
            owner,
            reader,
            allowed,
        } => {
            return switched(app, |s| {
                s.knowledge = s.knowledge.with_reader(&owner, &reader, allowed);
            })
        }
        KnowledgeMsg::Tool(tool, on) => {
            change_settings(app, |s| {
                s.session_tools = s.session_tools.with_knowledge_tool(tool, on);
            });
        }
        KnowledgeMsg::AgentOn(kind, on) => return agent_on(app, kind, on),
        KnowledgeMsg::GiveAtStart(on) => return switched(app, |s| s.knowledge.give_at_start = on),
        KnowledgeMsg::PerSession(most) => change_settings(app, |s| s.knowledge.per_session = most),
        KnowledgeMsg::Learn(session) => return learn(app, session),
        KnowledgeMsg::LearnSubmit(session) => learn_submit(app, session),
        KnowledgeMsg::Loaded(asked, done) => loaded(app, asked, done),
        KnowledgeMsg::Answered(reply, answer) => return answered(app, &reply, *answer),
        KnowledgeMsg::Refreshed(Ok(totals)) => {
            app.knowledge.waiting = totals.waiting;
            app.knowledge.keys = totals.keys;
            app.knowledge.starts = Some(totals.starts);
            app.knowledge.counts = totals.counts;
            app.knowledge.waits = totals.waits;
        }
        KnowledgeMsg::Refreshed(Err(error)) => app.status = error,
        form => form_message(app, form),
    }
    Task::none()
}
