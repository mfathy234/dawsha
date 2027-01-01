//! The Files frame: tab menus, marked rows and drag to move, hiding the side panels, follow the
//! agent, the side editor, linked repositories and the replace questions.

use std::time::{Duration, Instant};

use dawsha_files::{name_of, parent_of, EntryKind};
use iced::Task;

use super::{editor_actions, editor_ops, explorer, scm, wrap};
use crate::app::{App, Msg};
use crate::files_shell::{Linked, ReplaceStep, ShellMsg, Split, TreeQuestion};
use crate::files_tree::{child_path, is_folder};
use crate::files_ui::{ExplorerList, FilesMode, FilesMsg, FilesState};
use crate::ui::code_editor::{DocumentView, Event};

const DRAG_DISTANCE: f32 = 6.0;
const FOLLOW_EVERY: Duration = Duration::from_secs(2);
const TYPING_QUIET: Duration = Duration::from_secs(8);

pub(crate) fn replace_field_id() -> iced::widget::Id {
    iced::widget::Id::new("files-replace")
}

fn shell(message: ShellMsg) -> Msg {
    wrap(FilesMsg::Shell(message))
}

/// The project paths of editor tabs with changes that are not on disk.
pub(crate) fn unsaved_paths(state: &FilesState) -> Vec<String> {
    state
        .editors
        .iter()
        .filter(|(_, document)| document.is_dirty())
        .map(|(path, _)| path.clone())
        .collect()
}

pub(super) fn update(app: &mut App, message: ShellMsg) -> Task<Msg> {
    match message {
        ShellMsg::ReplaceFocus => {
            app.files.mode = FilesMode::Search;
            app.files.editor_focus = false;
            app.files.shell.explorer_hidden = false;
            return iced::widget::operation::focus(replace_field_id());
        }
        ShellMsg::ReplaceContinue => match app.files.shell.replace {
            Some(ReplaceStep::Preview) => app.files.shell.replace = Some(ReplaceStep::Confirm),
            Some(ReplaceStep::Confirm) => return scm::update(app, FilesMsg::ScmReplaceAll),
            None => {}
        },
        ShellMsg::ReplaceCancel => app.files.shell.replace = None,
        ShellMsg::FinderOpen(..)
        | ShellMsg::FinderTabSelect(_)
        | ShellMsg::FinderPick(..)
        | ShellMsg::FinderPreview(..)
        | ShellMsg::FinderSymbols(..)
        | ShellMsg::FinderProjects
        | ShellMsg::FinderProject(_)
        | ShellMsg::FinderRanked(..) => return super::finder::update(app, message),
        ShellMsg::TabMenu(path) => {
            app.files.shell.tab_menu = Some((path, app.cursor_position));
        }
        ShellMsg::TabMenuClose => {
            app.files.shell.tab_menu = None;
            app.files.shell.all_tabs = false;
        }
        ShellMsg::TabClose(path) => {
            app.files.shell.tab_menu = None;
            if let Some(index) = app.files.tabs.iter().position(|tab| tab.path == path) {
                editor_ops::close_tab(app, index);
            }
        }
        ShellMsg::TabsCloseOthers(path) => {
            let others = app
                .files
                .tabs
                .iter()
                .filter(|tab| tab.path != path)
                .map(|tab| tab.path.clone())
                .collect();
            close_many(app, others);
        }
        ShellMsg::TabsCloseRight(path) => {
            let right = app
                .files
                .tabs
                .iter()
                .skip_while(|tab| tab.path != path)
                .skip(1)
                .map(|tab| tab.path.clone())
                .collect();
            close_many(app, right);
        }
        ShellMsg::AllTabs(open) => app.files.shell.all_tabs = open,
        ShellMsg::ShowTab(path) => {
            app.files.shell.all_tabs = false;
            return explorer::open(app, &path, None);
        }
        ShellMsg::TreePress(path, folder) => return tree_press(app, path, folder),
        ShellMsg::TreeHover(into) => app.files.shell.drop_into = into,
        ShellMsg::ListScrolled(list, at) => {
            let held = &mut app.files.lists_at;
            match list {
                ExplorerList::Tree => held.tree = at,
                ExplorerList::Changes => held.changes = at,
                ExplorerList::Sessions => held.sessions = at,
            }
        }
        ShellMsg::TreeDrag(path) => tree_drag(app, path),
        ShellMsg::AskDeleteMarked => ask_delete(&mut app.files),
        ShellMsg::Answer(false) => app.files.shell.question = None,
        ShellMsg::Answer(true) => return answer(app),
        ShellMsg::TreeDone(result) => return tree_done(app, result),
        ShellMsg::ExplorerToggle => {
            app.files.shell.explorer_hidden = !app.files.shell.explorer_hidden;
            save(app);
        }
        ShellMsg::Worktrees => {
            app.files.shell.explorer_hidden = false;
            return super::files_update(app, FilesMsg::SetMode(FilesMode::Workspaces));
        }
        ShellMsg::BackToSession(pane) => {
            return Task::batch([
                Task::done(Msg::Sessions(crate::app::sessions::SessionsMsg::Show)),
                Task::done(Msg::Focus(pane)),
            ]);
        }
        ShellMsg::FollowToggle => {
            let state = &mut app.files.shell;
            state.follow = !state.follow;
            state.followed_at = now_ms();
            state.follow_checked = None;
            app.files.path_menu_open = false;
            app.files.notice = Some(if app.files.shell.follow {
                "Following the agent: files it edits open here.".to_string()
            } else {
                "Stopped following the agent.".to_string()
            });
        }
        ShellMsg::Followed(folder, edit) => return followed(app, &folder, edit),
        ShellMsg::OpenSide(path) => return open_side(app, path),
        ShellMsg::SideClose => app.files.shell.split = None,
        ShellMsg::SideSwap => {
            if let Some(split) = &mut app.files.shell.split {
                split.focused_right = !split.focused_right;
            }
        }
        ShellMsg::Side(event) => return side_event(app, event),
        ShellMsg::LinkedLoaded(folder, linked) => {
            if app.files.folder.as_deref() == Some(folder.as_str()) {
                app.files.shell.linked = linked;
            }
        }
        ShellMsg::OpenLinked(folder) => {
            return super::files_update(app, FilesMsg::ChooseFolder(folder));
        }
        ShellMsg::NewSessionWith(path) => {
            let folder = app.files.folder.clone();
            return crate::app::ask::ask(app, format!("@{path} "), folder, false);
        }
        ShellMsg::CopyMention(path) => {
            app.files.notice = Some("Copied.".to_string());
            return crate::app::clips::copied(app, format!("@{path}"));
        }
    }
    Task::none()
}

