//! The Notes page and the Notes tab: what is open on them, the edits, and saving them away from the window's thread.

pub mod diagrams;

use super::knowledge::KnowledgeMsg;
use super::{notebook_links as links, prefs, App, Layout, Msg};
use crate::home_todos::{self as todos, HomeTodo};
use crate::note_blocks::{self, Block};
use crate::notebook::{self, Link, Linked};
use iced::widget::text_editor::{self, Action, Content};
use iced::widget::{operation, Id};
use iced::Task;
use std::time::{Duration, Instant};

/// Typing is saved once it pauses this long, and at the latest this long after it began.
const QUIET: Duration = Duration::from_millis(700);
const LATEST: Duration = Duration::from_secs(5);

/// The title of a note added with nothing typed.
const NEW_NOTE: &str = "New note";
/// The add field of the page, and of the tab.
pub const ADD_FIELD: &str = "notebook-add";
pub const TAB_FIELD: &str = "notebook-tab-add";

/// Which half of the page is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shown {
    #[default]
    Tasks,
    Notes,
    Knowledge,
}

/// The items the page is narrowed to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Everything,
    Project(String),
    General,
}

impl Scope {
    pub fn holds(&self, item: &HomeTodo) -> bool {
        match self {
            Self::Everything => true,
            Self::Project(folder) => item
                .project
                .as_deref()
                .is_some_and(|project| crate::recent::same(project, folder)),
            Self::General => item.project.is_none(),
        }
    }
}

/// The open list, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Menu {
    DraftProject,
    /// The projects the page's switch has no room for.
    Scopes,
    Links(String),
    Project(String),
    /// Who may read the knowledge of the project in this folder.
    Readers(String),
}

/// The item whose words are being edited.
#[derive(Debug)]
pub struct Editing {
    pub id: String,
    pub title: Content,
    /// The body as its blocks, each block of words with its own text box.
    pub parts: Vec<Part>,
}

#[derive(Debug)]
pub struct Part {
    pub block: Block,
    /// Empty for a block that is not words.
    pub content: Content,
}

impl Editing {
    fn of(item: &HomeTodo) -> Self {
        Self {
            id: item.id.clone(),
            title: Content::with_text(&item.text),
            parts: parts(&item.body),
        }
    }

    fn blocks(&self) -> Vec<Block> {
        self.parts.iter().map(|part| part.block.clone()).collect()
    }

    pub fn diagrams(&self) -> Vec<String> {
        self.parts
            .iter()
            .filter_map(|part| match &part.block {
                Block::Diagram(fence) => Some(fence.text().to_string()),
                Block::Text(_) | Block::Drawing(_) => None,
            })
            .collect()
    }

    pub fn drawings(&self) -> Vec<String> {
        self.parts
            .iter()
            .filter_map(|part| match &part.block {
                Block::Drawing(sketch) => Some(sketch.named.id.clone()),
                Block::Text(_) | Block::Diagram(_) => None,
            })
            .collect()
    }
}

fn parts(body: &str) -> Vec<Part> {
    let blocks = note_blocks::split(body);
    (0..blocks.len())
        .map(|at| Part {
            content: match &blocks[at] {
                Block::Text(_) => Content::with_text(note_blocks::shown(&blocks, at)),
                Block::Diagram(_) | Block::Drawing(_) => Content::new(),
            },
            block: blocks[at].clone(),
        })
        .collect()
}

#[derive(Debug, Default)]
pub struct Notebook {
    pub shown: Shown,
    pub scope: Scope,
    pub draft: String,
    /// The project picked for the next item; None follows the scope and the session.
    pub draft_project: Option<Option<String>>,
    pub tab_draft: String,
    pub tab_note: bool,
    /// Whether the tab shows the project's knowledge.
    pub tab_facts: bool,
    /// Whether the fact form shows its text, why and files.
    pub fact_more: bool,
    /// The suggestion whose text the tab shows whole.
    pub fact_open: Option<i64>,
    /// Whether the next item of the tab is left unlinked.
    pub tab_unlinked: bool,
    pub editing: Option<Editing>,
    pub menu: Option<Menu>,
    /// The item the delete question is about.
    pub asking: Option<String>,
    pub diagrams: diagrams::Diagrams,
    /// When the first and the last unsaved change were made.
    pub(super) unsaved: Option<(Instant, Instant)>,
    /// Whether this run changed the list, so that quitting writes it once more.
    touched: bool,
}

