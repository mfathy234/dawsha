//! The window's state and how messages change it. Drawing is in `view`; this module never draws,
//! so its behaviour can be tested without a window.

use crate::input::{bytes_for, is_paste, paste_bytes};
use crate::layout::{grid, term_size, Rect};
use crate::link::Link;
use crate::pane::{kind_of, name_panes, Kind, Pane};
use crate::selection::{word_at, Point, Selection};
use crate::settings::{self, Settings, Theme};
use crate::theme::{GAP, PANE_HEADER, PANE_PAD, SIDEBAR, TOP_BAR};
use dawsha_agents::scan::{resume_args, Agent, Resumable};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::keyboard::{self, key::Named, Key};
use iced::mouse::ScrollDelta;
use iced::{Size, Task};
use std::collections::HashMap;

/// The programs the top bar can start: (kind, environment override, default command).
pub const LAUNCHERS: [(Kind, &str, &str); 4] = [
    (Kind::Shell, "DAWSHA_NATIVE_SHELL", ""),
    (Kind::Claude, "DAWSHA_NATIVE_CLAUDE", "claude"),
    (Kind::Codex, "DAWSHA_NATIVE_CODEX", "codex"),
    (Kind::Antigravity, "DAWSHA_NATIVE_AGY", "agy"),
];

/// The launchers named in `list` (comma separated: shell, claude, codex, agy), as `Start`
/// messages, for starting sessions when the window opens (`DAWSHA_NATIVE_AUTOSTART`).
pub fn autostart(list: &str) -> Vec<Msg> {
    list.split(',')
        .filter_map(|name| match name.trim().to_ascii_lowercase().as_str() {
            "shell" => Some(0),
            "claude" => Some(1),
            "codex" => Some(2),
            "agy" | "antigravity" => Some(3),
            _ => None,
        })
        .map(Msg::Start)
        .collect()
}

/// How many saved sessions the Resume menu lists.
pub const RESUME_LIMIT: usize = 15;

/// Lines moved per mouse-wheel notch.
const WHEEL_LINES: f32 = 3.0;

/// How many unsendable messages are kept.
pub const UNSENT_CAP: usize = 64;

/// How panes are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    /// Every pane at once, in a grid.
    #[default]
    Grid,
    /// One pane fills the area; the session list switches between them.
    Focus,
}

/// Everything the window knows.
pub struct App {
    pub link: Option<Link>,
    /// A short message for the status area: connection problems, settings warnings.
    pub status: String,
    pub panes: Vec<Pane>,
    pub focused: usize,
    pub window: Size,
    pub settings: Settings,
    pub show_settings: bool,
    pub show_folders: bool,
    pub show_resume: bool,
    /// The saved sessions for the current folder, once listed; None while loading.
    pub resumable: Option<Vec<Resumable>>,
    /// The session waiting for the user to confirm closing it.
    pub confirm_close: Option<SessionId>,
    /// The bridge change waiting for the user's confirmation.
    pub confirm_bridge: Option<crate::bridge::BridgeAction>,
    /// When the panes' activity was last read from their screens.
    pub last_status_scan: Option<std::time::Instant>,
    /// Sessions waiting for the user at the last scan (shown in the tray tooltip).
    pub waiting: usize,
    /// Whether the status bridge is installed, read when Settings opens.
    pub bridge: Option<dawsha_status::BridgeStatus>,
    pub layout: Layout,
    commands: HashMap<SessionId, String>,
    /// Messages that had no connection to go to, newest last (at most [`UNSENT_CAP`]).
    pub unsent: Vec<Message>,
    /// Where settings are saved; `None` keeps changes in memory only.
    pub settings_file: Option<std::path::PathBuf>,
    /// Where the mouse is over a pane: (pane index, cell).
    hover: Option<(usize, Point)>,
    dragging: bool,
}

