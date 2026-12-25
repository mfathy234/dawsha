//! The command palette and the shortcut sheet: their state, their messages and the keys they take
//! while open.

pub mod chats;
mod recordings;

use super::shortcut_settings::{self, SettingsKeys};
use super::{App, Msg};
use crate::commands::{self, Command};
use crate::palette::{build_groups, jump_group, move_selection, push_recent, Group, RECENT_LIMIT};
use crate::shortcuts::{key_press, KeyPress};
use iced::keyboard;
use iced::widget::{operation, Id};
use iced::Task;

/// The palette's field.
pub const INPUT_ID: &str = "palette-input";
/// The palette's result list.
pub const LIST_ID: &str = "palette-list";
/// The space above the palette.
pub const TOP: f32 = 80.0;
/// The height of the search row.
pub const HEAD_HEIGHT: f32 = 52.0;
/// The height of the hints at the foot.
pub const FOOT_HEIGHT: f32 = 36.0;
/// The height of a result row.
pub const ROW_HEIGHT: f32 = 34.0;
/// The height of a chat's row: its name and the matching line.
pub const CHAT_ROW_HEIGHT: f32 = 60.0;
/// The height of the kinds and filters under the search row.
pub const FILTERS_HEIGHT: f32 = 40.0;
/// The list is at least this tall while searching, so it does not jump as results arrive.
const LIST_LEAST: f32 = 386.0;
/// The height of a group's label.
pub const LABEL_HEIGHT: f32 = 36.0;
/// The space under the last row.
pub const LIST_END: f32 = 8.0;
/// The height of "Nothing matches that."
const EMPTY_HEIGHT: f32 = 68.0;

/// The open palette.
#[derive(Debug, Clone)]
pub struct Palette {
    /// Which opening this is, so a late answer is dropped.
    opening: u64,
    /// The typed text.
    pub query: String,
    /// The chosen row, counted over all groups.
    pub selected: usize,
    /// How far the list is scrolled.
    pub scroll: f32,
    /// The commands as they were when last listed.
    pub items: Vec<Command>,
    /// The listed rows.
    pub groups: Vec<Group>,
    /// The text field that had the keyboard.
    previous: Option<Id>,
    /// Whether the Files editor had the keyboard.
    editor_focus: bool,
    /// Lists the recordings to replay instead of the commands.
    pub recordings: bool,
    /// The kinds, filters, matching chats and files.
    pub search: chats::Search,
}

