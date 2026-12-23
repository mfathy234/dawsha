//! What the editor widget, its menu, the find bar and the settings gear ask for.

use super::editor::{self, PointerClick};
use super::editor_marks::GitMarks;
use super::{editor_keys, editor_ops, navigation};
use crate::app::{App, Msg};
use crate::files_ui::FilesMsg;
use crate::ui::code_editor::Coverage;
use crate::ui::code_editor::{Event, Part};
use dawsha_editor::{Position, Selection, Selections};
use dawsha_lsp::nav_client::NavQuery;
use iced::{Point, Task};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::Arc;

/// The smallest and largest editor text, and the one a new install starts with.
pub const FONT_RANGE: std::ops::RangeInclusive<u8> = 11..=20;
pub const FONT_DEFAULT: u8 = 13;

/// The id of the find bar's query field.
pub fn find_field() -> iced::widget::Id {
    iced::widget::Id::new("dawsha-editor-find")
}

/// What the editor keeps in the Files state.
#[derive(Debug, Default)]
pub struct EditorUi {
    /// Where the right-click menu is open.
    pub menu: Option<Point>,
    /// The line whose change was pressed, and where.
    pub hunk: Option<(usize, Point)>,
    pub settings_open: bool,
    pub replace_shown: bool,
    pub find: dawsha_editor::FindOptions,
    pub git: HashMap<String, GitMarks>,
    pub coverage: HashMap<String, Arc<BTreeMap<usize, Coverage>>>,
    /// The completion list, the signature and the quick fixes.
    pub assist: super::assist::Assist,
}

/// An entry of the editor's right-click menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Definition,
    Implementations,
    References,
    Rename,
    Ask,
    AddToPrompt,
    Cut,
    Copy,
    Paste,
    Reveal,
    QuickFix,
    Format,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindSwitch {
    Case,
    Word,
    Regex,
}

#[derive(Debug, Clone)]
pub enum EditorMsg {
    Pointer(Event),
    MenuClose,
    Menu(MenuAction),
    FindPrevious,
    FindSwitch(FindSwitch),
    ReplaceShown(bool),
    SettingsToggle,
    FontStep(i8),
    WrapToggle,
    NextProblem(bool),
    NextChange(bool),
    HunkAct { stage: bool },
    HunkClose,
    GitUnavailable(String),
    GitLoaded(String, String, Vec<crate::files_ui::ScmHunk>),
    CoverageLoaded(String, Vec<dawsha_testing::model::TestCoverageLine>),
    Assist(super::assist::AssistMsg),
}

fn wrap(message: EditorMsg) -> Msg {
    Msg::Files(FilesMsg::Editor(message))
}

pub(super) fn update(app: &mut App, message: EditorMsg) -> Task<Msg> {
    match message {
        EditorMsg::Pointer(event) => return pointer(app, event),
        EditorMsg::MenuClose => app.files.editor_ui.menu = None,
        EditorMsg::Assist(message) => return super::assist::update(app, message),
        EditorMsg::Menu(action) => {
            app.files.editor_ui.menu = None;
            app.files.editor_focus = true;
            return menu(app, action);
        }
        EditorMsg::FindPrevious => editor_ops::find_previous(&mut app.files),
        EditorMsg::FindSwitch(switch) => {
            let find = &mut app.files.editor_ui.find;
            match switch {
                FindSwitch::Case => find.case_sensitive = !find.case_sensitive,
                FindSwitch::Word => find.whole_word = !find.whole_word,
                FindSwitch::Regex => find.regex = !find.regex,
            }
        }
        EditorMsg::ReplaceShown(shown) => app.files.editor_ui.replace_shown = shown,
        EditorMsg::SettingsToggle => {
            app.files.editor_ui.settings_open = !app.files.editor_ui.settings_open;
        }
        EditorMsg::FontStep(step) => {
            let size = app
                .settings
                .files_editor_font_size
                .saturating_add_signed(step)
                .clamp(*FONT_RANGE.start(), *FONT_RANGE.end());
            crate::app::prefs::change_settings(app, |settings| {
                settings.files_editor_font_size = size;
            });
        }
        EditorMsg::WrapToggle => {
            let wrapped = !app.settings.files_editor_wrap;
            crate::app::prefs::change_settings(app, |settings| {
                settings.files_editor_wrap = wrapped;
            });
        }
        EditorMsg::NextProblem(forward) => next_problem(app, forward),
        EditorMsg::NextChange(forward) => next_change(app, forward),
        EditorMsg::HunkAct { stage } => return hunk_act(app, stage),
        EditorMsg::HunkClose => app.files.editor_ui.hunk = None,
        EditorMsg::GitUnavailable(path) => {
            app.files.editor_ui.git.remove(&path);
        }
        EditorMsg::GitLoaded(path, base, hunks) => {
            if app.files.editors.contains_key(&path) {
                app.files
                    .editor_ui
                    .git
                    .insert(path.clone(), GitMarks::new(base, hunks));
                return super::review::load_blame(app, path);
            }
        }
        EditorMsg::CoverageLoaded(path, lines) => {
            let lines = lines.iter().map(|line| {
                let mark = if line.partial {
                    Coverage::Partial
                } else if line.hits > 0 {
                    Coverage::Hit
                } else {
                    Coverage::Miss
                };
                ((line.line as usize).saturating_sub(1), mark)
            });
            app.files
                .editor_ui
                .coverage
                .insert(path, Arc::new(lines.collect()));
        }
    }
    Task::none()
}