/// What can happen in the window.
#[derive(Debug, Clone)]
pub enum Msg {
    Tick,
    Start(usize),
    Focus(usize),
    Key(keyboard::Event),
    Paste(Option<String>),
    Resized(Size),
    /// The mouse moved over a pane's text, in pixels from the text area's corner.
    Hover(usize, iced::Point),
    Press(usize),
    Release,
    DoubleClick(usize),
    Wheel(usize, ScrollDelta),
    AskClose(usize),
    CancelClose,
    ConfirmClose,
    ToggleSettings,
    SetTheme(Theme),
    FontSize(f32),
    SetConfirmClose(bool),
    SetLayout(Layout),
    /// Focus the next pane (true) or the previous one (false), wrapping around.
    Cycle(bool),
    ToggleFolders,
    DismissStatus,
    ToggleResume,
    AskBridge(crate::bridge::BridgeAction),
    CancelBridge,
    ConfirmBridge,
    /// The saved sessions for the current folder, newest first.
    ResumeList(Vec<Resumable>),
    Resume(Resumable),
    /// Open the system folder picker.
    PickFolder,
    /// The picker closed: the chosen folder, or None when cancelled.
    Picked(Option<String>),
    /// New sessions start in this folder from now on.
    UseFolder(String),
}

impl App {
    /// A window with these settings, connected through `link` (or showing `status` when not).
    pub fn new(link: Option<Link>, status: String, settings: Settings) -> Self {
        Self {
            link,
            status,
            panes: Vec::new(),
            focused: 0,
            window: Size::new(1280.0, 800.0),
            settings,
            show_settings: false,
            show_folders: false,
            show_resume: false,
            resumable: None,
            confirm_close: None,
            confirm_bridge: None,
            last_status_scan: None,
            waiting: 0,
            bridge: None,
            layout: Layout::Grid,
            commands: HashMap::new(),
            unsent: Vec::new(),
            settings_file: Some(settings_path()),
            hover: None,
            dragging: false,
        }
    }

    /// Width and height of one terminal cell for the current font size.
    pub fn cell(&self) -> (f32, f32) {
        (
            self.settings.font_size * 0.6,
            (self.settings.font_size * 1.3).round(),
        )
    }

    /// The area the pane grid fills, inside the window.
    pub fn grid_area(&self) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            w: (self.window.width - SIDEBAR - 2.0 * GAP).max(1.0),
            h: (self.window.height - TOP_BAR - 2.0 * GAP).max(1.0),
        }
    }

    /// The panes on screen and where each sits: all of them in a grid, or only the focused one,
    /// filling the area, in the focus layout.
    pub fn visible(&self) -> Vec<(usize, Rect)> {
        match self.layout {
            Layout::Grid => grid(self.panes.len(), self.grid_area(), GAP)
                .into_iter()
                .enumerate()
                .collect(),
            Layout::Focus if self.panes.is_empty() => Vec::new(),
            Layout::Focus => vec![(self.focused.min(self.panes.len() - 1), self.grid_area())],
        }
    }

    /// Terminal columns and rows that fit a pane rectangle.
    pub fn cells_for(&self, rect: Rect) -> (u16, u16) {
        let (w, h) = self.cell();
        let body = Rect {
            h: (rect.h - PANE_HEADER).max(1.0),
            ..rect
        };
        term_size(body, w, h, PANE_PAD)
    }

    fn send(&mut self, message: Message) {
        if let Some(link) = self.link.as_ref() {
            if link.send(&message) {
                return;
            }
            self.link = None;
            self.status = "Lost the connection to the session supervisor. Reopen the window to reconnect; sessions keep running.".into();
        }
        if self.unsent.len() >= UNSENT_CAP {
            self.unsent.remove(0);
        }
        self.unsent.push(message);
    }
}

