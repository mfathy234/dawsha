//! Quick open and Go to Everything: one list over files, symbols and commands.

use std::sync::Arc;

use iced::keyboard::{key::Named, Key, Modifiers};
use iced::Task;
use serde_json::{json, Value};

use super::{explorer, nav, wrap};
use crate::app::{App, Layout, Msg};
use crate::file_actions::FileAction;
use crate::file_rank;
use crate::files_shell::{Finder, FinderMode, FinderTab, OpenHow, ShellMsg, Symbol, FINDER_TABS};
use crate::files_ui::FilesMsg;
use crate::palette::fuzzy_match;

/// The id of the finder's scrolled list.
pub const LIST_ID: &str = "files-finder";
const PREVIEW_LINES: usize = 200;
const PER_KIND: usize = 6;
const PER_TAB: usize = 100;
/// Up to this many files are ranked at once; more are ranked off the window's thread.
const SEARCH_AT_ONCE: usize = 2_000;

/// What picking a row does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    File(String),
    Spot(String, usize, usize),
    Command(String),
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub group: &'static str,
    pub name: String,
    pub detail: String,
    pub trailing: String,
    pub target: Target,
}

fn message(message: ShellMsg) -> Msg {
    wrap(FilesMsg::Shell(message))
}

/// The query without its filter prefix, and the tab that prefix stands for.
fn parse(query: &str, tab: FinderTab) -> (Option<char>, FinderTab, &str) {
    let text = query.trim_start();
    let prefix = text.chars().next().filter(|c| "/#>:".contains(*c));
    let rest = prefix.map_or(text, |c| &text[c.len_utf8()..]).trim();
    let tab = match prefix {
        Some('/') => FinderTab::Files,
        Some('#') => FinderTab::Symbols,
        Some('>') => FinderTab::Commands,
        _ => tab,
    };
    (prefix, tab, rest)
}

/// The line and column of ":26" or ":26:12".
fn line_of(rest: &str) -> Option<(usize, usize)> {
    let mut parts = rest.split([':', ',']).map(str::trim);
    let line = parts.next()?.parse::<usize>().ok()?;
    let column = parts.next().and_then(|c| c.parse().ok()).unwrap_or(1);
    Some((line.max(1), column))
}

fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn file_row(group: &'static str, path: &str) -> Row {
    let (folder, name) = split(path);
    Row {
        group,
        name: name.to_string(),
        detail: folder.to_string(),
        trailing: String::new(),
        target: Target::File(path.to_string()),
    }
}

fn ranked<T>(items: impl Iterator<Item = T>, query: &str, text: impl Fn(&T) -> &str) -> Vec<T> {
    if query.is_empty() {
        return items.take(PER_TAB).collect();
    }
    let mut found = items
        .filter_map(|item| fuzzy_match(query, text(&item)).map(|found| (found.score, item)))
        .collect::<Vec<_>>();
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found
        .into_iter()
        .take(PER_TAB)
        .map(|(_, item)| item)
        .collect()
}

/// The words the listed names are matched against: the query without its filter prefix.
pub fn needle(app: &App) -> &str {
    let query = app.files.go_to_query.as_str();
    match app.files.shell.finder.mode {
        FinderMode::Goto => parse(query, app.files.shell.finder.tab).2,
        _ => query.trim(),
    }
}

/// The tab the query shows: the one its prefix names, else the chosen one.
pub fn shown_tab(app: &App) -> FinderTab {
    parse(&app.files.go_to_query, app.files.shell.finder.tab).1
}

/// The open files, newest first, then the rest of the list.
fn recent_first(app: &App, files: Vec<String>) -> Vec<String> {
    let mut found: Vec<String> = app
        .files
        .tabs
        .iter()
        .rev()
        .map(|open| open.path.clone())
        .collect();
    let open: std::collections::HashSet<String> = found.iter().cloned().collect();
    found.extend(files.into_iter().filter(|path| !open.contains(path)));
    found.truncate(PER_TAB);
    found
}

