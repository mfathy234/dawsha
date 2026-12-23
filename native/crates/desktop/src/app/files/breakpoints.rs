//! Breakpoints as the person edits them: the gutter menu, conditions, hit counts and logpoints, removing all, and
//! following the lines they were set on through edits. They are saved per project and sent to a live session.

use crate::app::{App, Msg};
use crate::files_ui::{FilesDebugState, FilesMsg};
use dawsha_debug::model::SourceBreakpoint;
use iced::{Point, Task};

/// The detail of a breakpoint being asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    Condition,
    HitCount,
    Log,
}

#[derive(Debug, Clone)]
pub struct Prompt {
    pub file: String,
    pub line: usize,
    pub detail: Detail,
    pub value: String,
}

#[derive(Debug, Clone)]
pub enum BreakpointMsg {
    /// F9: at the caret's line.
    ToggleHere,
    Menu(String, usize, Point),
    MenuClose,
    Enable(String, usize, bool),
    Ask(String, usize, Detail),
    Typed(String),
    Submit,
    Cancel,
    AskRemoveAll,
    RemoveAll(bool),
    Saved(Result<(), String>),
    Loaded(String, Result<Vec<(String, Vec<SourceBreakpoint>)>, String>),
}

fn wrap(message: BreakpointMsg) -> Msg {
    Msg::Files(FilesMsg::Breakpoint(message))
}

/// The breakpoints of one file.
pub fn of_file<'a>(state: &'a FilesDebugState, file: &str) -> &'a [SourceBreakpoint] {
    state
        .breakpoints
        .iter()
        .find(|(path, _)| path == file)
        .map_or(&[], |(_, items)| items)
}

/// Replaces one file's list in the window's copy.
fn put(state: &mut FilesDebugState, file: &str, items: Vec<SourceBreakpoint>) {
    state.breakpoints.retain(|(path, _)| path != file);
    if !items.is_empty() {
        state.breakpoints.push((file.to_string(), items));
    }
}

/// Reads the project's saved breakpoints once a file of it is open, so the gutter shows them.
pub(super) fn load_once(app: &mut App) -> Task<Msg> {
    if app.layout != crate::app::Layout::Files
        || app.files.debug.asked
        || app.files.active_path().is_none()
    {
        return Task::none();
    }
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    app.files.debug.asked = true;
    let runtime = super::debug_runtime::DebugRuntime::for_app(app);
    let key = folder.clone();
    crate::work::perform(
        async move {
            runtime
                .sessions
                .saved(&folder)
                .map(|saved| saved.files)
                .map_err(|error| error.to_string())
        },
        move |result| wrap(BreakpointMsg::Loaded(key.clone(), result)),
    )
}

/// Saves one file's list in the order the changes were made, and applies it to a running session.
pub(super) fn save(app: &mut App, file: String) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    // Writing before the saved list arrived would replace the file's breakpoints with a partial list.
    if !app.files.debug.loaded {
        app.files.debug.error =
            Some("The saved breakpoints are not read yet. Try again.".to_string());
        app.files.debug.asked = false;
        return Task::none();
    }
    let items = of_file(&app.files.debug, &file).to_vec();
    let runtime = super::debug_runtime::DebugRuntime::for_app(app);
    let turn = runtime.breakpoint_turn(&folder, &file);
    crate::work::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                runtime.save_breakpoints(&folder, &file, items, turn)
            })
            .await
            .map_err(|_| "Could not save the breakpoints.".to_string())?
        },
        |result| wrap(BreakpointMsg::Saved(result)),
    )
}

/// Sets or clears the breakpoint of a one-based line and saves.
pub(super) fn toggle(app: &mut App, file: String, line: usize) -> Task<Msg> {
    if !app.files.debug.loaded {
        return save(app, file);
    }
    // Lines edited since the last tick are followed first, so the new one is not moved by them.
    let earlier = follow(app);
    app.files.debug.toggle_breakpoint(&file, line);
    let seen = follow(app);
    Task::batch([earlier, seen, save(app, file)])
}