/// Closes the tabs that have nothing unsaved, and says which stayed.
fn close_many(app: &mut App, paths: Vec<String>) {
    app.files.shell.tab_menu = None;
    let unsaved = unsaved_paths(&app.files);
    let mut kept = Vec::new();
    for path in paths {
        if unsaved.contains(&path) {
            kept.push(name_of(&path).to_string());
        } else if let Some(index) = app.files.tabs.iter().position(|tab| tab.path == path) {
            editor_ops::close_tab(app, index);
        }
    }
    if !kept.is_empty() {
        app.files.notice = Some(format!("Kept open, not saved: {}.", kept.join(", ")));
    }
}

/// The tree rows in the order they show.
fn visible(state: &FilesState) -> Vec<String> {
    state.tree_rows().into_iter().map(|row| row.path).collect()
}

fn tree_press(app: &mut App, path: String, folder: bool) -> Task<Msg> {
    let modifiers = app.files.editor_modifiers;
    let selected = app.files.selected.clone();
    if modifiers.control() || modifiers.shift() {
        let state = &mut app.files.shell;
        if state.marked.is_empty() {
            state.marked.extend(selected.clone());
        }
        if modifiers.shift() {
            let rows = visible(&app.files);
            let state = &mut app.files.shell;
            let anchor = state.anchor.clone().or(selected).unwrap_or(path.clone());
            let at = |wanted: &str| rows.iter().position(|row| row == wanted);
            if let (Some(from), Some(to)) = (at(&anchor), at(&path)) {
                state.marked = rows[from.min(to)..=from.max(to)].to_vec();
                state.anchor = Some(anchor);
            }
        } else {
            match state.marked.iter().position(|held| *held == path) {
                Some(index) => {
                    state.marked.remove(index);
                }
                None => state.marked.push(path.clone()),
            }
            state.anchor = Some(path.clone());
        }
        app.files.select(&path);
        return Task::none();
    }
    let state = &mut app.files.shell;
    if !state.marked.contains(&path) {
        state.marked.clear();
    }
    state.anchor = Some(path.clone());
    let message = if folder {
        FilesMsg::ToggleFolder(path)
    } else {
        FilesMsg::OpenPreview(path)
    };
    super::files_update(app, message)
}