#[derive(Debug, Clone)]
pub enum NotebookMsg {
    Show(Shown),
    Narrow(Scope),
    Draft(String),
    DraftProject(Option<String>),
    Menu(Option<Menu>),
    Add,
    TabDraft(String),
    TabNote(bool),
    TabFacts(bool),
    FactMore(bool),
    FactOpen(Option<i64>),
    TabLink(bool),
    TabAdd,
    /// Open an item to edit it.
    Open(String),
    Close,
    Check(String),
    Title(Action),
    /// Typing in the block of words at this place of the open note.
    Body(usize, Action),
    Diagram(diagrams::DiagramMsg),
    Project(String, Option<String>),
    Link(String, Linked),
    Unlink(String, Link),
    Hide(String, bool),
    /// Put the item into the prompt of the pane at this place.
    Send(String, usize),
    Ask(String),
    KeepIt,
    Delete(String),
    AllNotes,
    /// Open the page on the knowledge of this project.
    AllFacts(String),
    /// Open the page on the facts that wait for a yes, which is what the number beside Notes counts.
    WaitingFacts,
    /// Ask before the knowledge of the project in this folder is deleted.
    ForgetFacts(String),
    Saved(Result<(), String>),
}

fn now() -> i64 {
    crate::services::now_millis()
}

pub(crate) fn find<'a>(app: &'a App, id: &str) -> Option<&'a HomeTodo> {
    app.settings.home_todos.iter().find(|item| item.id == id)
}

/// The project a new item of the page goes to.
pub(crate) fn draft_project(app: &App) -> Option<String> {
    if let Some(picked) = &app.notebook.draft_project {
        return picked.clone();
    }
    match &app.notebook.scope {
        Scope::Project(folder) => Some(folder.clone()),
        Scope::General => None,
        Scope::Everything => app
            .panes
            .get(app.focused)
            .and_then(|pane| links::pane_project(app, pane.snapshot.session)),
    }
}

/// The project whose knowledge the page shows: the chosen one, else the focused session's, else the first added.
pub(crate) fn facts_folder(app: &App) -> Option<String> {
    if let Scope::Project(folder) = &app.notebook.scope {
        return Some(folder.clone());
    }
    app.panes
        .get(app.focused)
        .and_then(|pane| links::pane_project(app, pane.snapshot.session))
        .or_else(|| app.settings.folder.clone())
        .or_else(|| app.settings.project_folders().into_iter().next())
}

/// What a press on a page's name does: Notes with a number opens what the number counts.
pub(crate) fn page_press(app: &App, page: crate::page_bar::Page) -> Msg {
    match page {
        crate::page_bar::Page::Notes if app.knowledge.waiting > 0 => {
            Msg::Notebook(NotebookMsg::WaitingFacts)
        }
        _ => Msg::SetLayout(page.layout()),
    }
}

/// The first of `folders` with a suggestion waiting; the project already in view is asked first.
fn first_waiting(
    folders: impl IntoIterator<Item = String>,
    waits: impl Fn(&str) -> usize,
) -> Option<String> {
    folders.into_iter().find(|folder| waits(folder) > 0)
}

/// Reads the facts again when the page comes back with Knowledge shown.
pub(super) fn shown_again(app: &mut App) -> Task<Msg> {
    match app.notebook.shown {
        Shown::Knowledge => show_facts(app),
        _ => Task::none(),
    }
}

fn show_facts(app: &mut App) -> Task<Msg> {
    match facts_folder(app) {
        Some(folder) => Task::done(Msg::Knowledge(KnowledgeMsg::Show(folder))),
        None => Task::none(),
    }
}

/// The tab shows the knowledge of the focused session's project.
fn show_tab_facts(app: &mut App) -> Task<Msg> {
    let project = app
        .panes
        .get(app.focused)
        .and_then(|pane| links::pane_project(app, pane.snapshot.session));
    match project {
        Some(folder) => Task::done(Msg::Knowledge(KnowledgeMsg::Show(folder))),
        None => Task::none(),
    }
}

/// The note the page's editor shows: the open one, else the first of the scope.
pub(crate) fn page_note(app: &App) -> Option<&HomeTodo> {
    let shown = |item: &&HomeTodo| item.note && app.notebook.scope.holds(item);
    app.notebook
        .editing
        .as_ref()
        .and_then(|editing| find(app, &editing.id))
        .filter(shown)
        .or_else(|| app.settings.home_todos.iter().find(shown))
}

