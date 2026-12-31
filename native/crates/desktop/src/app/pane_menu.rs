//! The pane header's "…" menu: the released entries, its sub-menus and its keys.

use super::care::CareMsg;
use super::merge_back::{pane_worktree, MergeMsg};
use super::sidebar::{Menu, SidebarMsg};
use super::turns::TurnMsg;
use super::{App, Layout, Msg, LAUNCHERS};
use crate::accounts_view::Face;
use crate::pane::Kind;
use crate::sessions_prefs::GridStyle;
use crate::ui::icons::{self, Icon};
use iced::keyboard::{self, key::Named, Key};
use iced::Task;

/// The id of the menu's scroller.
pub const SCROLL_ID: &str = "pane-menu";

/// A list that takes the menu's place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    Move,
    Tag,
    Terminal,
    /// The Claude account the session runs on.
    Account,
}

#[derive(Debug, Default)]
pub struct PaneMenu {
    pub sub: Option<Sub>,
    /// The list was opened by a button of its own (the tab row's "+", the account's name), not from the "…" menu.
    pub picker: bool,
    /// Where the arrow keys stand, counted over the rows that can be pressed.
    pub cursor: usize,
}

#[derive(Debug, Clone)]
pub enum PaneMenuMsg {
    /// The pointer entered this pressable row: the highlight follows it, so that only one row is lit.
    Point(usize),
    Sub(Sub),
    /// Opens a list of a session under a button of its own, or closes it: its right edge and top.
    List(Sub, u64, f32, f32),
    Move(u64, usize),
    Large(u64),
    Pin(u64),
    Terminal(u64, usize),
    Find(u64),
    Replay(u64),
    Export(u64),
    CopyReply(u64),
    CopyPrompt(u64),
    Clear(u64),
    Restart(u64),
    Handoff(u64, usize),
    Timeline(u64),
    Run(u64, Box<Msg>),
    HandoffReady(usize, String, String, Option<std::path::PathBuf>),
    Exported(Result<Option<String>, String>),
}

pub struct Item {
    pub label: String,
    pub icon: Option<Icon>,
    pub hint: Option<String>,
    /// None when the entry cannot be pressed.
    pub press: Option<Msg>,
    /// Why it cannot.
    pub reason: Option<&'static str>,
    pub danger: bool,
    pub checked: bool,
    /// The agent whose mark leads the row in place of an icon.
    pub mark: Option<Kind>,
    /// The account whose disc leads the row.
    pub face: Option<Face>,
}

