//! Explorer listing, tab loading, and search actions for the Files screen.

use super::{wrap, App, Msg};
use crate::files_load::{read_editor, ViewFile};
use crate::files_ui::{
    viewer_id, Dialog, FilesMsg, FilesState, SearchOption, TabBody, LINE_HEIGHT,
};
use dawsha_files::search_files;
use iced::widget::scrollable::AbsoluteOffset;
use iced::Task;

/// Handles explorer and file tab loading messages.
pub(super) fn update(app: &mut App, message: FilesMsg) -> Option<Task<Msg>> {
    match message {
        FilesMsg::Listed(folder, result) => listed(&mut app.files, &folder, result),
        FilesMsg::Refresh => {
            let reread = super::disk::check(&app.files);
            return Some(Task::batch([refresh(app), reread]));
        }
        FilesMsg::ToggleFolder(path) => {
            app.files.select(&path);
            app.files.toggle_folder(&path);
        }
        FilesMsg::Select(path) => app.files.select(&path),
        FilesMsg::Open(path, line) => return Some(open(app, &path, line)),
        FilesMsg::OpenAt(path, line, column) => return Some(open_at(app, &path, line, column)),
        FilesMsg::ToggleIgnored => {
            app.files.toggle_ignored();
            return Some(refresh(app));
        }
        FilesMsg::AskNew(kind) => super::ops::ask_new(&mut app.files, kind),
        FilesMsg::AskRename(path) => {
            let name = dawsha_files::name_of(&path).to_string();
            app.files.dialog = Some(Dialog::Rename {
                path,
                name,
                error: None,
            });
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

fn refresh(app: &mut App) -> Task<Msg> {
    match app.files.folder.clone() {
        Some(folder) => {
            app.files.loading = true;
            let show_ignored = app.files.show_ignored;
            let key = folder.clone();
            Task::perform(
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
            state.listing = Some(listing);
            state.error = None;
        }
        Err(error) => {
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
    let active_before = app.files.active_path().map(str::to_string);
    app.files.select(path);
    let (index, new) = app.files.open_tab_at(path, line, column);
    if app.files.active_path() != active_before.as_deref() {
        super::editor_tabs::clear_history(&mut app.files);
    }
    if new {
        return read_tab(app, path);
    }
    scroll_to_line(&app.files, index)
}

fn read_tab(app: &App, path: &str) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let path = path.to_string();
    let key = path.clone();
    Task::perform(async move { read_editor(&folder, &path) }, move |result| {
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
    Task::perform(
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
