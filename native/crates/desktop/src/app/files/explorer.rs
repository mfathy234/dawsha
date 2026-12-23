//! Explorer listing, tab loading, and search actions for the Files screen.

use super::{wrap, App, Msg};
use crate::files_load::{read_editor, ViewFile};
use crate::files_ui::{
    viewer_id, Dialog, FilesMsg, FilesState, OpenSessionFile, SearchOption, TabBody, LINE_HEIGHT,
};
use dawsha_files::search_files;
use iced::widget::scrollable::AbsoluteOffset;
use iced::Task;

/// Handles explorer and file tab loading messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::Listed(folder, result) => {
            listed(&mut app.files, &folder, result);
            let shown = app.files.folder.as_deref() == Some(folder.as_str());
            let search = if shown {
                app.files.shell.finder.index = None;
                super::finder::search(app)
            } else {
                Task::none()
            };
            if app.files.folder.as_deref() == Some(folder.as_str())
                && app.files.error.is_none()
                && app.files.listing.is_some()
            {
                let scm_refresh = if app
                    .files
                    .listing
                    .as_ref()
                    .is_some_and(|listing| listing.repo)
                {
                    super::scm::update(app, FilesMsg::ScmRefresh)
                } else {
                    Task::none()
                };
                let sessions_refresh = refresh_open_sessions(app);
                let detect = super::debug::detect(app);
                let worktrees = super::config::refresh_workspaces(app);
                if let Some((path, line, column)) = app.files.pending_open.take() {
                    return Some(Task::batch([
                        open_at(app, &path, line, column),
                        scm_refresh,
                        sessions_refresh,
                        search,
                        detect,
                        worktrees,
                    ]));
                }
                return Some(Task::batch([
                    scm_refresh,
                    sessions_refresh,
                    search,
                    detect,
                    worktrees,
                ]));
            }
            return Some(search);
        }
        FilesMsg::Refresh => {
            let reread = super::disk::check(&app.files);
            return Some(Task::batch([refresh(app), reread]));
        }
        FilesMsg::GoToQuery(query) => {
            app.files.go_to_query = query;
            return Some(super::finder::typed(app));
        }
        FilesMsg::GoToChoose(path) => {
            super::finder::close(app);
            app.layout = super::Layout::Files;
            return Some(open(app, &path, None));
        }
        FilesMsg::GoToClose => super::finder::close(app),
        FilesMsg::ToggleFolder(path) => {
            app.files.select(&path);
            app.files.toggle_folder(&path);
        }
        FilesMsg::CollapseFolders => app.files.open_folders.clear(),
        FilesMsg::ToggleProjectSection => {
            let open = app.files.project_section_open.unwrap_or(true);
            app.files.project_section_open = Some(!open);
        }
        FilesMsg::ToggleChangesSection => {
            app.files.changes_section_open = !app.files.changes_section_open;
        }
        FilesMsg::ToggleOpenSessionsSection => {
            app.files.open_sessions_section_open = !app.files.open_sessions_section_open;
        }
        FilesMsg::OpenSessionsRefresh => return Some(refresh_open_sessions(app)),
        FilesMsg::OpenSessionsLoaded(run, folder, result) => {
            if run != app.files.open_sessions_run || app.files.folder.as_deref() != Some(&folder) {
                return Some(Task::none());
            }
            app.files.open_sessions_loading = false;
            match result {
                Ok(files) => {
                    app.files.open_session_files = files;
                    app.files.open_sessions_error = None;
                }
                Err(error) => app.files.open_sessions_error = Some(error),
            }
        }
        FilesMsg::FilterFiles(filter) => app.files.set_file_filter(filter),
        FilesMsg::Select(path) => app.files.select(&path),
        FilesMsg::Open(path, line) => return Some(open(app, &path, line)),
        FilesMsg::OpenAt(path, line, column) => return Some(open_at(app, &path, line, column)),
        FilesMsg::ToggleIgnored => {
            app.files.toggle_ignored();
            super::shell::save(app);
            return Some(refresh(app));
        }
        FilesMsg::AskNew(kind) => {
            super::ops::ask_new(&mut app.files, kind);
            return Some(name_in_tree(app));
        }
        FilesMsg::AskRename(path) => {
            let name = dawsha_files::name_of(&path).to_string();
            app.files.dialog = Some(Dialog::Rename {
                path,
                name,
                error: None,
            });
            return Some(name_in_tree(app));
        }
        FilesMsg::AskMove(path) => {
            app.files.dialog = Some(Dialog::Move {
                path,
                destination: String::new(),
                error: None,
            });
        }
        FilesMsg::AskDelete(path, kind) => app.files.dialog = Some(Dialog::Delete { path, kind }),
        FilesMsg::DialogText(text) => super::ops::set_dialog_text(&mut app.files, text),
        FilesMsg::DialogConfirm => return Some(super::ops::confirm(app)),
        FilesMsg::DialogCancel => app.files.dialog = None,
        FilesMsg::Written(result) => return Some(super::ops::written(app, result)),
        FilesMsg::Viewed(path, result) => return Some(viewed(app, &path, result)),
        _ => return None,
    }
    Some(Task::none())
}