/// Applies one message.
pub fn update(app: &mut App, msg: Msg) -> Task<Msg> {
    match msg {
        Msg::Tick => {
            drain(app);
            scan_status(app);
            #[cfg(windows)]
            return tray_actions();
        }
        Msg::Start(i) => start(app, i),
        Msg::Focus(i) if i < app.panes.len() => {
            app.focused = i;
            if app.layout == Layout::Focus {
                resize_all(app);
            }
        }
        Msg::Focus(_) => {}
        Msg::Key(event) => return key(app, &event),
        Msg::Paste(Some(text)) => send_input(app, paste_bytes(&text)),
        Msg::Paste(None) => {}
        Msg::Resized(size) => {
            app.window = size;
            resize_all(app);
        }
        Msg::Hover(i, point) => hover(app, i, point),
        Msg::Press(i) => press(app, i),
        Msg::Release => app.dragging = false,
        Msg::DoubleClick(i) => select_word(app, i),
        Msg::Wheel(i, delta) => wheel(app, i, delta),
        Msg::AskClose(i) => ask_close(app, i),
        Msg::CancelClose => app.confirm_close = None,
        Msg::AskBridge(action) => app.confirm_bridge = Some(action),
        Msg::CancelBridge => app.confirm_bridge = None,
        Msg::ConfirmBridge => confirm_bridge(app),
        Msg::ConfirmClose => confirm_close(app),
        Msg::ToggleSettings => {
            app.show_settings = !app.show_settings;
            app.show_folders = false;
            if app.show_settings {
                app.bridge = crate::bridge::locations().map(|at| dawsha_status::bridge_status(&at));
            }
        }
        Msg::SetLayout(layout) => {
            app.layout = layout;
            resize_all(app);
        }
        Msg::Cycle(forward) => cycle(app, forward),
        Msg::DismissStatus => app.status.clear(),
        Msg::ToggleResume => {
            app.show_resume = !app.show_resume;
            app.show_folders = false;
            app.show_settings = false;
            if app.show_resume {
                app.resumable = None;
                return load_resumable(app.settings.folder.clone());
            }
        }
        Msg::ResumeList(list) => app.resumable = Some(list),
        Msg::Resume(session) => resume(app, &session),
        Msg::ToggleFolders => {
            app.show_folders = !app.show_folders;
            app.show_settings = false;
        }
        Msg::PickFolder => {
            app.show_folders = false;
            return pick_folder(app.settings.folder.clone());
        }
        Msg::Picked(Some(folder)) | Msg::UseFolder(folder) => use_folder(app, &folder),
        Msg::Picked(None) => {}
        Msg::SetTheme(theme) => change_settings(app, |s| s.theme = theme),
        Msg::FontSize(size) => {
            change_settings(app, |s| s.font_size = size.clamp(8.0, 32.0));
            resize_all(app);
        }
        Msg::SetConfirmClose(on) => change_settings(app, |s| s.confirm_close = on),
    }
    Task::none()
}

fn key(app: &mut App, event: &keyboard::Event) -> Task<Msg> {
    if app.confirm_close.is_some() {
        // The dialog takes the keyboard: Escape cancels; closing needs the named button.
        if is_named(event, Named::Escape) {
            app.confirm_close = None;
        }
        return Task::none();
    }
    if is_copy(app, event) {
        return copy_selection(app);
    }
    if is_paste(event) {
        return iced::clipboard::read().map(Msg::Paste);
    }
    if let Some(forward) = cycle_key(event) {
        cycle(app, forward);
        return Task::none();
    }
    if let Some(lines) = page_scroll(event) {
        scroll_focused(app, lines);
        return Task::none();
    }
    if let Some(bytes) = bytes_for(event) {
        if let Some(pane) = app.panes.get_mut(app.focused) {
            pane.selection = None;
        }
        send_input(app, bytes);
    }
    Task::none()
}

fn is_named(event: &keyboard::Event, name: Named) -> bool {
    matches!(event, keyboard::Event::KeyPressed { key: Key::Named(n), .. } if *n == name)
}

/// Ctrl+Shift+C always copies; Ctrl+C copies only while there is a selection (otherwise it is
/// the interrupt key for the program).
fn is_copy(app: &App, event: &keyboard::Event) -> bool {
    let keyboard::Event::KeyPressed {
        key: Key::Character(c),
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    if !modifiers.control() || !c.eq_ignore_ascii_case("c") {
        return false;
    }
    modifiers.shift()
        || app
            .panes
            .get(app.focused)
            .is_some_and(|p| p.selection.is_some_and(|s| !s.is_empty()))
}

/// Ctrl+Tab focuses the next pane, Ctrl+Shift+Tab the previous one.
fn cycle_key(event: &keyboard::Event) -> Option<bool> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(Named::Tab),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    modifiers.control().then_some(!modifiers.shift())
}