/// A row is being carried: the drag widget has already seen the pointer move far enough.
fn tree_drag(app: &mut App, path: String) {
    let state = &mut app.files.shell;
    if !state.marked.contains(&path) {
        state.marked.clear();
    }
    state.drag = Some((path, iced::Point::new(-DRAG_DISTANCE, -DRAG_DISTANCE)));
    state.drop_into = None;
}

/// What a drag or a bulk delete acts on: the marked rows, without those inside a marked folder.
pub(crate) fn acted_on(marked: &[String], pressed: &str) -> Vec<String> {
    let chosen: Vec<&str> = if marked.iter().any(|path| path == pressed) {
        marked.iter().map(String::as_str).collect()
    } else {
        vec![pressed]
    };
    chosen
        .iter()
        .filter(|path| {
            !chosen.iter().any(|other| {
                path.strip_prefix(other)
                    .is_some_and(|rest| rest.starts_with('/'))
            })
        })
        .map(|path| path.to_string())
        .collect()
}

/// Ends a drag of tree rows: a drop on another folder asks first.
pub(super) fn drag_end(app: &mut App) {
    let cursor = app.cursor_position;
    let state = &mut app.files.shell;
    let (Some((pressed, start)), into) = (state.drag.take(), state.drop_into.take()) else {
        return;
    };
    let Some(into) = into else {
        return;
    };
    if (cursor.x - start.x).abs() + (cursor.y - start.y).abs() < DRAG_DISTANCE {
        return;
    }
    let from = acted_on(&state.marked, &pressed)
        .into_iter()
        .filter(|path| {
            parent_of(path) != into && *path != into && !into.starts_with(&format!("{path}/"))
        })
        .collect::<Vec<_>>();
    if !from.is_empty() {
        state.question = Some(TreeQuestion::Move { from, into });
    }
}

pub(super) fn ask_delete(state: &mut FilesState) {
    let Some(pressed) = state.shell.marked.first().cloned() else {
        return;
    };
    let Some(listing) = &state.listing else {
        return;
    };
    let items = acted_on(&state.shell.marked, &pressed)
        .into_iter()
        .map(|path| {
            let kind = if is_folder(&listing.files, &listing.ignored, &path) {
                EntryKind::Folder
            } else {
                EntryKind::File
            };
            (path, kind)
        })
        .collect::<Vec<_>>();
    let held = unsaved_paths(state)
        .into_iter()
        .filter(|open| {
            items.iter().any(|(path, _)| {
                open == path || open.strip_prefix(path).is_some_and(|r| r.starts_with('/'))
            })
        })
        .collect::<Vec<_>>();
    if held.is_empty() {
        state.shell.question = Some(TreeQuestion::Delete(items));
    } else {
        state.notice = Some(format!(
            "Save or close the unsaved edits in {} first. Nothing was deleted.",
            held.join(", ")
        ));
    }
}

fn answer(app: &mut App) -> Task<Msg> {
    let (Some(folder), Some(question)) =
        (app.files.folder.clone(), app.files.shell.question.take())
    else {
        return Task::none();
    };
    let mut projects = app.settings.project_folders();
    projects.extend(app.settings.folder.clone());
    crate::work::perform(async move { run(&folder, &projects, question) }, |result| {
        shell(ShellMsg::TreeDone(result))
    })
}

type Done = Vec<(String, Option<String>)>;

/// Moves or bins the entries one by one, stopping at the first that is refused. A move never
/// overwrites, and a link or junction is refused instead of followed.
pub fn run(
    folder: &str,
    projects: &[String],
    question: TreeQuestion,
) -> Result<Done, (Done, String)> {
    let mut done = Vec::new();
    match question {
        TreeQuestion::Move { from, into } => {
            for path in from {
                let to = child_path(&into, name_of(&path));
                match crate::files_load::rename(folder, &path, &to) {
                    Ok(()) => done.push((path, Some(to))),
                    Err(error) => return Err((done, format!("{}: {error}", name_of(&path)))),
                }
            }
        }
        TreeQuestion::Delete(items) => {
            for (path, _) in items {
                let binned = dawsha_files::existing_entry(folder, &path)
                    .map_err(|error| dawsha_files::describe(error, "Could not delete it."))
                    .and_then(|_| {
                        super::trash_project::trash_project_path(
                            projects,
                            folder,
                            &path,
                            |target| trash::delete(target).map_err(|error| error.to_string()),
                        )
                    });
                match binned {
                    Ok(()) => done.push((path, None)),
                    Err(error) => return Err((done, format!("{}: {error}", name_of(&path)))),
                }
            }
        }
    }
    Ok(done)
}