/// Shows the tree with the cursor in the box a name is typed into.
fn name_in_tree(app: &mut App) -> Task<Msg> {
    app.files.mode = crate::files_ui::FilesMode::Explorer;
    app.files.project_section_open = Some(true);
    app.files.shell.explorer_hidden = false;
    app.files.editor_focus = false;
    let id = iced::widget::Id::new("files-tree-name");
    Task::batch([
        iced::widget::operation::focus(id.clone()),
        iced::widget::operation::select_all(id),
    ])
}

#[derive(Clone)]
struct SessionInput {
    name: String,
    request: dawsha_timeline::log_tail::LogRequest,
}

fn refresh_open_sessions(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.open_sessions_run = app.files.open_sessions_run.saturating_add(1);
    let run = app.files.open_sessions_run;
    app.files.open_sessions_loading = true;
    app.files.open_sessions_error = None;
    let result_folder = folder.clone();
    let sessions = app
        .panes
        .iter()
        .filter_map(|pane| {
            super::super::session::request_for(pane).map(|request| SessionInput {
                name: pane.name.clone(),
                request,
            })
        })
        .collect::<Vec<_>>();
    let homes = app.locations.sessions.clone();
    crate::work::perform(
        async move { read_open_session_files(homes.as_ref(), &folder, sessions) },
        move |result| Msg::Files(FilesMsg::OpenSessionsLoaded(run, result_folder, result)),
    )
}

fn read_open_session_files(
    homes: Option<&dawsha_sessions::SessionHomes>,
    folder: &str,
    sessions: Vec<SessionInput>,
) -> Result<Vec<OpenSessionFile>, String> {
    use std::collections::BTreeMap;

    let root = std::path::Path::new(folder)
        .canonicalize()
        .map_err(|error| format!("Could not open the project folder: {error}"))?;
    let mut files: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut first_error = None;
    for session in sessions {
        let cwd = match std::path::Path::new(&session.request.folder).canonicalize() {
            Ok(path) => path,
            Err(_) => continue,
        };
        if cwd.strip_prefix(&root).is_err() {
            continue;
        }
        match crate::session_service::load_outputs(homes, Some(session.request)) {
            Ok(outputs) => {
                for output in outputs.into_iter().filter(|output| output.in_project) {
                    let candidate = cwd.join(&output.path);
                    let Ok(canonical) = candidate.canonicalize() else {
                        continue;
                    };
                    let Ok(relative) = canonical.strip_prefix(&root) else {
                        continue;
                    };
                    let path = relative.to_string_lossy().replace('\\', "/");
                    let names = files.entry(path).or_default();
                    if !names.contains(&session.name) {
                        names.push(session.name.clone());
                    }
                }
            }
            Err(error) => {
                first_error.get_or_insert(error);
            }
        }
    }
    match (files.is_empty(), first_error) {
        (true, Some(error)) => Err(error),
        _ => Ok(files
            .into_iter()
            .map(|(path, sessions)| OpenSessionFile { path, sessions })
            .collect()),
    }
}

fn refresh(app: &mut App) -> Task<Msg> {
    match app.files.folder.clone() {
        Some(folder) => {
            app.files.loading = true;
            let show_ignored = app.files.show_ignored;
            let key = folder.clone();
            crate::work::perform(
                async move { dawsha_files::list_project(&folder, show_ignored) },
                move |result| wrap(FilesMsg::Listed(key.clone(), result)),
            )
        }
        None => Task::none(),
    }
}

pub(super) fn listed(
    state: &mut FilesState,
    folder: &str,
    result: Result<dawsha_files::ExplorerListing, String>,
) {
    if state.folder.as_deref() != Some(folder) {
        return;
    }
    state.loading = false;
    match result {
        Ok(listing) => {
            state.forget_tree();
            state.listing = Some(listing);
            state.error = None;
        }
        Err(error) => {
            state.forget_tree();
            state.listing = None;
            state.error = Some(error);
        }
    }
}