fn cycle(app: &mut App, forward: bool) {
    let n = app.panes.len();
    if n < 2 {
        return;
    }
    app.focused = if forward {
        (app.focused + 1) % n
    } else {
        (app.focused + n - 1) % n
    };
    if app.layout == Layout::Focus {
        resize_all(app);
    }
}

/// Shift+PageUp / Shift+PageDown scroll the focused pane by a screen.
fn page_scroll(event: &keyboard::Event) -> Option<i32> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(n),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    match n {
        Named::PageUp if modifiers.shift() => Some(i32::MAX),
        Named::PageDown if modifiers.shift() => Some(i32::MIN),
        _ => None,
    }
}

fn copy_selection(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.panes.get_mut(app.focused) else {
        return Task::none();
    };
    let Some(selection) = pane.selection.take() else {
        return Task::none();
    };
    let text = selection.text(&pane.reading_lines());
    if text.is_empty() {
        return Task::none();
    }
    iced::clipboard::write(text)
}

fn send_input(app: &mut App, bytes: Vec<u8>) {
    // An ended pane takes no input: Enter or Escape dismisses it, other keys do nothing.
    if app.panes.get(app.focused).is_some_and(Pane::ended) {
        if bytes == b"\r" || bytes == b"\x1b" {
            remove_pane(app, app.focused);
        }
        return;
    }
    if let Some(pane) = app.panes.get(app.focused) {
        app.send(Message::Input {
            session: pane.snapshot.session,
            bytes,
        });
    }
}

fn start(app: &mut App, index: usize) {
    start_with(app, index, Vec::new());
}

/// Starts launcher `index` with `extra` arguments after the program (such as a resume flag).
fn start_with(app: &mut App, index: usize, extra: Vec<String>) {
    let Some((kind, var, default)) = LAUNCHERS.get(index).copied() else {
        return;
    };
    let configured = std::env::var(var).ok().filter(|p| !p.is_empty());
    let program = match kind {
        Kind::Shell => configured
            .or_else(|| app.settings.shell.clone())
            .unwrap_or_else(default_shell),
        _ => configured.unwrap_or_else(|| default.to_string()),
    };
    let (cols, rows) = next_size(app);
    let (program, args) = match kind {
        Kind::Shell => (program, extra),
        // Agents are npm scripts or .cmd files on Windows; cmd.exe finds and runs either.
        _ => (
            "cmd.exe".to_string(),
            ["/k".to_string(), program]
                .into_iter()
                .chain(extra)
                .collect(),
        ),
    };
    let cwd = app.settings.folder.clone().unwrap_or_default();
    app.send(Message::Spawn {
        program,
        args,
        cols,
        rows,
        cwd,
    });
}

/// Acts on what the user did with the tray icon: show and focus the window, or quit.
#[cfg(windows)]
fn tray_actions() -> Task<Msg> {
    use crate::tray::TrayAction;
    let tasks: Vec<Task<Msg>> = crate::tray::poll()
        .into_iter()
        .map(|action| match action {
            TrayAction::Show => iced::window::latest().then(|id| match id {
                Some(id) => Task::batch([
                    iced::window::set_mode(id, iced::window::Mode::Windowed),
                    iced::window::minimize(id, false),
                    iced::window::gain_focus(id),
                ]),
                None => Task::none(),
            }),
            TrayAction::Quit => iced::exit(),
            TrayAction::ToggleMini => Task::none(),
        })
        .collect();
    Task::batch(tasks)
}