fn tree_done(app: &mut App, result: Result<Done, (Done, String)>) -> Task<Msg> {
    let (done, error) = match result {
        Ok(done) => (done, None),
        Err((done, error)) => (done, Some(error)),
    };
    let count = done.len();
    let moved = done.iter().any(|(_, to)| to.is_some());
    for (from, to) in done {
        match to {
            Some(to) => app.files.follow_move(&from, &to),
            None => app.files.forget_path(&from),
        }
    }
    app.files.shell.marked.clear();
    app.files.selected = None;
    let said = if moved {
        format!("Moved {count} item{}.", plural(count))
    } else {
        format!(
            "Moved {count} item{} to the {}.",
            plural(count),
            crate::system_words::on("Recycle Bin", "Trash")
        )
    };
    app.files.notice = Some(match error {
        Some(error) if count == 0 => error,
        Some(error) => format!("{said} {error}"),
        None => said,
    });
    super::refresh(app)
}

fn plural(count: usize) -> &'static str {
    if count == 1 {
        ""
    } else {
        "s"
    }
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |age| i64::try_from(age.as_millis()).unwrap_or(i64::MAX))
}

/// Looks for the agent's next edit while following.
pub(super) fn follow_tick(app: &mut App) -> Task<Msg> {
    let state = &mut app.files.shell;
    if !state.follow
        || state
            .follow_checked
            .is_some_and(|at| at.elapsed() < FOLLOW_EVERY)
    {
        return Task::none();
    }
    state.follow_checked = Some(Instant::now());
    let since = state.followed_at;
    super::touches::latest_edit(app, since)
}

/// Whether the person is busy with the editor, so the view must not change under them.
fn busy(state: &FilesState) -> bool {
    state
        .last_editor_input
        .is_some_and(|at| at.elapsed() < TYPING_QUIET)
        || state
            .active_path()
            .and_then(|path| state.editors.get(path))
            .is_some_and(|document| document.is_dirty())
}

fn followed(app: &mut App, folder: &str, edit: Option<(String, i64)>) -> Task<Msg> {
    let Some((path, at)) = edit else {
        return Task::none();
    };
    if !app.files.shell.follow
        || app.files.folder.as_deref() != Some(folder)
        || at <= app.files.shell.followed_at
        || busy(&app.files)
    {
        return Task::none();
    }
    app.files.shell.followed_at = at;
    if app.files.active_path() == Some(path.as_str()) {
        return Task::none();
    }
    let focus = app.files.editor_focus;
    if !app.files.editors.contains_key(&path) {
        app.files.shell.quiet_open = Some(path.clone());
    }
    let task = explorer::open(app, &path, None);
    app.files.editor_focus = focus;
    task
}

fn open_side(app: &mut App, path: String) -> Task<Msg> {
    let previous = app.files.active_path().map(str::to_string);
    app.files.row_menu = None;
    app.files.shell.tab_menu = None;
    app.files.path_menu_open = false;
    let task = explorer::open(app, &path, None);
    let other = previous.filter(|held| *held != path).unwrap_or(path);
    let selections = app.files.editors.get(&other).map_or_else(
        || dawsha_editor::Selections::at(0),
        |document| document.editor.selections().clone(),
    );
    app.files.shell.split = Some(Split {
        other,
        view: DocumentView::default(),
        selections,
        focused_right: true,
    });
    task
}