pub(super) fn open(app: &mut App, path: &str, line: Option<usize>) -> Task<Msg> {
    open_at(app, path, line, None)
}

pub(super) fn open_at(
    app: &mut App,
    path: &str,
    line: Option<usize>,
    column: Option<usize>,
) -> Task<Msg> {
    if app.files.folder.is_none() {
        app.files.pending_open = Some((path.to_string(), line, column));
        if let Some(folder) = app.settings.folder.clone() {
            app.files.set_folder(Some(folder));
            return refresh(app);
        }
        return Task::none();
    }
    let active_before = app.files.active_path().map(str::to_string);
    app.files.select(path);
    let (index, new) = app.files.open_tab_at(path, line, column);
    if line.is_some() {
        app.files.previews.choice.insert(path.to_string(), false);
    }
    if app.files.active_path() != active_before.as_deref() {
        super::editor_tabs::clear_history(&mut app.files);
    }
    if new {
        return read_tab(app, path);
    }
    jump_to_line(&mut app.files, index);
    scroll_to_line(&app.files, index)
}

fn read_tab(app: &App, path: &str) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let path = path.to_string();
    let key = path.clone();
    crate::work::perform(async move { read_editor(&folder, &path) }, move |result| {
        wrap(FilesMsg::EditorLoaded(key.clone(), result))
    })
}

pub(super) fn viewed(app: &mut App, path: &str, result: Result<ViewFile, String>) -> Task<Msg> {
    let body = match result {
        Ok(file) => TabBody::Ready(file),
        Err(error) => TabBody::Failed(error),
    };
    app.files.set_tab_body(path, body);
    match app.files.tabs.iter().position(|tab| tab.path == path) {
        Some(index) => scroll_to_line(&app.files, index),
        None => Task::none(),
    }
}

/// Puts an open document's caret on the line its tab was opened at.
fn jump_to_line(state: &mut FilesState, index: usize) {
    let Some((tab, line)) = state.tabs.get(index).and_then(|tab| Some((tab, tab.line?))) else {
        return;
    };
    let column = tab.column.map_or(0, |column| column.saturating_sub(1));
    if let Some(document) = state.editors.get_mut(&tab.path) {
        let offset = document.editor.buffer().offset_of(dawsha_editor::Position {
            line: line.saturating_sub(1),
            column,
        });
        document
            .editor
            .set_selections(dawsha_editor::Selections::at(offset));
        document.view.reveal();
    }
}

/// Scrolls the viewer so a search hit's line is at the top, once the tab shows its file.
pub(super) fn scroll_to_line(state: &FilesState, index: usize) -> Task<Msg> {
    let Some(tab) = state.tabs.get(index) else {
        return Task::none();
    };
    match (&tab.body, tab.line) {
        (TabBody::Ready(_), Some(line)) => {
            let y = line.saturating_sub(1) as f32 * LINE_HEIGHT;
            iced::widget::operation::scroll_to(
                viewer_id(),
                AbsoluteOffset {
                    x: Some(0.0),
                    y: Some(y),
                },
            )
        }
        _ => Task::none(),
    }
}

pub(super) fn toggle_option(state: &mut FilesState, option: SearchOption) {
    let form = &mut state.search;
    match option {
        SearchOption::MatchCase => form.match_case = !form.match_case,
        SearchOption::WholeWord => form.whole_word = !form.whole_word,
        SearchOption::Regex => form.regex = !form.regex,
    }
}

pub(super) fn search(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.search_run += 1;
    let run = app.files.search_run;
    let request = app.files.search.request();
    if request.query.trim().is_empty() {
        app.files.results = None;
        app.files.search_error = None;
        app.files.searching = false;
        return Task::none();
    }
    app.files.searching = true;
    crate::work::perform(
        async move { search_files(&folder, request) },
        move |result| wrap(FilesMsg::SearchDone(run, result)),
    )
}

pub(super) fn search_done(
    state: &mut FilesState,
    run: u64,
    result: Result<dawsha_files::SearchResult, String>,
) {
    if run != state.search_run {
        return;
    }
    state.searching = false;
    match result {
        Ok(found) => {
            state.results = Some(found);
            state.search_error = None;
        }
        Err(error) => {
            state.results = None;
            state.search_error = Some(error);
        }
    }
}