/// Ranks the project's files for what is typed. A big project is searched off the window's thread;
/// the files of the last answer stay listed until the new one arrives.
pub(super) fn search(app: &mut App) -> Task<Msg> {
    if !app.files.go_to_open {
        return Task::none();
    }
    let query = needle(app).to_string();
    app.files.shell.finder.ranked_run += 1;
    let run = app.files.shell.finder.ranked_run;
    let Some(listing) = app.files.listing.as_ref() else {
        app.files.go_to_results.clear();
        return Task::none();
    };
    if query.is_empty() {
        let first = listing.files.iter().take(PER_TAB * 2).cloned().collect();
        app.files.go_to_results = recent_first(app, first);
        return Task::none();
    }
    if listing.files.len() <= SEARCH_AT_ONCE {
        app.files.go_to_results = file_rank::rank(&listing.files, &query, PER_TAB);
        return Task::none();
    }
    let files = app
        .files
        .shell
        .finder
        .index
        .get_or_insert_with(|| Arc::new(listing.files.clone()))
        .clone();
    crate::work::perform(
        async move { file_rank::rank(&files, &query, PER_TAB) },
        move |found| message(ShellMsg::FinderRanked(run, found)),
    )
}

fn outline_rows(app: &App, query: &str) -> Vec<Row> {
    let Some(path) = app.files.active_path() else {
        return Vec::new();
    };
    ranked(app.files.outline_symbols.iter(), query, |symbol| {
        &symbol.name
    })
    .into_iter()
    .map(|symbol| Row {
        group: "Symbols",
        name: symbol.name.clone(),
        detail: format!("line {}", symbol.line),
        trailing: symbol.kind.clone(),
        target: Target::Spot(path.to_string(), symbol.line, 1),
    })
    .collect()
}

/// The rows the finder lists for what is typed.
pub fn rows(app: &App) -> Vec<Row> {
    let finder = &app.files.shell.finder;
    let query = app.files.go_to_query.as_str();
    match finder.mode {
        FinderMode::Quick => {
            let open = |path: &str| app.files.tabs.iter().any(|tab| tab.path == path);
            return app
                .files
                .go_to_results
                .iter()
                .map(|path| {
                    let group = match query.trim().is_empty() {
                        true if open(path) => "Recent",
                        true => "Files",
                        false => "",
                    };
                    file_row(group, path)
                })
                .collect();
        }
        FinderMode::FileSymbols => return outline_rows(app, query.trim()),
        FinderMode::Goto => {}
    }
    let (prefix, tab, rest) = parse(query, finder.tab);
    if prefix == Some(':') {
        if let Some((line, column)) = line_of(rest) {
            return app.files.active_path().map_or_else(Vec::new, |path| {
                vec![Row {
                    group: "Line",
                    name: format!("Go to line {line}, column {column}"),
                    detail: split(path).1.to_string(),
                    trailing: String::new(),
                    target: Target::Spot(path.to_string(), line, column),
                }]
            });
        }
        return if rest.is_empty() {
            Vec::new()
        } else {
            outline_rows(app, rest)
        };
    }
    if tab == FinderTab::All && rest.is_empty() {
        return app
            .files
            .tabs
            .iter()
            .rev()
            .map(|open| file_row("Recent", &open.path))
            .collect();
    }
    let most = if tab == FinderTab::All {
        PER_KIND
    } else {
        PER_TAB
    };
    let mut found = Vec::new();
    let symbols = |types: bool| {
        finder
            .symbols
            .iter()
            .filter(move |symbol| is_type(&symbol.kind) == types)
    };
    let add_symbols = |types: bool, group: &'static str, found: &mut Vec<Row>| {
        found.extend(symbols(types).take(most).map(|symbol| Row {
            group,
            name: symbol.name.clone(),
            detail: symbol.path.clone(),
            trailing: symbol.kind.clone(),
            target: Target::Spot(symbol.path.clone(), symbol.line, symbol.column),
        }));
    };
    if matches!(tab, FinderTab::All | FinderTab::Types | FinderTab::Symbols) {
        add_symbols(true, "Types", &mut found);
    }
    if matches!(tab, FinderTab::All | FinderTab::Files) {
        found.extend(
            app.files
                .go_to_results
                .iter()
                .take(most)
                .map(|path| file_row("Files", path)),
        );
    }
    if matches!(tab, FinderTab::All | FinderTab::Symbols) {
        add_symbols(false, "Symbols", &mut found);
    }
    if matches!(tab, FinderTab::All | FinderTab::Commands) {
        let commands = crate::commands::list(app);
        let mut matched = ranked(commands.iter(), rest, |command| command.title.as_str());
        matched.truncate(most);
        found.extend(matched.into_iter().map(|command| Row {
            group: "Commands",
            name: command.title.clone(),
            detail: String::new(),
            trailing: command.shortcut().unwrap_or_default(),
            target: Target::Command(command.id.clone()),
        }));
    }
    found
}