fn pointer(app: &mut App, event: Event) -> Task<Msg> {
    if matches!(
        event,
        Event::Press { .. } | Event::Context { .. } | Event::Gutter { .. } | Event::Blur
    ) {
        super::assist::close(&mut app.files);
    }
    match event {
        Event::Press { offset, clicks } => return press(app, offset, clicks),
        Event::Drag { offset } => {
            let Some(anchor) = app.files.editor_drag_anchor else {
                return Task::none();
            };
            if let Some(document) = editor::active_document_for_reading(&mut app.files) {
                document
                    .editor
                    .set_selections(Selections::single(Selection {
                        anchor,
                        head: offset,
                    }));
            }
        }
        Event::Release => app.files.editor_drag_anchor = None,
        Event::Blur => app.files.editor_focus = false,
        Event::Composed => return super::editor_keys::composed(app),
        Event::Hover { offset } => {
            if let Some(path) = app.files.active_path().map(str::to_string) {
                app.files.nav_hover_due = Some((path, offset, std::time::Instant::now()));
                app.files.nav_hover = None;
            }
        }
        Event::Gutter { line, part, at } => return gutter(app, line, part, at),
        Event::Folded { line } => {
            if let Some(document) = editor::active_document_for_reading(&mut app.files) {
                let caret = document.editor.selections().primary().head;
                let buffer = document.editor.buffer();
                let tab = document.indent_rules.tab_size;
                let inside = buffer.position_of(caret).line > line
                    && dawsha_editor::structure::fold_end(buffer, line, tab)
                        .is_some_and(|end| end >= buffer.position_of(caret).line);
                if let Some(end) = buffer.line_end(line).filter(|_| inside) {
                    document.editor.set_selections(Selections::at(end));
                }
            }
        }
        Event::Context { offset, at } => {
            app.files.editor_focus = true;
            app.files.editor_ui.menu = Some(at);
            if let Some(document) = editor::active_document_for_reading(&mut app.files) {
                let inside = document
                    .editor
                    .selections()
                    .items()
                    .iter()
                    .any(|held| !held.is_empty() && held.range().contains(&offset));
                if !inside {
                    document.editor.set_selections(Selections::at(offset));
                }
            }
        }
    }
    Task::none()
}

fn press(app: &mut App, offset: usize, clicks: u8) -> Task<Msg> {
    app.files.editor_focus = true;
    app.files.editor_ui.menu = None;
    app.files.editor_ui.hunk = None;
    app.files.editor_ui.settings_open = false;
    let modifiers = app.files.editor_modifiers;
    let Some(document) = editor::active_document_for_reading(&mut app.files) else {
        return Task::none();
    };
    if modifiers.control() && !modifiers.alt() && !modifiers.shift() {
        document.editor.set_selections(Selections::at(offset));
        app.files.editor_drag_anchor = None;
        return navigation::navigation_go(app, NavQuery::Definition);
    }
    let click = match clicks {
        1 => PointerClick::Single,
        2 => PointerClick::Double,
        _ => PointerClick::Triple,
    };
    let anchor = document.editor.selections().primary().anchor;
    document.pointer_click(offset, click, modifiers.alt(), modifiers.shift());
    app.files.editor_drag_anchor = if modifiers.alt() {
        None
    } else if modifiers.shift() {
        Some(anchor)
    } else {
        Some(document.editor.selections().primary().anchor)
    };
    Task::none()
}