/// Keeps the editor on the note the page shows.
pub(super) fn settle(app: &mut App) {
    // A note opened in the tab stays, whatever the page is narrowed to.
    let in_tab = app.layout != Layout::Notes && app.notebook.editing.is_some();
    if app.notebook.shown != Shown::Notes || in_tab {
        return;
    }
    let shown = page_note(app).map(|item| item.id.clone());
    if shown != app.notebook.editing.as_ref().map(|e| e.id.clone()) {
        open(app, shown.as_deref());
    }
}

pub(super) fn open(app: &mut App, id: Option<&str>) {
    app.notebook.editing = id.and_then(|id| find(app, id)).map(Editing::of);
    app.notebook.menu = None;
}

/// Reads the open item again after something other than the editor changed it.
pub(super) fn reread(app: &mut App, id: &str) {
    if app.notebook.editing.as_ref().is_some_and(|e| e.id == id) {
        open(app, Some(id));
    }
}

fn mark(app: &mut App) {
    let at = Instant::now();
    let first = app.notebook.unsaved.map_or(at, |(first, _)| first);
    app.notebook.unsaved = Some((first, at));
    app.notebook.touched = true;
}

/// Takes `next` as the list and writes it, away from the window's thread.
pub(super) fn commit(app: &mut App, next: Vec<HomeTodo>) -> Task<Msg> {
    if next == app.settings.home_todos {
        return Task::none();
    }
    app.settings.home_todos = next;
    mark(app);
    super::orch_inbox::changed(app);
    save(app)
}

/// Takes `next` as the list and leaves the writing to the tick, so that typing is not written per key.
fn typed(app: &mut App, next: Vec<HomeTodo>) {
    if next != app.settings.home_todos {
        app.settings.home_todos = next;
        mark(app);
    }
}

fn save(app: &mut App) -> Task<Msg> {
    app.notebook.unsaved = None;
    let Some(path) = app.settings_file.clone() else {
        return Task::none();
    };
    app.settings.home_todos = links::refreshed(app, &app.settings.home_todos);
    let write = prefs::prepare_write(path, &app.settings);
    crate::work::perform(async move { write() }, |result| {
        Msg::Notebook(NotebookMsg::Saved(result))
    })
}

/// Writes what typing left unsaved once it pauses. Idle costs nothing.
pub(super) fn tick(app: &mut App, at: Instant) -> Task<Msg> {
    match app.notebook.unsaved {
        Some((first, last)) if at >= last + QUIET || at >= first + LATEST => save(app),
        _ => Task::none(),
    }
}

/// The window is closing: the list is written before it goes.
pub(super) fn flush(app: &mut App) {
    if app.notebook.touched {
        app.notebook.unsaved = None;
        app.settings.home_todos = links::refreshed(app, &app.settings.home_todos);
        prefs::save_now(app);
    }
}

fn change(app: &mut App, id: &str, how: impl Fn(&HomeTodo) -> HomeTodo) -> Task<Msg> {
    let next = notebook::changed(&app.settings.home_todos, id, now(), how);
    commit(app, next)
}

/// Adds an item and returns its id, or says why the list did not take it.
fn add(app: &mut App, item: HomeTodo) -> Option<(String, Task<Msg>)> {
    let next = todos::put(&app.settings.home_todos, item);
    if next.len() <= app.settings.home_todos.len() {
        app.status = "The list is full. Delete or clear some items first.".to_string();
        return None;
    }
    let id = next[0].id.clone();
    Some((id, commit(app, next)))
}

fn focus(id: &'static str) -> Task<Msg> {
    operation::focus(Id::new(id))
}

/// The newest note, when it is one of `project` that nobody has written in yet.
fn untouched(app: &App, project: Option<&str>) -> Option<String> {
    let newest = app.settings.home_todos.iter().find(|item| item.note)?;
    let same = match (newest.project.as_deref(), project) {
        (Some(a), Some(b)) => crate::recent::same(a, b),
        (a, b) => a == b,
    };
    let blank = newest.text == NEW_NOTE && newest.body.is_empty() && newest.author.is_none();
    (same && blank).then(|| newest.id.clone())
}

/// Opens a new note with its title selected, so that typing names it.
fn blank_note(app: &mut App, project: Option<String>, links: Vec<Linked>) -> Task<Msg> {
    let (id, saved) = match untouched(app, project.as_deref()) {
        Some(id) => (id, Task::none()),
        None => {
            let item = HomeTodo {
                text: NEW_NOTE.to_string(),
                note: true,
                project,
                links,
                created_at: now(),
                ..HomeTodo::default()
            };
            match add(app, item) {
                Some(added) => added,
                None => return Task::none(),
            }
        }
    };
    open(app, Some(&id));
    if let Some(editing) = app.notebook.editing.as_mut() {
        editing.title.perform(Action::SelectAll);
    }
    Task::batch([saved, focus(crate::ui::NOTE_TITLE)])
}