/// About once a second, reads each agent pane's activity from its screen and updates the
/// waiting count (and the tray tooltip when it changes).
pub fn scan_status(app: &mut App) {
    let due = app
        .last_status_scan
        .is_none_or(|t| t.elapsed() >= STATUS_SCAN_EVERY);
    if !due {
        return;
    }
    app.last_status_scan = Some(std::time::Instant::now());
    for pane in &mut app.panes {
        pane.activity = crate::pane::read_activity(pane);
    }
    let waiting = crate::pane::waiting_count(&app.panes);
    if waiting != app.waiting {
        app.waiting = waiting;
        #[cfg(windows)]
        crate::tray::set_waiting(waiting);
    }
}

/// How often the panes' activity is read from their screens.
pub const STATUS_SCAN_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Runs the bridge change the user confirmed, then reads the bridge state again.
fn confirm_bridge(app: &mut App) {
    let Some(action) = app.confirm_bridge.take() else {
        return;
    };
    let Some(at) = crate::bridge::locations() else {
        app.status = "Could not find the Claude Code settings folder.".into();
        return;
    };
    let result = match action {
        crate::bridge::BridgeAction::Install => dawsha_status::install_bridge(&at),
        crate::bridge::BridgeAction::Remove => dawsha_status::uninstall_bridge(&at),
    };
    app.status = match result {
        dawsha_status::BridgeResult::Ok { note } => note.unwrap_or_default(),
        dawsha_status::BridgeResult::Err { error } => error,
    };
    app.bridge = Some(dawsha_status::bridge_status(&at));
}

/// Resumes a saved session in a new pane.
fn resume(app: &mut App, session: &Resumable) {
    app.show_resume = false;
    let index = match session.agent {
        Agent::Claude => 1,
        Agent::Codex => 2,
        Agent::Agy => 3,
    };
    start_with(app, index, resume_args(session.agent, &session.id));
}

/// Lists the sessions saved for the current folder, off the window's thread.
fn load_resumable(folder: Option<String>) -> Task<Msg> {
    Task::perform(
        async move {
            let Some(folder) = folder else {
                return Vec::new();
            };
            let mut all = Vec::new();
            if let Some(dir) = dawsha_agents::scan::claude_projects_dir() {
                all.extend(dawsha_agents::scan::claude_sessions(
                    &dir,
                    &folder,
                    RESUME_LIMIT,
                ));
            }
            if let Some(home) = dawsha_agents::scan::codex_home() {
                all.extend(dawsha_agents::scan::codex_sessions(
                    &home,
                    &folder,
                    RESUME_LIMIT,
                ));
            }
            all.sort_by_key(|s| std::cmp::Reverse(s.modified));
            all.truncate(RESUME_LIMIT);
            all
        },
        Msg::ResumeList,
    )
}

/// A real program file. The Microsoft Store puts empty placeholder files (app execution aliases)
/// on PATH for apps that are not installed, such as `pwsh.exe`; those cannot be started.
pub fn is_program(path: &std::path::Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

/// PowerShell 7 when it is installed, otherwise the Windows PowerShell every Windows has.
fn default_shell() -> String {
    let on_path = |exe: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| is_program(&d.join(exe))))
    };
    if on_path("pwsh.exe") {
        "pwsh.exe".into()
    } else {
        "powershell.exe".into()
    }
}

fn next_size(app: &App) -> (u16, u16) {
    if app.layout == Layout::Focus {
        return app.cells_for(app.grid_area());
    }
    let rects = grid(app.panes.len() + 1, app.grid_area(), GAP);
    rects.last().map_or((80, 24), |r| app.cells_for(*r))
}

fn resize_all(app: &mut App) {
    // Hidden panes (focus layout) keep their size until they are shown again.
    let changes: Vec<Message> = app
        .visible()
        .into_iter()
        .filter_map(|(i, rect)| app.panes.get(i).map(|pane| (pane, rect)))
        .filter(|(pane, _)| !pane.ended())
        .filter_map(|(pane, rect)| {
            let (cols, rows) = app.cells_for(rect);
            let changed = (cols, rows) != (pane.snapshot.cols, pane.snapshot.rows);
            changed.then_some(Message::Resize {
                session: pane.snapshot.session,
                cols,
                rows,
            })
        })
        .collect();
    for message in changes {
        app.send(message);
    }
}