fn is_type(kind: &str) -> bool {
    matches!(
        kind,
        "class" | "interface" | "struct" | "enum" | "type" | "namespace" | "module"
    )
}

pub(super) fn update(app: &mut App, sent: ShellMsg) -> Task<Msg> {
    match sent {
        ShellMsg::FinderOpen(mode, tab, query) => return open(app, mode, tab, query),
        ShellMsg::FinderTabSelect(tab) => {
            // A chosen tab replaces a typed prefix, which would otherwise keep its own tab shown.
            let (prefix, _, rest) = parse(&app.files.go_to_query, tab);
            if prefix.is_some() {
                app.files.go_to_query = rest.to_string();
            }
            app.files.shell.finder.tab = tab;
            return Task::batch([
                typed(app),
                iced::widget::operation::focus(super::go_to_id()),
            ]);
        }
        ShellMsg::FinderRanked(run, found) => {
            if run == app.files.shell.finder.ranked_run && app.files.go_to_open {
                app.files.go_to_results = found;
                app.files.shell.finder.selected = 0;
                return preview(app);
            }
        }
        ShellMsg::FinderPick(index, how) => return pick(app, index, how),
        ShellMsg::FinderPreview(path, text) => {
            if app.files.shell.finder.preview_wanted.as_deref() == Some(path.as_str()) {
                app.files.shell.finder.preview = Some((path, text));
            }
        }
        ShellMsg::FinderSymbols(run, symbols) => {
            if run == app.files.shell.finder.symbol_run {
                app.files.shell.finder.symbols = symbols;
            }
        }
        ShellMsg::FinderProjects => {
            app.files.shell.finder.projects_open = !app.files.shell.finder.projects_open;
        }
        ShellMsg::FinderProject(folder) => {
            app.files.shell.finder.projects_open = false;
            let mode = app.files.shell.finder.mode;
            let tab = app.files.shell.finder.tab;
            let query = app.files.go_to_query.clone();
            app.files.set_folder(Some(folder));
            return open(app, mode, tab, query);
        }
        _ => {}
    }
    Task::none()
}

/// Opens the finder, listing the current project first when the Files screen has not.
pub(super) fn open(app: &mut App, mode: FinderMode, tab: FinderTab, query: String) -> Task<Msg> {
    let mut tasks = Vec::new();
    if app.files.folder.is_none() || app.layout != Layout::Files {
        if let Some(folder) = super::current_folder(app) {
            app.files.set_folder(Some(folder));
        }
    }
    if app.files.listing.is_none() && !app.files.loading && app.files.folder.is_some() {
        tasks.push(super::refresh(app));
    }
    let run = app.files.shell.finder.symbol_run + 1;
    app.files.shell.finder = Finder {
        mode,
        tab,
        symbol_run: run,
        ranked_run: app.files.shell.finder.ranked_run,
        ..Finder::default()
    };
    app.files.go_to_open = true;
    app.files.go_to_query = query;
    tasks.push(search(app));
    app.files.editor_focus = false;
    tasks.push(iced::widget::operation::focus(super::go_to_id()));
    tasks.push(iced::widget::operation::move_cursor_to_end(
        super::go_to_id(),
    ));
    tasks.push(preview(app));
    Task::batch(tasks)
}