fn gutter(app: &mut App, line: usize, part: Part, at: Point) -> Task<Msg> {
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return Task::none();
    };
    match part {
        Part::Breakpoint => {
            return Task::done(Msg::Files(FilesMsg::DebugToggleBreakpoint(path, line + 1)))
        }
        Part::Menu => {
            app.files.debug.line_menu = Some((path, line + 1, at));
        }
        Part::Test => {
            let test = app.files.testing.tests.iter().find(|test| {
                test.file.as_deref() == Some(path.as_str())
                    && test.line.map(|line| line as usize) == Some(line + 1)
            });
            if let Some(test) = test {
                return Task::done(Msg::Files(FilesMsg::TestingRunOne(test.id.clone())));
            }
        }
        Part::Change => app.files.editor_ui.hunk = Some((line, at)),
        Part::Number => {
            app.files.editor_focus = true;
            if let Some(document) = editor::active_document_for_reading(&mut app.files) {
                let offset = document
                    .editor
                    .buffer()
                    .offset_of(Position { line, column: 0 });
                document.editor.set_selections(Selections::at(offset));
                document.editor.select_line();
            }
        }
    }
    Task::none()
}

fn menu(app: &mut App, action: MenuAction) -> Task<Msg> {
    let send = |message| Task::done(Msg::Files(message));
    match action {
        MenuAction::QuickFix => super::assist::update(app, super::assist::AssistMsg::QuickFix),
        MenuAction::Format => super::assist::update(app, super::assist::AssistMsg::Format),
        MenuAction::Definition => navigation::navigation_go(app, NavQuery::Definition),
        MenuAction::Implementations => navigation::navigation_go(app, NavQuery::Implementation),
        MenuAction::References => navigation::navigation_go(app, NavQuery::References),
        MenuAction::Rename => send(FilesMsg::NavigationRenameStart),
        MenuAction::Ask => send(FilesMsg::AskAgent),
        MenuAction::AddToPrompt => {
            add_to_prompt(app);
            Task::none()
        }
        MenuAction::Cut => editor_keys::copy(app, true),
        MenuAction::Copy => editor_keys::copy(app, false),
        MenuAction::Paste => editor_keys::paste(),
        MenuAction::Reveal => {
            app.files
                .active_path()
                .map(str::to_string)
                .map_or_else(Task::none, |path| {
                    send(FilesMsg::FileAction(
                        crate::file_actions::FileAction::Reveal,
                        Some(path),
                    ))
                })
        }
    }
}

/// Types `@path#Lx-y` into the focused session, leaving it unsent.
pub(super) fn add_to_prompt(app: &mut App) {
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return;
    };
    let range = app.files.editors.get(&path).and_then(|document| {
        let selection = document.editor.selections().primary();
        let buffer = document.editor.buffer();
        (!selection.is_empty()).then(|| {
            let first = buffer.position_of(selection.start()).line + 1;
            let end = buffer.position_of(selection.end());
            let last = if end.column == 0 {
                end.line.max(first)
            } else {
                end.line + 1
            };
            (first, last)
        })
    });
    let text = match range {
        Some((first, last)) if first == last => format!("@{path}#L{first} "),
        Some((first, last)) => format!("@{path}#L{first}-{last} "),
        None => format!("@{path} "),
    };
    app.files.notice = Some(if app.panes.is_empty() {
        "Open a session to add files to its prompt".to_string()
    } else {
        match crate::app::pr_watch::insert_into_pane(app, app.focused, &text) {
            Ok(name) => format!("Added to the prompt of {name}."),
            Err(error) => error,
        }
    });
}