pub enum Row {
    Heading(&'static str),
    /// Why nothing in the list can be pressed now.
    Refused(&'static str),
    Separator,
    Item(Box<Item>),
}

fn item(label: impl Into<String>, icon: Icon, press: Msg) -> Item {
    Item {
        label: label.into(),
        icon: Some(icon),
        hint: None,
        press: Some(press),
        reason: None,
        danger: false,
        checked: false,
        mark: None,
        face: None,
    }
}

fn keyed(app: &App, mut item: Item, command: &str) -> Item {
    item.hint = crate::commands::shortcut_for(app, command);
    item
}

fn off(mut item: Item, reason: &'static str) -> Item {
    item.press = None;
    item.reason = Some(reason);
    item
}

fn act(message: PaneMenuMsg) -> Msg {
    Msg::PaneMenu(message)
}

fn position(app: &App, session: u64) -> Option<usize> {
    app.panes
        .iter()
        .position(|p| p.snapshot.session.0 == session)
}

/// The launchers a pane can be continued in: the agents it is not.
fn others(app: &App, i: usize) -> Vec<usize> {
    let kind = app.panes[i].kind;
    if kind.agent().is_none() {
        return Vec::new();
    }
    LAUNCHERS
        .iter()
        .enumerate()
        .filter(|(_, (each, _, _))| each.agent().is_some() && *each != kind)
        .map(|(at, _)| at)
        .collect()
}

fn can_make_large(app: &App, i: usize) -> bool {
    app.layout == Layout::Grid
        && app.settings.sessions.grid_style == GridStyle::Focus
        && (0..app.panes.len())
            .filter(|&at| app.awake(at) && !app.panes[at].behind)
            .count()
            > 1
        && app.large_pane() != i
}

fn recorded(app: &App, session: u64) -> bool {
    let session = dawsha_core::ids::SessionId(session);
    app.recording_paused.contains_key(&session)
        || app
            .panel
            .recordings
            .entries
            .iter()
            .flatten()
            .any(|entry| entry.live && crate::recordings::session_id(&entry.id) == Some(session))
}

/// What the menu of pane `i` lists now, in the released order.
pub fn rows(app: &App, i: usize, extras: Vec<(String, Option<Msg>)>) -> Vec<Row> {
    let Some(pane) = app.panes.get(i) else {
        return Vec::new();
    };
    if let Some(sub) = app.pane_menu.sub {
        return super::pane_menu_sub::rows(app, i, sub);
    }
    let session = pane.snapshot.session.0;
    let run = |msg: Msg| act(PaneMenuMsg::Run(session, Box::new(msg)));
    let care = |msg: CareMsg| Msg::Sidebar(SidebarMsg::Care(msg));
    let sub = |sub| act(PaneMenuMsg::Sub(sub));
    let mut rows = vec![
        Row::Heading("Pane"),
        Row::Item(Box::new(item("Move pane…", icons::LAYOUT, sub(Sub::Move)))),
    ];
    let mut push = |item: Item| rows.push(Row::Item(Box::new(item)));
    if can_make_large(app, i) {
        let large = item(
            "Make large",
            icons::MAXIMIZE,
            act(PaneMenuMsg::Large(session)),
        );
        push(large);
    }
    let (starred, pinned) = (pane.mine.starred, super::tabs::pinned(app, i));
    let star = if starred { "Unpin" } else { "Pin to top" };
    push(item(
        star,
        icons::PIN,
        care(CareMsg::Pin(session, !starred)),
    ));
    let pin = if pinned { "Unpin pane" } else { "Pin pane" };
    push(item(pin, icons::PIN, act(PaneMenuMsg::Pin(session))));
    push(item("Tag…", icons::TAG, sub(Sub::Tag)));

    rows.push(Row::Separator);
    rows.push(Row::Heading("Session"));
    let mut push = |item: Item| rows.push(Row::Item(Box::new(item)));
    push(item("New terminal", icons::PLUS, sub(Sub::Terminal)));
    push(item(
        "Database beside",
        icons::DATABASE,
        run(Msg::Databases(super::DbMsg::Beside(super::BesideMsg::Open))),
    ));
    let side = item(
        "Ask on the side",
        icons::SPEECH,
        run(Msg::SideChat(super::side_chat::SideChatMsg::Open(
            dawsha_core::ids::SessionId(session),
        ))),
    );
    let side = match pane.kind {
        Kind::Antigravity => off(side, "Antigravity cannot copy a conversation"),
        Kind::Shell => off(side, "A shell has no conversation"),
        _ if pane.launch.is_none() || pane.agent_session.is_none() => {
            off(side, "This session has not started yet")
        }
        _ => side,
    };
    push(side);
    if pane.kind == Kind::Claude && super::own_account::offered(app) {
        push(item("Account…", icons::PERSON, sub(Sub::Account)));
    }
    let find = item("Find…", icons::SEARCH, act(PaneMenuMsg::Find(session)));
    push(keyed(app, find, "pane.find"));
    let replay = act(PaneMenuMsg::Replay(session));
    push(item("Replay session", icons::REPLAY, replay));
    let export = act(PaneMenuMsg::Export(session));
    push(item("Export transcript…", icons::DOWNLOAD, export));
    let title = super::sidebar::sessions(app)
        .into_iter()
        .find(|s| s.id == session)
        .map_or_else(|| pane.name.clone(), |s| s.title);
    let name = Msg::Sidebar(SidebarMsg::Copy(title));
    push(item("Copy session name", icons::COPY, name));
    let reply = act(PaneMenuMsg::CopyReply(session));
    push(item("Copy last reply", icons::COPY, reply));
    let prompt = act(PaneMenuMsg::CopyPrompt(session));
    push(item("Copy current prompt", icons::COPY, prompt));
    let clear = item(
        "Clear scrollback",
        icons::ERASER,
        act(PaneMenuMsg::Clear(session)),
    );
    push(if app.term.can_clear {
        clear
    } else {
        off(clear, "Restart the background service to clear scrollback")
    });
    let id = dawsha_core::ids::SessionId(session);
    if matches!(pane.kind, Kind::Claude | Kind::Codex) && !pane.ended() {
        let compact = run(Msg::Turn(TurnMsg::Compact(id)));
        push(item("Compact the conversation", icons::DOWNLOAD, compact));
        let forget = run(Msg::Turn(TurnMsg::ClearAsk(id)));
        push(item("Clear the conversation…", icons::ERASER, forget));
    }
    let paused = app.recording_paused.get(&id).copied().unwrap_or(false);
    let label = if paused {
        "Resume recording"
    } else {
        "Pause recording"
    };
    let pause = item(
        label,
        icons::HISTORY,
        run(Msg::SetRecordingPaused(id, !paused)),
    );
    push(if recorded(app, session) {
        pause
    } else {
        off(pause, "This terminal is not being recorded")
    });
    if pane.ended() {
        let restart = act(PaneMenuMsg::Restart(session));
        push(item("Restart", icons::REFRESH, restart));
    }

    let handoffs = others(app, i);
    if !handoffs.is_empty() {
        rows.push(Row::Separator);
        rows.push(Row::Heading("Hand over"));
        for at in handoffs {
            let label = format!("Continue in {}", LAUNCHERS[at].0.label());
            let press = act(PaneMenuMsg::Handoff(session, at));
            let mut entry = item(label, icons::PLUS, press);
            entry.mark = Some(LAUNCHERS[at].0);
            rows.push(Row::Item(Box::new(entry)));
        }
    }

    rows.push(Row::Separator);
    rows.push(Row::Heading("Open and review"));
    let mut push = |item: Item| rows.push(Row::Item(Box::new(item)));
    let timeline = item(
        "Show session timeline",
        icons::HISTORY,
        act(PaneMenuMsg::Timeline(session)),
    );
    push(keyed(app, timeline, "session.timeline"));
    if pane.kind.agent().is_some() {
        let chat = Msg::Sidebar(SidebarMsg::PaneInventory(session));
        let chat = item("In this chat", icons::INVENTORY, chat);
        push(keyed(app, chat, "pane.inventory"));
    }
    if app.settings.knowledge.for_agent(pane.kind) {
        let ask = super::knowledge::KnowledgeMsg::Learn(session);
        let learn = item(
            "What did this session learn?",
            icons::READING,
            run(Msg::Knowledge(ask)),
        );
        let on =
            super::notebook_links::pane_project(app, pane.snapshot.session).is_some_and(|folder| {
                let key = app.knowledge.key_of(&folder);
                app.settings.knowledge.is_on(&key)
            });
        push(match on {
            true => learn,
            false => off(learn, "Knowledge is off for this project"),
        });
    }
    // A repository's status is kept under the root Git reports for the folder.
    let repository = pane.launch.as_ref().is_some_and(|launch| {
        let root = app.pane_git_roots.get(&launch.cwd).unwrap_or(&launch.cwd);
        matches!(
            app.pane_git_status.get(root),
            Some(super::PaneGitStatus::Ready(_))
        )
    });
    let changes = keyed(
        app,
        item("Changes…", icons::COMMIT, run(Msg::OpenPaneGit(i))),
        "pane.changes",
    );
    push(if repository {
        changes
    } else {
        off(changes, "This pane folder is not a git repository")
    });
    if pane_worktree(pane).is_some() {
        let merge = run(Msg::Merge(MergeMsg::Open(session)));
        push(item("Merge back…", icons::COMMIT, merge));
    }
    if pane.kind == Kind::Claude && app.bridge.as_ref().is_some_and(|bridge| !bridge.installed) {
        let on = Msg::AskBridge(crate::bridge::BridgeAction::Install);
        push(item("Turn on live info", icons::INFO, run(on)));
    }
    for (label, press) in extras {
        push(Item {
            label,
            icon: None,
            hint: None,
            press: press.map(run),
            reason: None,
            danger: false,
            checked: false,
            mark: None,
            face: None,
        });
    }

    rows.push(Row::Separator);
    let mut close = item(
        "Close pane",
        icons::CLOSE,
        Msg::Tabs(super::tabs::TabsMsg::AskClosePane(session)),
    );
    close.danger = true;
    rows.push(Row::Item(Box::new(close)));
    rows
}

/// Whether a list of a session hangs under its own button.
pub fn list_open(app: &App, sub: Sub, session: u64) -> bool {
    app.pane_menu.picker
        && app.pane_menu.sub == Some(sub)
        && matches!(app.sidebar.menu, Some(Menu::Pane(id, ..)) if id == session)
}

pub use super::pane_menu_sub::start_rows;

/// The open menu that the arrow keys walk, with its rows.
fn open_rows(app: &App) -> Option<(Menu, Vec<Row>)> {
    let menu = app.sidebar.menu.as_ref()?;
    let rows = match menu {
        Menu::Pane(session, ..) => {
            let i = position(app, *session)?;
            rows(app, i, crate::view::pane_menu_extras(app, i))
        }
        Menu::Start(launcher, _) => start_rows(app, *launcher),
        _ => return None,
    };
    Some((menu.clone(), rows))
}

/// The arrows, Enter and Escape of an open menu; no other key reaches the program behind it.
pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed { key, .. } = event else {
        return None;
    };
    let (menu, rows) = open_rows(app)?;
    let presses: Vec<Msg> = rows
        .into_iter()
        .filter_map(|row| match row {
            Row::Item(item) => item.press,
            _ => None,
        })
        .collect();
    let count = presses.len().max(1);
    let cursor = app.pane_menu.cursor.min(count - 1);
    let before = cursor;
    match key {
        Key::Named(Named::ArrowDown) => app.pane_menu.cursor = (cursor + 1) % count,
        Key::Named(Named::ArrowUp) => app.pane_menu.cursor = (cursor + count - 1) % count,
        Key::Named(Named::Home) => app.pane_menu.cursor = 0,
        Key::Named(Named::End) => app.pane_menu.cursor = count - 1,
        Key::Named(Named::Enter) => {
            if let Some(press) = presses.into_iter().nth(cursor) {
                return Some(super::update(app, press));
            }
        }
        Key::Named(Named::Escape | Named::ArrowLeft)
            if app.pane_menu.sub.is_some() && !app.pane_menu.picker =>
        {
            app.pane_menu = PaneMenu::default();
        }
        Key::Named(Named::Escape) => {
            return Some(super::update(app, Msg::Sidebar(SidebarMsg::Menu(menu))));
        }
        _ => {}
    }
    if app.pane_menu.cursor != before && count > 1 {
        let y = app.pane_menu.cursor as f32 / (count - 1) as f32;
        let to = iced::widget::scrollable::RelativeOffset { x: 0.0, y };
        return Some(iced::widget::operation::snap_to(SCROLL_ID, to));
    }
    Some(Task::none())
}

pub(super) fn update(app: &mut App, message: PaneMenuMsg) -> Task<Msg> {
    if let PaneMenuMsg::Point(row) = message {
        app.pane_menu.cursor = row;
        return Task::none();
    }
    if let PaneMenuMsg::Sub(sub) = message {
        app.pane_menu.sub = Some(sub);
        app.pane_menu.cursor = 0;
        return Task::none();
    }
    if let PaneMenuMsg::List(sub, session, right, top) = message {
        let open = list_open(app, sub, session);
        app.sidebar.menu = (!open).then_some(Menu::Pane(session, right, top));
        app.pane_menu = PaneMenu {
            sub: Some(sub),
            picker: true,
            cursor: 0,
        };
        return Task::none();
    }
    match message {
        PaneMenuMsg::HandoffReady(launcher, folder, text, saved) => {
            super::pane_menu_transcript::handoff_ready(app, launcher, folder, text, saved)
        }
        PaneMenuMsg::Exported(done) => {
            match done {
                Ok(Some(path)) => app.status = format!("Transcript saved to {path}"),
                Ok(None) => {}
                Err(error) => app.status = format!("Could not export the transcript: {error}"),
            }
            Task::none()
        }
        message => {
            app.sidebar.menu = None;
            super::pane_menu_jobs::run(app, message)
        }
    }
}