/// What the finder reads after its query or selection changed.
pub(super) fn typed(app: &mut App) -> Task<Msg> {
    app.files.shell.finder.selected = 0;
    let search = search(app);
    Task::batch([search, preview(app), symbols(app)])
}

fn preview(app: &mut App) -> Task<Msg> {
    if app.files.shell.finder.mode != FinderMode::Quick {
        return Task::none();
    }
    let wanted = app
        .files
        .go_to_results
        .get(app.files.shell.finder.selected)
        .cloned();
    let finder = &mut app.files.shell.finder;
    if finder.preview_wanted == wanted {
        return Task::none();
    }
    finder.preview_wanted = wanted.clone();
    let (Some(path), Some(folder)) = (wanted, app.files.folder.clone()) else {
        return Task::none();
    };
    let shown = path.clone();
    crate::work::perform(
        async move {
            match dawsha_workspace::read_project_file(&folder, &path) {
                Ok(read) => read.text.map_or_else(
                    || "This file cannot be shown.".to_string(),
                    |text| {
                        text.lines()
                            .take(PREVIEW_LINES)
                            .collect::<Vec<_>>()
                            .join("\n")
                    },
                ),
                Err(_) => "This file cannot be shown.".to_string(),
            }
        },
        move |text| message(ShellMsg::FinderPreview(shown.clone(), text)),
    )
}

/// Asks the language server for the project's symbols of this name.
fn symbols(app: &mut App) -> Task<Msg> {
    let finder = &mut app.files.shell.finder;
    let (prefix, tab, rest) = parse(&app.files.go_to_query, finder.tab);
    let wanted = finder.mode == FinderMode::Goto
        && prefix != Some(':')
        && matches!(tab, FinderTab::All | FinderTab::Types | FinderTab::Symbols);
    finder.symbol_run += 1;
    if !wanted || rest.is_empty() {
        finder.symbols.clear();
        return Task::none();
    }
    let run = finder.symbol_run;
    let query = rest.to_string();
    let served = |path: &str| dawsha_lsp::types::Language::for_path(path).is_some();
    let anchor = app
        .files
        .active_path()
        .filter(|path| served(path))
        .map(str::to_string)
        .or_else(|| {
            let listing = app.files.listing.as_ref()?;
            listing.files.iter().find(|path| served(path)).cloned()
        });
    let (Some(folder), Some(anchor)) = (app.files.folder.clone(), anchor) else {
        return Task::none();
    };
    crate::work::perform(
        async move {
            let answer = nav::service(&folder).ask(
                &folder,
                &anchor,
                "workspace/symbol",
                json!({ "query": query }),
                None,
                None,
            );
            answer.map_or_else(
                |_| Vec::new(),
                |found| parse_symbols(&folder, &found.result),
            )
        },
        move |found| message(ShellMsg::FinderSymbols(run, found)),
    )
}

fn parse_symbols(folder: &str, raw: &Value) -> Vec<Symbol> {
    let number = |value: &Value| {
        value
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(0)
    };
    raw.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let location = item.get("location")?;
            let file = dawsha_lsp::text::file_path_from_uri(location.get("uri")?.as_str()?)?;
            let start = location.get("range").map(|range| &range["start"]);
            Some(Symbol {
                name: item.get("name")?.as_str()?.to_string(),
                kind: nav::symbol_kind(item.get("kind")?.as_u64()?).to_string(),
                path: nav::project_relative(folder, &file)?,
                line: start.map_or(1, |at| number(&at["line"]) + 1),
                column: start.map_or(1, |at| number(&at["character"]) + 1),
            })
        })
        .take(PER_TAB * 2)
        .collect()
}