fn drain(app: &mut App) {
    let Some(link) = app.link.as_ref() else {
        return;
    };
    let messages: Vec<Message> = link.inbox.try_iter().collect();
    let mut changed = false;
    for message in messages {
        changed |= apply(app, message);
    }
    if changed {
        name_panes(&mut app.panes);
        resize_all(app);
    }
}

/// Applies one message from the supervisor; returns true when the set of panes changed.
pub fn apply(app: &mut App, message: Message) -> bool {
    match message {
        Message::Snapshot(snapshot) => match position(app, snapshot.session) {
            Some(i) => app.panes[i].snapshot = snapshot,
            None => {
                let kind = app
                    .commands
                    .get(&snapshot.session)
                    .map_or(Kind::Shell, |c| kind_of(c));
                app.panes.push(Pane::new(snapshot, kind));
                app.focused = app.panes.len() - 1;
                return true;
            }
        },
        Message::Delta(delta) => {
            if let Some(i) = position(app, delta.session) {
                match app.panes[i].snapshot.apply(&delta) {
                    Ok(next) => app.panes[i].snapshot = next,
                    Err(_) => app.panes[i].snapshot.seq = delta.seq,
                }
            }
        }
        Message::Exit { session, code } => {
            if let Some(i) = position(app, session) {
                app.panes[i].exit = Some(code);
            }
        }
        Message::Info { session, command } => {
            if let Some(i) = position(app, session) {
                app.panes[i].kind = kind_of(&command);
            }
            app.commands.insert(session, command);
            return true;
        }
        Message::Scrolled { session, offset } => {
            if let Some(i) = position(app, session) {
                app.panes[i].offset = offset;
            }
        }
        Message::Notice { text } => app.status = text,
        Message::Bye => {
            app.link = None;
            app.status = "This window was replaced by a newer Dawsha Native window.".into();
        }
        _ => {}
    }
    false
}

fn position(app: &App, session: SessionId) -> Option<usize> {
    app.panes.iter().position(|p| p.snapshot.session == session)
}

fn cell_at(app: &App, point: iced::Point) -> Point {
    let (w, h) = app.cell();
    let col = ((point.x - PANE_PAD) / w).floor().max(0.0);
    let row = ((point.y - PANE_PAD) / h).floor().max(0.0);
    // Both are small non-negative whole numbers here.
    Point {
        row: row as usize,
        col: col as usize,
    }
}

fn hover(app: &mut App, i: usize, point: iced::Point) {
    let cell = cell_at(app, point);
    app.hover = Some((i, cell));
    if app.dragging && i == app.focused {
        if let Some(pane) = app.panes.get_mut(i) {
            pane.selection = pane.selection.map(|s| s.extended(cell));
        }
    }
}

fn press(app: &mut App, i: usize) {
    if i >= app.panes.len() {
        return;
    }
    app.focused = i;
    let cell = app.hover.filter(|(p, _)| *p == i).map(|(_, c)| c);
    if let (Some(cell), Some(pane)) = (cell, app.panes.get_mut(i)) {
        pane.selection = Some(Selection::new(cell));
        app.dragging = true;
    }
}

fn select_word(app: &mut App, i: usize) {
    let Some((_, cell)) = app.hover.filter(|(p, _)| *p == i) else {
        return;
    };
    let Some(pane) = app.panes.get_mut(i) else {
        return;
    };
    let lines = pane.reading_lines();
    let Some(line) = lines.get(cell.row) else {
        return;
    };
    if let Some((first, last)) = word_at(line, cell.col) {
        let start = Point {
            row: cell.row,
            col: first,
        };
        pane.selection = Some(Selection::new(start).extended(Point {
            row: cell.row,
            col: last,
        }));
    }
    app.dragging = false;
}

fn wheel(app: &mut App, i: usize, delta: ScrollDelta) {
    let (_, cell_h) = app.cell();
    let lines = match delta {
        ScrollDelta::Lines { y, .. } => y * WHEEL_LINES,
        ScrollDelta::Pixels { y, .. } => y / cell_h,
    };
    let lines = lines.round();
    if lines != 0.0 {
        app.focused = i.min(app.panes.len().saturating_sub(1));
        // A wheel notch is a few lines; the cast cannot overflow.
        scroll_focused(app, lines as i32);
    }
}