/// One line of the list, with where it stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Line<'a> {
    /// A group's label.
    Label(&'a str),
    /// A row: its number over all groups, its command and the matched letters.
    Row(usize, usize, &'a [usize]),
}

impl Palette {
    /// The height of the row of this item.
    pub fn row_height(&self, index: usize) -> f32 {
        match self.items.get(index) {
            Some(command) if command.id.starts_with("chat:") => CHAT_ROW_HEIGHT,
            _ => ROW_HEIGHT,
        }
    }

    /// Every label and row, top to bottom, each with its offset.
    pub fn lines(&self) -> Vec<(f32, Line<'_>)> {
        let mut lines = Vec::new();
        let (mut top, mut number) = (0.0, 0);
        for group in &self.groups {
            lines.push((top, Line::Label(&group.label)));
            top += LABEL_HEIGHT;
            for row in &group.rows {
                lines.push((top, Line::Row(number, row.index, &row.indexes)));
                top += self.row_height(row.index);
                number += 1;
            }
        }
        lines
    }

    /// The number of rows.
    pub fn len(&self) -> usize {
        self.groups.iter().map(|g| g.rows.len()).sum()
    }

    /// Whether nothing matches.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The command of the row with this number.
    pub fn command(&self, number: usize) -> Option<&Command> {
        let row = self.groups.iter().flat_map(|g| &g.rows).nth(number)?;
        self.items.get(row.index)
    }

    /// The height of the list in a window of this height.
    pub fn view_height(&self, window: f32) -> f32 {
        let content = self.lines().last().map_or(EMPTY_HEIGHT, |(top, line)| {
            top + self.line_height(line) + LIST_END
        });
        // The panel adds one pixel of border above and below.
        let mut room = window - 2.0 * TOP - HEAD_HEIGHT - FOOT_HEIGHT - 2.0;
        if self.recordings {
            return content.min(room).max(ROW_HEIGHT);
        }
        room -= FILTERS_HEIGHT;
        content.max(LIST_LEAST).min(room).max(ROW_HEIGHT)
    }

    /// The height of a label or row.
    pub fn line_height(&self, line: &Line<'_>) -> f32 {
        match line {
            Line::Label(_) => LABEL_HEIGHT,
            Line::Row(_, index, _) => self.row_height(*index),
        }
    }

    fn row_at(&self, y: f32) -> Option<usize> {
        self.lines().into_iter().find_map(|(top, line)| match line {
            Line::Row(number, index, _) if y >= top && y < top + self.row_height(index) => {
                Some(number)
            }
            _ => None,
        })
    }

    /// Scrolls so the chosen row is in view; true when the offset changed.
    fn reveal(&mut self, window: f32) -> bool {
        let selected = self.selected;
        let Some((top, row)) = self.lines().into_iter().find_map(|(top, line)| match line {
            Line::Row(number, index, _) if number == selected => {
                Some((top, self.row_height(index)))
            }
            _ => None,
        }) else {
            return false;
        };
        let height = self.view_height(window);
        let before = self.scroll;
        if selected == 0 {
            self.scroll = 0.0;
        } else if top < self.scroll {
            self.scroll = top;
        } else if top + row > self.scroll + height {
            self.scroll = top + row - height;
        }
        (before - self.scroll).abs() > f32::EPSILON
    }
}

/// The state of the palette, the shortcut sheet and the Shortcuts settings.
#[derive(Debug, Default)]
pub struct CommandsState {
    /// The palette, while open.
    pub palette: Option<Palette>,
    /// The shortcut sheet's search, while the sheet is open.
    pub sheet: Option<String>,
    /// The Shortcuts section of Settings.
    pub settings: SettingsKeys,
    openings: u64,
    /// The line to scroll to once an opened chat is read.
    pub jump: Option<chats::Jump>,
}

impl CommandsState {
    /// Whether every key press, also one a text field takes, must reach the window.
    pub fn wants_all_keys(&self) -> bool {
        self.palette.is_some() || self.sheet.is_some() || self.settings.recording.is_some()
    }
}

/// What the palette, the sheet and the Shortcuts settings can ask for.
#[derive(Debug, Clone)]
pub enum CommandMsg {
    /// The kinds, filters and results of the search.
    Chats(chats::SearchMsg),
    /// The chat index was deleted, or could not be.
    Forgotten(Option<String>),
    /// Open the palette.
    Open,
    /// Open it as the picker of a recording to replay.
    OpenRecordings,
    /// Close it and give the keyboard back.
    Close,
    /// The typed text changed.
    Query(String),
    /// The pointer is at this height of the list's view.
    Pointer(f32),
    /// The list scrolled.
    Scrolled(f32),
    /// Run the row with this number.
    Run(usize),
    /// The text field that had the keyboard when the palette of this opening opened.
    Focused(u64, Id),
    /// Open the shortcut sheet.
    OpenSheet,
    /// Close it.
    CloseSheet,
    /// Search the sheet.
    SheetSearch(String),
    /// Search the Shortcuts settings.
    Search(String),
    /// Record a new key for a command, or stop.
    Record(String),
    /// Give a command its default key back.
    Reset(String),
    /// Take the recorded key from the commands that have it.
    Replace,
    /// Keep the old shortcut.
    KeepOld,
    /// Ask before restoring every default.
    AskRestore,
    /// Restore every default.
    ConfirmRestore,
    /// Do not restore.
    CancelRestore,
}

fn close_menus(app: &mut App) {
    app.show_new = false;
    app.show_folders = false;
    app.show_resume = false;
    app.show_more = false;
    app.show_view_menu = false;
    app.clips.open = false;
    app.notes.open = false;
    app.sidebar.menu = None;
    app.font_menu = None;
}

fn list(app: &App, query: &str, recordings: bool) -> (Vec<Command>, Vec<Group>) {
    let (items, recents) = if recordings {
        (recordings::items(app), &[][..])
    } else {
        (commands::list(app), app.settings.palette_recent.as_slice())
    };
    let groups = build_groups(&items, query, recents);
    (items, groups)
}

/// The list of recordings arrived while the picker is open.
pub(super) fn recordings_arrived(app: &mut App) {
    let Some(query) = app
        .keyboard
        .palette
        .as_ref()
        .filter(|p| p.recordings)
        .map(|p| p.query.clone())
    else {
        return;
    };
    let (items, groups) = list(app, &query, true);
    if let Some(palette) = app.keyboard.palette.as_mut() {
        palette.items = items;
        palette.groups = groups;
        palette.selected = palette.selected.min(palette.len().saturating_sub(1));
    }
}

/// Lists the rows again from the commands as they are and what the search has found, keeping the choice in range.
fn relist(app: &mut App) {
    let Some((query, recordings, search)) = app
        .keyboard
        .palette
        .as_ref()
        .map(|p| (p.query.clone(), p.recordings, p.search.clone()))
    else {
        return;
    };
    let commands = list(app, &query, recordings);
    let (items, groups) = if recordings {
        commands
    } else {
        chats::arrange(&search, &query, commands)
    };
    if let Some(palette) = app.keyboard.palette.as_mut() {
        palette.items = items;
        palette.groups = groups;
        palette.selected = palette.selected.min(palette.len().saturating_sub(1));
    }
}

fn open(app: &mut App, recordings: bool) -> Task<Msg> {
    if app.keyboard.palette.is_some() {
        return Task::none();
    }
    close_menus(app);
    if recordings {
        app.send(dawsha_core::message::Message::ListRecordings);
    }
    let (items, groups) = list(app, "", recordings);
    app.keyboard.openings += 1;
    let opening = app.keyboard.openings;
    app.keyboard.sheet = None;
    app.keyboard.palette = Some(Palette {
        opening,
        query: String::new(),
        selected: 0,
        scroll: 0.0,
        items,
        groups,
        previous: None,
        recordings,
        search: chats::Search::default(),
        editor_focus: std::mem::take(&mut app.files.editor_focus),
    });
    let indexing = if recordings {
        Task::none()
    } else {
        chats::reindex(app)
    };
    let find = iced::advanced::widget::operate(
        iced::advanced::widget::operation::focusable::find_focused(),
    )
    .map(move |id| Msg::Commands(CommandMsg::Focused(opening, id)));
    Task::batch([find.chain(operation::focus(INPUT_ID)), indexing])
}

fn close(app: &mut App) -> Task<Msg> {
    let Some(palette) = app.keyboard.palette.take() else {
        return Task::none();
    };
    app.files.editor_focus = palette.editor_focus;
    palette.previous.map_or_else(Task::none, operation::focus)
}

fn scroll_task(app: &App) -> Task<Msg> {
    let y = app.keyboard.palette.as_ref().map_or(0.0, |p| p.scroll);
    operation::scroll_to(
        LIST_ID,
        iced::widget::scrollable::AbsoluteOffset {
            x: None,
            y: Some(y),
        },
    )
}

fn select(app: &mut App, choose: impl FnOnce(&Palette) -> usize) -> Task<Msg> {
    let window = app.window.height;
    let Some(palette) = app.keyboard.palette.as_mut() else {
        return Task::none();
    };
    let before = palette.selected;
    palette.selected = choose(palette);
    if palette.selected != before {
        palette.search.full = false;
    }
    let moved = if palette.reveal(window) {
        scroll_task(app)
    } else {
        Task::none()
    };
    Task::batch([moved, chats::preview(app)])
}

/// Runs a row. The command is looked up again, so a session that has since gone does nothing.
fn run(app: &mut App, number: usize) -> Task<Msg> {
    if let Some(task) = chats::open_row(app, number) {
        return task;
    }
    let Some((command, recording)) = app.keyboard.palette.as_ref().and_then(|p| {
        p.command(number)
            .map(|command| (command.clone(), p.recordings))
    }) else {
        return Task::none();
    };
    let closed = close(app);
    if recording {
        return closed.chain(commands::run(app, command));
    }
    let id = command.id;
    let recents = push_recent(&app.settings.palette_recent, &id, RECENT_LIMIT * 2);
    super::change_settings(app, |s| s.palette_recent = recents);
    let ran = commands::list(app)
        .into_iter()
        .find(|c| c.id == id)
        .map_or_else(Task::none, |command| commands::run(app, command));
    closed.chain(ran)
}

fn palette_key(app: &mut App, press: &KeyPress) -> Task<Msg> {
    if press.key == "Escape" || commands::is_palette_press(app, press) {
        return close(app);
    }
    match press.key.as_str() {
        "ArrowDown" => select(app, |p| move_selection(p.selected, 1, p.len())),
        "ArrowUp" => select(app, |p| move_selection(p.selected, -1, p.len())),
        "Tab" => {
            let forward = !press.shift;
            select(app, move |p| jump_group(&p.groups, p.selected, forward))
        }
        "Enter" if press.ctrl => chats::update(app, chats::SearchMsg::Resume),
        "Enter" => {
            let selected = app.keyboard.palette.as_ref().map_or(0, |p| p.selected);
            run(app, selected)
        }
        _ => Task::none(),
    }
}

/// Takes the key while the palette is open or a shortcut is being recorded; None otherwise.
pub(super) fn key_first(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let press = match event {
        keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            ..
        } => key_press(key, *physical_key, *modifiers),
        _ => None,
    };
    if app.keyboard.settings.recording.is_some() {
        if app.show_settings {
            if let Some(press) = press {
                shortcut_settings::record(app, &press);
            }
            return Some(Task::none());
        }
        app.keyboard.settings.recording = None;
    }
    app.keyboard.palette.as_ref()?;
    Some(press.map_or_else(Task::none, |press| palette_key(app, &press)))
}