pub(super) fn remove(app: &mut App, file: String, line: usize) -> Task<Msg> {
    let mut items = of_file(&app.files.debug, &file).to_vec();
    items.retain(|item| item.line != line);
    put(&mut app.files.debug, &file, items);
    save(app, file)
}

fn change(
    app: &mut App,
    file: String,
    line: usize,
    edit: impl Fn(&mut SourceBreakpoint),
) -> Task<Msg> {
    let mut items = of_file(&app.files.debug, &file).to_vec();
    for item in items.iter_mut().filter(|item| item.line == line) {
        edit(item);
    }
    put(&mut app.files.debug, &file, items);
    save(app, file)
}

pub(super) fn update(app: &mut App, message: BreakpointMsg) -> Task<Msg> {
    match message {
        BreakpointMsg::ToggleHere => {
            let here = app.files.active_path().and_then(|path| {
                let document = app.files.editors.get(path)?;
                let head = document.editor.selections().primary().head;
                let line = document.editor.buffer().position_of(head).line;
                Some((path.to_string(), line + 1))
            });
            if let Some((path, line)) = here {
                return toggle(app, path, line);
            }
        }
        BreakpointMsg::Menu(file, line, at) => app.files.debug.line_menu = Some((file, line, at)),
        BreakpointMsg::MenuClose => app.files.debug.line_menu = None,
        BreakpointMsg::Enable(file, line, enabled) => {
            app.files.debug.line_menu = None;
            return change(app, file, line, |item| item.enabled = enabled);
        }
        BreakpointMsg::Ask(file, line, detail) => {
            app.files.debug.line_menu = None;
            app.files.editor_focus = false;
            let held = of_file(&app.files.debug, &file)
                .iter()
                .find(|item| item.line == line);
            let value = held
                .and_then(|item| match detail {
                    Detail::Condition => item.condition.clone(),
                    Detail::HitCount => item.hit_condition.clone(),
                    Detail::Log => item.log_message.clone(),
                })
                .unwrap_or_default();
            app.files.debug.prompt = Some(Prompt {
                file,
                line,
                detail,
                value,
            });
            return iced::widget::operation::focus(prompt_field());
        }
        BreakpointMsg::Typed(value) => {
            if let Some(prompt) = &mut app.files.debug.prompt {
                prompt.value = value;
            }
        }
        BreakpointMsg::Submit => {
            if let Some(prompt) = app.files.debug.prompt.take() {
                let value = prompt.value.trim().to_string();
                let value = (!value.is_empty()).then_some(value);
                // Adding a detail to a plain line sets its breakpoint first.
                if !of_file(&app.files.debug, &prompt.file)
                    .iter()
                    .any(|item| item.line == prompt.line)
                {
                    if value.is_none() {
                        return Task::none();
                    }
                    let set = toggle(app, prompt.file.clone(), prompt.line);
                    let detail = update_detail(app, prompt, value);
                    return Task::batch([set, detail]);
                }
                return update_detail(app, prompt, value);
            }
        }
        BreakpointMsg::Cancel => app.files.debug.prompt = None,
        BreakpointMsg::AskRemoveAll => {
            app.files.debug.confirm_remove_all = !app.files.debug.breakpoints.is_empty();
        }
        BreakpointMsg::RemoveAll(confirmed) => {
            app.files.debug.confirm_remove_all = false;
            if confirmed {
                let files: Vec<String> = std::mem::take(&mut app.files.debug.breakpoints)
                    .into_iter()
                    .map(|(file, _)| file)
                    .collect();
                let tasks: Vec<_> = files.into_iter().map(|file| save(app, file)).collect();
                return Task::batch(tasks);
            }
        }
        BreakpointMsg::Loaded(folder, result) => {
            let state = if app.files.folder.as_deref() == Some(folder.as_str()) {
                Some(&mut app.files)
            } else {
                app.files.hidden_state_mut(&folder)
            };
            if let Some(state) = state {
                match result {
                    Ok(files) => {
                        state.debug.breakpoints = files;
                        state.debug.loaded = true;
                    }
                    Err(error) => state.debug.error = Some(error),
                }
            }
        }
        BreakpointMsg::Saved(result) => {
            if let Err(error) = result {
                app.files.debug.error = Some(error);
            }
        }
    }
    Task::none()
}