/// Scrolls the focused pane; i32::MAX / i32::MIN mean one screen up / down.
fn scroll_focused(app: &mut App, lines: i32) {
    let Some(pane) = app.panes.get_mut(app.focused) else {
        return;
    };
    if pane.ended() {
        return;
    }
    let page = i32::from(pane.snapshot.rows.max(2)) - 1;
    let lines = match lines {
        i32::MAX => page,
        i32::MIN => -page,
        n => n,
    };
    pane.selection = None;
    let session = pane.snapshot.session;
    app.send(Message::Scroll { session, lines });
}

fn ask_close(app: &mut App, i: usize) {
    let Some(pane) = app.panes.get(i) else { return };
    if pane.ended() {
        remove_pane(app, i);
    } else if app.settings.confirm_close {
        app.confirm_close = Some(pane.snapshot.session);
    } else {
        let session = pane.snapshot.session;
        app.send(Message::Kill { session });
        remove_pane(app, i);
    }
}

fn confirm_close(app: &mut App) {
    let Some(session) = app.confirm_close.take() else {
        return;
    };
    app.send(Message::Kill { session });
    if let Some(i) = position(app, session) {
        remove_pane(app, i);
    }
}

fn remove_pane(app: &mut App, i: usize) {
    if i < app.panes.len() {
        app.panes.remove(i);
        app.focused = app.focused.min(app.panes.len().saturating_sub(1));
        name_panes(&mut app.panes);
        resize_all(app);
    }
}

fn pick_folder(start: Option<String>) -> Task<Msg> {
    let dialog = rfd::AsyncFileDialog::new().set_title("Folder for new sessions");
    let dialog = match start {
        Some(dir) => dialog.set_directory(dir),
        None => dialog,
    };
    Task::perform(dialog.pick_folder(), |picked| {
        Msg::Picked(picked.map(|f| f.path().display().to_string()))
    })
}

fn use_folder(app: &mut App, folder: &str) {
    app.show_folders = false;
    let Some(clean) = crate::recent::clean(folder) else {
        return;
    };
    if !std::path::Path::new(&clean).is_dir() {
        app.status = format!("The folder {clean} does not exist.");
        app.settings = Settings {
            recent_folders: crate::recent::remove(&app.settings.recent_folders, &clean),
            ..app.settings.clone()
        };
        return;
    }
    change_settings(app, |s| {
        s.recent_folders =
            crate::recent::push(&s.recent_folders, &clean, crate::settings::RECENT_CAP);
        s.folder = Some(clean.clone());
    });
}

/// The name of the session waiting for confirmation, for the dialog.
pub fn confirm_name(app: &App) -> Option<String> {
    let session = app.confirm_close?;
    position(app, session).map(|i| app.panes[i].name.clone())
}

fn change_settings(app: &mut App, change: impl FnOnce(&mut Settings)) {
    let mut next = app.settings.clone();
    change(&mut next);
    if next == app.settings {
        return;
    }
    app.settings = next;
    let Some(path) = app.settings_file.as_deref() else {
        return;
    };
    if let Err(e) = save_settings(path, &app.settings) {
        app.status = format!("Could not save settings: {e}");
    }
}

/// Where the settings file lives: `settings.json` in the native app's data folder.
pub fn settings_path() -> std::path::PathBuf {
    dawsha_supervisor::paths::data_dir().join("settings.json")
}

/// Reads the settings file; a missing file gives the defaults, problems give warnings.
pub fn load_settings() -> (Settings, Vec<String>) {
    match std::fs::read_to_string(settings_path()) {
        Ok(text) => settings::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Settings::default(), vec![]),
        Err(e) => (
            Settings::default(),
            vec![format!("Could not read settings: {e}")],
        ),
    }
}

fn save_settings(path: &std::path::Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, settings::to_json(settings))
}