/// Applies one message of the palette, the sheet and the Shortcuts settings.
pub(super) fn update(app: &mut App, message: CommandMsg) -> Task<Msg> {
    match message {
        CommandMsg::Chats(message) => return chats::update(app, message),
        CommandMsg::Forgotten(error) => {
            if let Some(error) = error {
                app.status = error;
            }
        }
        CommandMsg::Open => return open(app, false),
        CommandMsg::OpenRecordings => return open(app, true),
        CommandMsg::Close => return close(app),
        CommandMsg::Query(query) => {
            let Some(recordings) = app.keyboard.palette.as_ref().map(|p| p.recordings) else {
                return Task::none();
            };
            if let Some(palette) = app.keyboard.palette.as_mut() {
                palette.query = query;
                palette.selected = 0;
                palette.scroll = 0.0;
                palette.search.full = false;
                palette.search.menu = None;
            }
            relist(app);
            let asked = if recordings {
                Task::none()
            } else {
                chats::run(app)
            };
            return Task::batch([scroll_task(app), asked, chats::preview(app)]);
        }
        CommandMsg::Pointer(y) => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                if let Some(number) = palette.row_at(y + palette.scroll) {
                    if number != palette.selected {
                        palette.selected = number;
                        palette.search.full = false;
                    }
                }
            }
            return chats::preview(app);
        }
        CommandMsg::Scrolled(y) => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                palette.scroll = y;
            }
        }
        CommandMsg::Run(number) => return run(app, number),
        CommandMsg::Focused(opening, id) => {
            if let Some(palette) = app.keyboard.palette.as_mut() {
                if palette.opening == opening && id != Id::new(INPUT_ID) {
                    palette.previous = Some(id);
                }
            }
        }
        CommandMsg::OpenSheet => {
            close_menus(app);
            app.keyboard.sheet = Some(String::new());
        }
        CommandMsg::CloseSheet => app.keyboard.sheet = None,
        CommandMsg::SheetSearch(query) => {
            if app.keyboard.sheet.is_some() {
                app.keyboard.sheet = Some(query);
            }
        }
        other => shortcut_settings::update(app, other),
    }
    Task::none()
}