/// Gives the side group the keyboard: the two groups change places in the state, not on screen.
pub(crate) fn focus_side(state: &mut FilesState) {
    let Some(mut split) = state.shell.split.take() else {
        return;
    };
    let current = state.active_path().map(str::to_string);
    let index = state.tabs.iter().position(|tab| tab.path == split.other);
    let (Some(current), Some(index)) = (current, index) else {
        return;
    };
    let other = split.other.clone();
    if let Some(document) = state.editors.get_mut(&other) {
        let length = document.editor.buffer().len_chars();
        let held = split.selections.map(|selection| dawsha_editor::Selection {
            anchor: selection.anchor.min(length),
            head: selection.head.min(length),
        });
        split.selections = document.editor.selections().clone();
        std::mem::swap(&mut document.view, &mut split.view);
        document.editor.set_selections(held);
    }
    if current != other {
        if let Some(document) = state.editors.get(&current) {
            split.view = document.view.clone();
            split.selections = document.editor.selections().clone();
        }
    }
    split.other = current;
    split.focused_right = !split.focused_right;
    state.active = Some(index);
    state.shell.split = Some(split);
}

fn side_event(app: &mut App, event: Event) -> Task<Msg> {
    if !matches!(
        event,
        Event::Press { .. } | Event::Context { .. } | Event::Gutter { .. }
    ) {
        return Task::none();
    }
    focus_side(&mut app.files);
    app.files.editor_focus = true;
    let pointer = Task::done(wrap(FilesMsg::Editor(editor_actions::EditorMsg::Pointer(
        event,
    ))));
    Task::batch([pointer, super::navigation::outline_refresh(app)])
}

/// Drops the side group when its tab is gone, and keeps the two groups' views apart.
pub(super) fn settle_split(state: &mut FilesState) {
    let Some(split) = &state.shell.split else {
        return;
    };
    if !state.tabs.iter().any(|tab| tab.path == split.other) {
        state.shell.split = None;
        return;
    }
    let shared = state.active_path() == Some(split.other.as_str())
        && state
            .editors
            .get(&split.other)
            .is_some_and(|document| document.view.shares(&split.view));
    if shared {
        if let Some(split) = &mut state.shell.split {
            split.view = DocumentView::default();
        }
    }
}

pub(super) fn save(app: &mut App) {
    let explorer = app.files.shell.explorer_hidden;
    let inspector = app.files.inspector_hidden;
    let ignored = app.files.show_ignored;
    crate::app::prefs::change_settings(app, |settings| {
        settings.files_explorer_hidden = explorer;
        settings.files_inspector_hidden = inspector;
        settings.files_show_ignored = ignored;
    });
}

/// Finds the other repositories this project's sessions worked in, for the location menu.
pub(super) fn load_linked(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let projects = crate::app::sidebar_data::projects(app)
        .into_iter()
        .map(|project| dawsha_git::ProjectFolder {
            id: project.id,
            folder: project.folder,
        })
        .collect::<Vec<_>>();
    super::touches::linked(app, folder, projects)
}

pub(crate) fn linked_of(repos: Vec<dawsha_git::LinkedRepo>) -> Vec<Linked> {
    repos
        .into_iter()
        .map(|repo| Linked {
            known: repo.project_id.is_some(),
            name: repo.name,
            folder: repo.folder,
        })
        .collect()
}

/// The keys of the frame that no command owns: the finder's and the marked rows'.
pub(crate) fn key(app: &mut App, event: &iced::keyboard::Event) -> Option<Task<Msg>> {
    use iced::keyboard::{key::Named, Key};
    let iced::keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    if app.files.go_to_open {
        return super::finder::key(app, key, *modifiers);
    }
    if app.layout != crate::app::Layout::Files {
        return None;
    }
    let escape = matches!(key, Key::Named(Named::Escape));
    let shell_state = &app.files.shell;
    if escape
        && (shell_state.question.is_some()
            || shell_state.replace.is_some()
            || shell_state.tab_menu.is_some()
            || shell_state.all_tabs)
    {
        let state = &mut app.files.shell;
        state.question = None;
        state.replace = None;
        state.tab_menu = None;
        state.all_tabs = false;
        return Some(Task::none());
    }
    let tree = !app.files.editor_focus && app.files.mode == FilesMode::Explorer;
    if tree && !app.files.shell.marked.is_empty() && app.files.dialog.is_none() {
        let delete = matches!(key, Key::Named(Named::Delete));
        if delete || crate::input::command_delete(key, *modifiers) {
            ask_delete(&mut app.files);
            return Some(Task::none());
        }
        if escape {
            app.files.shell.marked.clear();
            return Some(Task::none());
        }
    }
    None
}