/// Narrows the page to where the item is, when it would not be shown.
pub(super) fn reveal(app: &mut App, id: &str) {
    let Some(item) = find(app, id) else {
        return;
    };
    if !app.notebook.scope.holds(item) {
        let project = item.project.clone();
        app.notebook.scope = project.map_or(Scope::General, Scope::Project);
    }
}

/// Keeps what was typed as a fact at once. The words stay until the save is done, so a refusal loses nothing.
fn fact_add(app: &mut App) -> Task<Msg> {
    let words = app.notebook.draft.trim().to_owned();
    if words.is_empty() {
        return focus(ADD_FIELD);
    }
    super::update(app, Msg::Knowledge(KnowledgeMsg::AddLine(words)))
}

/// Add with nothing typed: a new note to write in, else the cursor in the field.
fn page_blank(app: &mut App) -> Task<Msg> {
    if app.notebook.shown != Shown::Notes {
        return focus(ADD_FIELD);
    }
    app.notebook.draft.clear();
    let task = blank_note(app, draft_project(app), Vec::new());
    if let Some(id) = app.notebook.editing.as_ref().map(|e| e.id.clone()) {
        reveal(app, &id);
    }
    task
}

fn page_add(app: &mut App) -> Task<Msg> {
    if app.notebook.shown == Shown::Knowledge {
        return fact_add(app);
    }
    let note = app.notebook.shown == Shown::Notes;
    let Some(text) = notebook::clean_title(&app.notebook.draft) else {
        return page_blank(app);
    };
    let item = HomeTodo {
        text,
        note,
        project: draft_project(app),
        created_at: now(),
        ..HomeTodo::default()
    };
    let Some((id, saved)) = add(app, item) else {
        return Task::none();
    };
    app.notebook.draft.clear();
    reveal(app, &id);
    if note {
        open(app, Some(&id));
    }
    saved
}

/// Keeps what the tab's field holds as a fact of the focused session's project.
fn tab_fact_add(app: &mut App) -> Task<Msg> {
    let session = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    let Some(folder) = session.and_then(|session| links::pane_project(app, session)) else {
        return Task::none();
    };
    let words = app.notebook.tab_draft.trim().to_owned();
    if words.is_empty() {
        return focus(TAB_FIELD);
    }
    let shown = match app.knowledge.project.as_deref() == Some(folder.as_str()) {
        true => Task::none(),
        false => super::update(app, Msg::Knowledge(KnowledgeMsg::Show(folder))),
    };
    let added = super::update(app, Msg::Knowledge(KnowledgeMsg::AddLine(words)));
    Task::batch([shown, added])
}

fn tab_add(app: &mut App) -> Task<Msg> {
    if app.notebook.tab_facts {
        return tab_fact_add(app);
    }
    let session = app.panes.get(app.focused).map(|pane| pane.snapshot.session);
    let project = session.and_then(|session| links::pane_project(app, session));
    let link = links::session_link(app, app.focused).filter(|_| !app.notebook.tab_unlinked);
    let links: Vec<Linked> = link.into_iter().collect();
    let note = app.notebook.tab_note;
    let Some(text) = notebook::clean_title(&app.notebook.tab_draft) else {
        if !note {
            return focus(TAB_FIELD);
        }
        app.notebook.tab_draft.clear();
        return blank_note(app, project, links);
    };
    let item = HomeTodo {
        text,
        note,
        project,
        links,
        created_at: now(),
        ..HomeTodo::default()
    };
    let Some((id, saved)) = add(app, item) else {
        return Task::none();
    };
    app.notebook.tab_draft.clear();
    if note {
        open(app, Some(&id));
    }
    saved
}

/// The words an item puts into a prompt.
fn prompt_text(item: &HomeTodo) -> String {
    if item.body.trim().is_empty() {
        item.text.clone()
    } else {
        format!(
            "{}\n\n{}",
            item.text,
            crate::note_blocks::for_agents(&item.body).trim_end()
        )
    }
}