/// Moves the caret to the next or previous of the lines given, wrapping round.
fn step_to(app: &mut App, mut lines: Vec<usize>, forward: bool) -> Option<usize> {
    lines.sort_unstable();
    lines.dedup();
    let document = editor::active_document_for_reading(&mut app.files)?;
    let buffer = document.editor.buffer();
    let at = buffer
        .position_of(document.editor.selections().primary().head)
        .line;
    let line = if forward {
        lines.iter().find(|&&line| line > at).or(lines.first())
    } else {
        lines.iter().rev().find(|&&line| line < at).or(lines.last())
    }
    .copied()?;
    let offset = buffer.offset_of(Position { line, column: 0 });
    document.editor.set_selections(Selections::at(offset));
    document.view.reveal();
    Some(line)
}

fn next_problem(app: &mut App, forward: bool) {
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return;
    };
    let problems: Vec<(usize, String)> = app
        .files
        .diagnostics
        .iter()
        .chain(&app.files.build_diagnostics)
        .filter(|problem| problem.path == path)
        .map(|problem| (problem.line.saturating_sub(1), problem.message.clone()))
        .collect();
    let lines = problems.iter().map(|(line, _)| *line).collect();
    if let Some(line) = step_to(app, lines, forward) {
        app.files.notice = problems
            .into_iter()
            .find(|(at, _)| *at == line)
            .map(|(_, message)| message);
    }
}

fn next_change(app: &mut App, forward: bool) {
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return;
    };
    let starts = app
        .files
        .editors
        .get(&path)
        .zip(app.files.editor_ui.git.get(&path))
        .map(|(document, git)| {
            let bars = git.bars(document);
            bars.iter()
                .enumerate()
                .filter(|(index, (line, _))| {
                    index
                        .checked_sub(1)
                        .and_then(|before| bars.get(before))
                        .is_none_or(|(above, _)| above + 1 != *line)
                })
                .map(|(_, (line, _))| *line)
                .collect()
        })
        .unwrap_or_default();
    step_to(app, starts, forward);
}

/// The saved hunk that covers a line.
pub fn hunk_at(git: &GitMarks, line: usize) -> Option<&crate::files_ui::ScmHunk> {
    git.hunks.iter().find(|hunk| {
        let [_, _, start, count] = hunk.coordinates;
        line + 1 >= start && line + 1 < start + count.max(1)
    })
}

fn hunk_act(app: &mut App, stage: bool) -> Task<Msg> {
    let Some((line, _)) = app.files.editor_ui.hunk.take() else {
        return Task::none();
    };
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return Task::none();
    };
    let hunk = app
        .files
        .editor_ui
        .git
        .get(&path)
        .and_then(|git| hunk_at(git, line))
        .cloned();
    let Some(hunk) = hunk else {
        app.files.notice = Some(format!("Save {path} before changing one of its Git hunks."));
        return Task::none();
    };
    if stage {
        return super::scm::hunk_action(app, path, hunk, true);
    }
    app.files.scm.pending_hunk = Some((path, hunk));
    Task::none()
}

/// Reads again what Git and the last coverage run say about a file.
pub(super) fn refresh(app: &mut App, path: String) -> Task<Msg> {
    let Some(folder) = app.files.folder.clone() else {
        return Task::none();
    };
    let coverage = app.files.testing.service.clone().map(|service| {
        let (folder, path, result_folder) = (folder.clone(), path.clone(), folder.clone());
        let key = path.clone();
        crate::work::perform(
            async move { service.coverage(&folder, &path).map(|report| report.lines) },
            move |lines| {
                super::scm::wrap_for(
                    result_folder.clone(),
                    FilesMsg::Editor(EditorMsg::CoverageLoaded(
                        key.clone(),
                        lines.unwrap_or_default(),
                    )),
                )
            },
        )
    });
    let (result_folder, key) = (folder.clone(), path.clone());
    let missing = path.clone();
    let git = crate::work::perform(
        async move {
            let status = dawsha_git::repo_status(&folder).ok()?;
            super::scm::file_diff(&status, &path).ok()
        },
        move |diff| match diff {
            Some(diff) => super::scm::wrap_for(
                result_folder.clone(),
                FilesMsg::Editor(EditorMsg::GitLoaded(key.clone(), diff.base, diff.hunks)),
            ),
            None => wrap(EditorMsg::GitUnavailable(missing.clone())),
        },
    );
    Task::batch([git, coverage.unwrap_or_else(Task::none)])
}