fn update_detail(app: &mut App, prompt: Prompt, value: Option<String>) -> Task<Msg> {
    change(app, prompt.file, prompt.line, |item| match prompt.detail {
        Detail::Condition => item.condition.clone_from(&value),
        Detail::HitCount => item.hit_condition.clone_from(&value),
        Detail::Log => item.log_message.clone_from(&value),
    })
}

pub fn prompt_field() -> iced::widget::Id {
    iced::widget::Id::new("dawsha-breakpoint-detail")
}

/// Where each breakpoint line moves after an edit, found from the lines the edit left alone at the top and bottom;
/// a breakpoint on a line that was deleted goes away.
pub fn follow_edit(
    before: &[String],
    after: &[String],
    items: &[SourceBreakpoint],
) -> Vec<SourceBreakpoint> {
    let limit = before.len().min(after.len());
    let top = (0..limit).take_while(|&at| before[at] == after[at]).count();
    if top == before.len() && top == after.len() {
        return items.to_vec();
    }
    let bottom = (0..limit - top)
        .take_while(|&at| before[before.len() - 1 - at] == after[after.len() - 1 - at])
        .count();
    let (old_end, new_end) = (before.len() - bottom, after.len() - bottom);
    let mut moved: Vec<SourceBreakpoint> = Vec::new();
    for item in items {
        let index = item.line.saturating_sub(1);
        let next = if index < top {
            Some(index)
        } else if index >= old_end {
            (index + after.len()).checked_sub(before.len())
        } else {
            let text = before[index].trim();
            let same = (!text.is_empty())
                .then(|| {
                    (top..new_end)
                        .filter(|&at| after[at].trim() == text)
                        .min_by_key(|&at| at.abs_diff(index))
                })
                .flatten();
            same.or((old_end - top == new_end - top).then_some(index))
        };
        if let Some(next) = next.filter(|&next| next < after.len()) {
            if !moved.iter().any(|other| other.line == next + 1) {
                moved.push(SourceBreakpoint {
                    line: next + 1,
                    ..item.clone()
                });
            }
        }
    }
    moved.sort_by_key(|item| item.line);
    moved
}

/// The lines of an open file as its breakpoints last saw them.
#[derive(Debug, Clone)]
pub struct Seen {
    buffer: (u64, u64),
    lines: Vec<String>,
}

/// Moves the breakpoints of open files along with the edits made since the last look, and saves the ones that moved.
pub(super) fn follow(app: &mut App) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let mut seen = std::mem::take(&mut app.files.debug.seen);
    let marked = &app.files.debug.breakpoints;
    seen.retain(|(held, path), _| {
        *held == folder
            && app.files.editors.contains_key(path)
            && marked.iter().any(|(file, _)| file == path)
    });
    let mut moved_files = Vec::new();
    let files: Vec<String> = app
        .files
        .debug
        .breakpoints
        .iter()
        .map(|(file, _)| file.clone())
        .collect();
    for file in files {
        let Some(document) = app.files.editors.get(&file) else {
            continue;
        };
        let buffer = document.editor.buffer();
        let key = (buffer.id(), buffer.revision());
        let held = seen.get(&(folder.clone(), file.clone()));
        if held.is_some_and(|held| held.buffer == key) {
            continue;
        }
        let lines: Vec<String> = document.editor.text().lines().map(str::to_string).collect();
        if let Some(held) = held {
            let items = of_file(&app.files.debug, &file);
            let moved = follow_edit(&held.lines, &lines, items);
            if moved != items {
                put(&mut app.files.debug, &file, moved);
                moved_files.push(file.clone());
            }
        }
        seen.insert((folder.clone(), file), Seen { buffer: key, lines });
    }
    app.files.debug.seen = seen;
    let tasks: Vec<_> = moved_files
        .into_iter()
        .map(|file| save(app, file))
        .collect();
    Task::batch(tasks)
}