fn send(app: &mut App, id: &str, index: usize) -> Task<Msg> {
    let Some(item) = find(app, id) else {
        return Task::none();
    };
    let Some(link) = links::session_link(app, index) else {
        app.status = "That session is not open any more.".to_string();
        return Task::none();
    };
    let text = notebook::clean_body(&prompt_text(item));
    match super::pr_watch::insert_into_pane(app, index, &text) {
        Ok(name) => app.status = format!("Added to the prompt of {name}. It is not sent yet."),
        Err(why) => {
            app.status = why;
            return Task::none();
        }
    }
    let saved = change(app, id, |item| notebook::linked(item, link.clone()));
    if app.layout == Layout::Notes {
        return Task::batch([saved, super::update(app, Msg::HomeOpen(index))]);
    }
    saved
}

fn title(app: &mut App, action: Action) {
    // The title is one line.
    if matches!(action, Action::Edit(text_editor::Edit::Enter)) {
        return;
    }
    let edits = action.is_edit();
    let Some(editing) = app.notebook.editing.as_mut() else {
        return;
    };
    editing.title.perform(action);
    if !edits {
        return;
    }
    let (id, text) = (editing.id.clone(), editing.title.text());
    // A blank title is a title being retyped: the item keeps the last one.
    let Some(title) = notebook::clean_title(&text) else {
        return;
    };
    let next = notebook::changed(&app.settings.home_todos, &id, now(), |item| HomeTodo {
        text: title.clone(),
        ..item.clone()
    });
    typed(app, next);
}

/// The note's body after the box at `at` came to hold its text, cut there when it would not fit.
fn retyped(blocks: &[Block], at: usize, text: &str) -> (Vec<Block>, bool) {
    let next = note_blocks::typed(blocks, at, text);
    let over = note_blocks::join(&next)
        .chars()
        .count()
        .saturating_sub(notebook::BODY_MAX);
    if over == 0 {
        return (next, false);
    }
    let room = text.chars().count().saturating_sub(over);
    let cut: String = text.chars().take(room).collect();
    (note_blocks::typed(blocks, at, &cut), true)
}

fn body(app: &mut App, at: usize, action: Action) -> Task<Msg> {
    let edits = action.is_edit();
    let Some(editing) = app.notebook.editing.as_mut() else {
        return Task::none();
    };
    // A box among pictures is as tall as its words, so the sheet is what scrolls.
    if editing.parts.len() > 1 {
        if let Some(scrolled) = diagrams::scroll_around(diagrams::SHEET, &action) {
            return scrolled;
        }
    }
    let blocks = editing.blocks();
    let Some(part) = editing.parts.get_mut(at) else {
        return Task::none();
    };
    part.content.perform(action);
    if !edits {
        return Task::none();
    }
    let (next, full) = retyped(&blocks, at, &part.content.text());
    part.block = next[at].clone();
    let id = editing.id.clone();
    if full {
        app.status = "A note holds 20,000 characters; the rest is not saved.".to_string();
    }
    let body = notebook::clean_body(&note_blocks::join(&next));
    if let Some(item) = find(app, &id) {
        let agent = item.author.is_some();
        let gone = crate::drawing::lifecycle::dropped(&item.body, &body, &id, agent);
        app.drawing.dropped.extend(gone);
    }
    let next = notebook::changed(&app.settings.home_todos, &id, now(), |item| HomeTodo {
        body: body.clone(),
        ..item.clone()
    });
    typed(app, next);
    Task::none()
}

fn delete(app: &mut App, id: &str) -> Task<Msg> {
    app.notebook.asking = None;
    if app.notebook.editing.as_ref().is_some_and(|e| e.id == id) {
        app.notebook.editing = None;
    }
    let next = todos::removed(&app.settings.home_todos, id);
    let gone = crate::drawing::lifecycle::gone(&app.settings.home_todos, &next);
    let saved = commit(app, next);
    Task::batch([saved, super::drawing::release(app, gone)])
}

pub(super) fn update(app: &mut App, message: NotebookMsg) -> Task<Msg> {
    let task = apply(app, message);
    settle(app);
    task
}