pub(super) fn close(app: &mut App) {
    app.files.go_to_open = false;
    app.files.go_to_query.clear();
    app.files.go_to_results.clear();
    app.files.shell.finder.projects_open = false;
    app.files.shell.finder.preview = None;
    app.files.shell.finder.index = None;
}

fn pick(app: &mut App, index: usize, how: OpenHow) -> Task<Msg> {
    if !app.files.go_to_open {
        return Task::none();
    }
    let Some(row) = rows(app).into_iter().nth(index) else {
        return Task::none();
    };
    close(app);
    let (path, line, column) = match row.target {
        Target::Command(id) => {
            let command = crate::commands::list(app)
                .into_iter()
                .find(|command| command.id == id);
            return command.map_or_else(Task::none, |found| crate::commands::run(app, found));
        }
        Target::File(path) => (path, None, None),
        Target::Spot(path, line, column) => (path, Some(line), Some(column)),
    };
    match how {
        OpenHow::Prompt => {
            let said =
                crate::app::pr_watch::insert_into_pane(app, app.focused, &format!("@{path} "));
            app.status = match said {
                Ok(name) => format!("Added to the prompt of {name}."),
                Err(error) => error,
            };
            return Task::none();
        }
        OpenHow::VsCode => {
            return super::files_update(
                app,
                FilesMsg::FileAction(FileAction::OpenVsCode { line, column }, Some(path)),
            )
        }
        _ => {}
    }
    app.layout = Layout::Files;
    match how {
        OpenHow::Side => super::files_update(app, FilesMsg::Shell(ShellMsg::OpenSide(path))),
        _ => {
            if how == OpenHow::NewTab {
                app.files.preview_tab = None;
            }
            explorer::open_at(app, &path, line, column)
        }
    }
}

/// Moves through the list and opens from the keyboard while the finder shows.
pub(super) fn key(app: &mut App, key: &Key, modifiers: Modifiers) -> Option<Task<Msg>> {
    let count = rows(app).len();
    let selected = app.files.shell.finder.selected;
    let step = |by: isize| {
        if count == 0 {
            0
        } else {
            (selected as isize + by).rem_euclid(count as isize) as usize
        }
    };
    let quick = app.files.shell.finder.mode == FinderMode::Quick;
    let next = match key {
        Key::Named(Named::ArrowDown) => step(1),
        Key::Named(Named::ArrowUp) => step(-1),
        Key::Named(Named::PageDown) => (selected + 8).min(count.saturating_sub(1)),
        Key::Named(Named::PageUp) => selected.saturating_sub(8),
        Key::Named(Named::Escape) => {
            close(app);
            return Some(Task::none());
        }
        Key::Named(Named::Tab) if app.files.shell.finder.mode == FinderMode::Goto => {
            let at = FINDER_TABS
                .iter()
                .position(|(tab, _)| *tab == app.files.shell.finder.tab)
                .unwrap_or(0);
            let by = if modifiers.shift() {
                FINDER_TABS.len() - 1
            } else {
                1
            };
            let tab = FINDER_TABS[(at + by) % FINDER_TABS.len()].0;
            return Some(update(app, ShellMsg::FinderTabSelect(tab)));
        }
        Key::Named(Named::Enter) => {
            let how = if quick && modifiers.alt() {
                OpenHow::Prompt
            } else if quick && modifiers.control() && modifiers.shift() {
                OpenHow::VsCode
            } else if quick && modifiers.control() {
                OpenHow::NewTab
            } else if modifiers.control() || modifiers.shift() {
                OpenHow::Side
            } else {
                OpenHow::Open
            };
            return Some(pick(app, selected, how));
        }
        _ => return None,
    };
    app.files.shell.finder.selected = next;
    let part = next as f32 / count.saturating_sub(1).max(1) as f32;
    Some(Task::batch([
        preview(app),
        iced::widget::operation::snap_to(
            iced::widget::Id::new(LIST_ID),
            iced::widget::scrollable::RelativeOffset { x: 0.0, y: part },
        ),
    ]))
}