fn apply(app: &mut App, message: NotebookMsg) -> Task<Msg> {
    if !matches!(
        message,
        NotebookMsg::Menu(_) | NotebookMsg::Saved(_) | NotebookMsg::Diagram(_)
    ) {
        app.notebook.menu = None;
    }
    let ui = &mut app.notebook;
    match message {
        NotebookMsg::Show(shown) => {
            ui.shown = shown;
            ui.editing = None;
            if shown == Shown::Knowledge {
                return show_facts(app);
            }
        }
        NotebookMsg::Narrow(scope) => {
            ui.scope = scope;
            ui.draft_project = None;
            ui.editing = None;
            if ui.shown == Shown::Knowledge {
                return show_facts(app);
            }
        }
        NotebookMsg::Draft(text) => {
            if text.chars().count() <= notebook::TITLE_MAX {
                ui.draft = text;
            }
        }
        NotebookMsg::DraftProject(project) => ui.draft_project = Some(project),
        NotebookMsg::Menu(menu) => ui.menu = menu,
        NotebookMsg::Add => return page_add(app),
        NotebookMsg::TabDraft(text) => {
            if text.chars().count() <= notebook::TITLE_MAX {
                ui.tab_draft = text;
            }
        }
        NotebookMsg::TabNote(note) => {
            ui.tab_note = note;
            ui.tab_facts = false;
        }
        NotebookMsg::FactMore(on) => ui.fact_more = on,
        NotebookMsg::FactOpen(id) => ui.fact_open = id,
        NotebookMsg::TabFacts(on) => {
            ui.tab_facts = on;
            if on {
                return show_tab_facts(app);
            }
        }
        NotebookMsg::TabLink(on) => ui.tab_unlinked = !on,
        NotebookMsg::TabAdd => return tab_add(app),
        NotebookMsg::Open(id) => open(app, Some(&id)),
        NotebookMsg::Close => ui.editing = None,
        NotebookMsg::Check(id) => {
            return change(app, &id, |item| HomeTodo {
                done: !item.note && !item.done,
                ..item.clone()
            });
        }
        NotebookMsg::Title(action) => title(app, action),
        NotebookMsg::Body(at, action) => return body(app, at, action),
        NotebookMsg::Diagram(message) => return diagrams::update(app, message),
        NotebookMsg::Project(id, project) => {
            return change(app, &id, |item| HomeTodo {
                project: project.clone(),
                ..item.clone()
            });
        }
        NotebookMsg::Link(id, link) => {
            return change(app, &id, |item| notebook::linked(item, link.clone()));
        }
        NotebookMsg::Unlink(id, link) => {
            return change(app, &id, |item| notebook::unlinked(item, &link));
        }
        NotebookMsg::Hide(id, hidden) => {
            return change(app, &id, |item| HomeTodo {
                hidden,
                ..item.clone()
            });
        }
        NotebookMsg::Send(id, index) => return send(app, &id, index),
        NotebookMsg::Ask(id) => ui.asking = Some(id),
        NotebookMsg::KeepIt => ui.asking = None,
        NotebookMsg::Delete(id) => return delete(app, &id),
        NotebookMsg::AllNotes => return super::update(app, Msg::SetLayout(Layout::Notes)),
        NotebookMsg::ForgetFacts(folder) => {
            let shown = Msg::Knowledge(KnowledgeMsg::Show(folder.clone()));
            let asked = Msg::Knowledge(KnowledgeMsg::AskDeleteProject(folder));
            return Task::batch([super::update(app, shown), super::update(app, asked)]);
        }
        NotebookMsg::AllFacts(folder) => {
            ui.shown = Shown::Knowledge;
            ui.scope = Scope::Project(folder);
            ui.editing = None;
            return super::update(app, Msg::SetLayout(Layout::Notes));
        }
        NotebookMsg::WaitingFacts => {
            ui.shown = Shown::Knowledge;
            ui.editing = None;
            let near = facts_folder(app);
            let folders = near.into_iter().chain(app.settings.project_folders());
            // A project that is no longer in the list still counts, so it can be opened too.
            let found = first_waiting(folders, |folder| app.knowledge.waits_in(folder))
                .or_else(|| app.knowledge.any_waiting());
            if let Some(folder) = found {
                app.notebook.scope = Scope::Project(folder);
            }
            return super::update(app, Msg::SetLayout(Layout::Notes));
        }
        NotebookMsg::Saved(Ok(())) => {}
        NotebookMsg::Saved(Err(error)) => {
            // The next change and closing the window write the list again.
            app.status = format!("Could not save your notes: {error}");
        }
    }
    Task::none()
}

#[cfg(test)]
mod tests {
    use super::first_waiting;

    #[test]
    fn a_number_beside_notes_leads_to_a_project_that_has_one() {
        let folders = || ["here", "quiet", "there"].map(String::from);
        let there = |folder: &str| usize::from(folder == "there");
        assert_eq!(first_waiting(folders(), there).as_deref(), Some("there"));
        assert_eq!(first_waiting(folders(), |_| 2).as_deref(), Some("here"));
        assert_eq!(first_waiting(folders(), |_| 0), None);
    }
}
