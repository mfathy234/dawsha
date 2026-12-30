//! The Sessions layouts: the Grid, Board and Side panel switch, what the board and the panel
//! remember, the View menu's choices and opening web links. None of it ends a session except
//! the board's "Close all", which asks first.

use super::panes::{remove_pane, resize_all};
use super::{App, Layout, Msg};
use crate::panel::PanelTab;
use crate::sessions_prefs::{GridStyle, SessionsPrefs, SideTab, PANEL_MAX, PANEL_MIN};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use iced::Task;
use std::time::Instant;

/// The session tab strip's height: the open tab runs into the pane under it.
pub const STRIP: f32 = crate::ui::tokens::H_XL;
/// The folded Side panel's rail.
pub const PANEL_RAIL: f32 = 36.0;
/// The board peek's header and reply bar.
pub const PEEK_HEAD: f32 = 44.0;
/// The reply bar under the peeked terminal.
pub const PEEK_REPLY: f32 = 56.0;

/// What the Sessions layouts keep while the window is open.
#[derive(Debug, Default)]
pub struct SessionsState {
    /// The session peeked at beside the board.
    pub peek: Option<u64>,
    /// The reply typed under the peek.
    pub reply: String,
    /// The board's project filter; empty means all.
    pub project: String,
    /// The board's agent filter; empty means all.
    pub agent: String,
    /// The reviewed sessions "Close all" is asking about.
    pub closing: Vec<u64>,
    /// The session whose Changes tab lists every file.
    pub all_changes: Option<u64>,
    /// The Done card being dragged.
    pub drag: Option<u64>,
    /// Whether the pointer is over the Reviewed column.
    pub over_reviewed: bool,
    /// Whether the list of tabs that did not fit is open.
    pub more_tabs: bool,
    /// Whether the Layouts popover is open.
    pub layouts_open: bool,
    /// The pointer's x and the panel's width when a resize began.
    pub resize: Option<(f32, f32)>,
    /// The widths when the panel's edge was taken.
    pub dock: Option<super::dock_resize::Held>,
    /// The session in Calm focus's large spot.
    pub large: Option<u64>,
    /// The Sessions layout that was last on screen; the way back from another page goes there.
    pub stood: Option<Layout>,
    /// Keeps one click from opening a link twice.
    pub once: crate::web_links::Once,
    /// Opens a web address. Only the real window sets it, so a test never starts a browser.
    pub opener: Option<Opener>,
}

/// Opens an accepted web address, or says why it could not.
pub type Opener = fn(&str) -> Result<(), String>;

/// Messages of the Sessions layouts.
#[derive(Debug, Clone, PartialEq)]
pub enum SessionsMsg {
    /// The Sessions view: the layout that was last used.
    Open,
    /// A session is to be shown: the Side panel stays, anything else goes to the grid.
    Show,
    /// Open the board's peek on a session.
    Peek(u64),
    /// Close the peek.
    ClosePeek,
    /// Leave the board for the grid on the peeked session.
    PeekInGrid(u64),
    /// The reply changed.
    Reply(String),
    /// Send the reply to the peeked session.
    SendReply,
    /// The board's project filter.
    Project(String),
    /// The board's agent filter.
    Agent(String),
    /// Move a Done session to Reviewed.
    Review(u64),
    /// Show what a session changed.
    Changes(u64),
    /// Ask to close the reviewed sessions.
    AskClose(Vec<u64>),
    /// Do not close them.
    KeepOpen,
    /// Close the ones still reviewed.
    ConfirmClose,
    /// A Done card is being dragged.
    Drag(u64),
    /// A card was clicked.
    Click(u64),
    /// The pointer came over the Reviewed column or left it.
    OverReviewed(bool),
    /// The dragged card was let go, wherever that is.
    Drop,
    /// Show a Side panel tab.
    Tab(SideTab),
    /// List every changed file of a session in the Changes tab.
    AllChanges(u64),
    /// Show a changed file's diff in Files: the session's folder and the path in its repository.
    ChangedFile(String, String),
    /// Open or fold the Side panel.
    PanelOpen(bool),
    /// The pointer pressed the panel's edge.
    ResizeStart,
    /// The pointer let go of it.
    ResizeEnd,
    /// The panel's edge, dragged.
    Dock(super::dock_resize::DockMsg),
    /// Open or close the list of hidden tabs.
    MoreTabs,
    /// Show a session picked from that list.
    PickTab(usize),
    /// Turn dimming of other sessions on or off.
    Dim,
    /// Open or close the Layouts popover.
    Layouts,
    /// Choose how the grid is arranged.
    Style(GridStyle),
    /// Whether the picked session moves to the large spot.
    FocusMoves,
    /// Open a web address from program output.
    OpenLink(String),
    /// The pointer left a terminal.
    Unhover,
}

/// Whether `layout` is one of the Sessions layouts.
pub fn is_sessions(layout: Layout) -> bool {
    matches!(
        layout,
        Layout::Grid | Layout::Focus | Layout::Chat | Layout::Board | Layout::Panel
    )
}

/// Whether the layout shows one session under the tab strip.
pub fn single(layout: Layout) -> bool {
    matches!(layout, Layout::Focus | Layout::Panel)
}

fn position(app: &App, session: u64) -> Option<usize> {
    app.panes
        .iter()
        .position(|p| p.snapshot.session.0 == session)
}

fn prefs(app: &mut App, change: impl FnOnce(&mut SessionsPrefs)) {
    super::change_settings(app, |settings| change(&mut settings.sessions));
}

/// Remembers the layout the person chose; Focus and Chat are passing states of the grid.
pub(super) fn chosen(app: &mut App, layout: Layout) {
    let saved = matches!(layout, Layout::Grid | Layout::Board | Layout::Panel);
    if saved && app.settings.sessions.layout != layout {
        prefs(app, |p| p.layout = layout);
    }
    if layout != Layout::Board {
        app.sessions.peek = None;
        app.sessions.drag = None;
    }
    app.sessions.more_tabs = false;
}

/// A pane took the focus: the large spot and the panel follow it.
pub(super) fn focused(app: &mut App) -> Task<Msg> {
    if app.layout == Layout::Board && app.peeked() != Some(app.focused) {
        return super::update(app, Msg::SetLayout(Layout::Grid));
    }
    let calm = app.layout == Layout::Grid && app.settings.sessions.grid_style == GridStyle::Focus;
    if single(app.layout) || calm {
        resize_all(app);
    }
    Task::none()
}

/// Says whether a panel shows In this chat or the Plan tab, whose reads run only while they are on screen.
pub(super) fn sync_side(app: &mut App) {
    app.panel.side_chat = app.side_tab_on_screen() == Some(SideTab::InChat);
    app.panel.side_plan = app.side_tab_on_screen() == Some(SideTab::Plan);
}

/// Shows a tab of the focused session's panel as Dawsha 1 does: docked beside the grid in the
/// Sidebar frame, otherwise in the Side panel layout.
pub(super) fn show_side(app: &mut App, tab: SideTab) -> Task<Msg> {
    if !is_sessions(app.layout) {
        let open = super::update(app, Msg::Sessions(SessionsMsg::Open));
        if !is_sessions(app.layout) {
            return open;
        }
        return Task::batch([open, show_side(app, tab)]);
    }
    if app.side_tab() != tab || app.panel.tab != PanelTab::Session {
        super::panel::invalidate_hidden_reads(app);
    }
    app.panel.tab = PanelTab::Session;
    let docks = matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Chat)
        && (app.settings.appearance.framed() || app.panel.open);
    let switch = if docks {
        app.panel.open = true;
        Task::none()
    } else if app.layout != Layout::Panel {
        super::update(app, Msg::SetLayout(Layout::Panel))
    } else {
        Task::none()
    };
    prefs(app, |p| {
        p.panel_tab = tab;
        p.panel_open |= !docks;
    });
    let session = app
        .panes
        .get(app.focused)
        .map(|pane| pane.snapshot.session.0);
    if let Some(session) = session.filter(|_| app.side_tab() != tab) {
        super::care::change(app, session, |mine| mine.side = Some(tab));
    }
    super::db::beside::panel_opened(app);
    resize_all(app);
    Task::batch([switch, read_side(app, tab)])
}

/// Reads what the picked tab shows.
pub(super) fn read_side(app: &mut App, tab: SideTab) -> Task<Msg> {
    sync_side(app);
    match tab {
        SideTab::Plan => super::session::inventory_read(app),
        SideTab::InChat => Task::batch([
            super::session::workers_read(app),
            super::session::inventory_read(app),
        ]),
        SideTab::Http if app.http.workspace.is_none() => {
            super::update(app, Msg::Http(super::http::HttpMsg::Load))
        }
        _ => Task::none(),
    }
}

/// Follows which of the panel's tabs is on screen.
pub(super) fn tick(app: &mut App) {
    sync_side(app);
}

/// The pointer moved while the panel's edge is held.
pub(super) fn resize_to(app: &mut App, x: f32) {
    let Some((from, width)) = app.sessions.resize else {
        // The first position after the press is where the drag starts.
        return;
    };
    if from < 0.0 {
        app.sessions.resize = Some((x, width));
        return;
    }
    let next = (width + from - x).round().clamp(PANEL_MIN, PANEL_MAX);
    if next != app.settings.sessions.panel_width {
        app.settings.sessions.panel_width = next;
        resize_all(app);
    }
}

fn open_link(app: &mut App, url: &str) {
    // Refused addresses do not count as the click's one open.
    if crate::external::is_web_url(url) && !app.sessions.once.allow(Instant::now()) {
        return;
    }
    let Some(opener) = app.sessions.opener else {
        return;
    };
    if let Err(error) = crate::external::open_with(url, opener) {
        app.status = error;
    }
}

fn send_reply(app: &mut App) -> Task<Msg> {
    let Some(index) = app.peeked() else {
        return Task::none();
    };
    let Some(pane) = app.panes.get(index) else {
        return Task::none();
    };
    let kind = pane.kind;
    let session = pane.snapshot.session;
    let tail = pane.live_lines().join("\n");
    let waiting = pane.activity == Some(dawsha_status::rules::RuleState::Blocked);
    let agent = kind.agent().unwrap_or("shell");
    if let Some(why) = crate::prompt_guard::refusal(&pane.name, agent, pane.ended(), waiting, &tail)
    {
        app.status = why;
        return Task::none();
    }
    let Some(bytes) = crate::chat::composer_bytes(&app.sessions.reply) else {
        return Task::none();
    };
    app.sessions.reply.clear();
    super::when_done::typed(app, session, &bytes);
    app.send(Message::Input { session, bytes });
    super::chat::submit_later(session, kind)
}

/// Whether a session may still be closed as reviewed: it has not started again since.
fn reviewed(app: &App, session: u64) -> bool {
    position(app, session).is_some_and(|i| {
        let pane = &app.panes[i];
        let state = app
            .sidebar
            .clocks
            .get(&session)
            .map_or_else(|| super::sidebar::pane_state(pane), |c| c.state);
        crate::sessions_board::column(state) == crate::sessions_board::Column::Reviewed
    })
}

fn close_reviewed(app: &mut App) {
    for session in std::mem::take(&mut app.sessions.closing) {
        if !reviewed(app, session) {
            continue;
        }
        if let Some(i) = position(app, session) {
            if !app.panes[i].ended() {
                app.send(Message::Kill {
                    session: SessionId(session),
                });
            }
            remove_pane(app, i);
        }
    }
}

fn peek(app: &mut App, session: u64) -> Task<Msg> {
    let Some(i) = position(app, session) else {
        return Task::none();
    };
    app.sessions.peek = Some(session);
    app.sessions.reply.clear();
    app.focused = i;
    resize_all(app);
    Task::none()
}

/// Whether the way back from another page goes to an enlarged pane: it is still enlarged after the visit. On the
/// sessions themselves the way out of it is the grid.
fn comes_back_enlarged(app: &App) -> bool {
    let away = !is_sessions(app.layout) || app.show_settings;
    away && app.sessions.stood == Some(Layout::Focus) && !app.panes.is_empty()
}

/// The layout a session is shown in: the Side panel when the person uses it, otherwise the grid.
pub(super) fn shown_layout(app: &App) -> Layout {
    if comes_back_enlarged(app) {
        Layout::Focus
    } else if app.settings.sessions.layout == Layout::Panel {
        Layout::Panel
    } else {
        Layout::Grid
    }
}

/// Handles one message of the Sessions layouts.
pub(super) fn update(app: &mut App, message: SessionsMsg) -> Task<Msg> {
    match message {
        SessionsMsg::Open => {
            let layout = match app.settings.sessions.layout {
                saved if is_sessions(saved) => saved,
                _ => Layout::Grid,
            };
            let layout = if comes_back_enlarged(app) {
                Layout::Focus
            } else {
                layout
            };
            return super::update(app, Msg::SetLayout(layout));
        }
        SessionsMsg::Show => {
            let chosen = app.settings.sessions.layout;
            let layout = shown_layout(app);
            let shown = super::update(app, Msg::SetLayout(layout));
            // The board cannot show a session itself; it stays the person's choice all the same.
            if chosen == Layout::Board {
                prefs(app, |p| p.layout = chosen);
            }
            return shown;
        }
        SessionsMsg::Peek(session) => return peek(app, session),
        SessionsMsg::ClosePeek => app.sessions.peek = None,
        SessionsMsg::PeekInGrid(session) => {
            let shown = super::update(app, Msg::SetLayout(Layout::Grid));
            if let Some(i) = position(app, session) {
                return Task::batch([shown, super::update(app, Msg::Focus(i))]);
            }
            return shown;
        }
        SessionsMsg::Reply(text) => app.sessions.reply = text,
        SessionsMsg::SendReply => return send_reply(app),
        SessionsMsg::Project(id) => app.sessions.project = id,
        SessionsMsg::Agent(id) => app.sessions.agent = id,
        SessionsMsg::Review(session) => super::sidebar::mark_seen(app, session),
        SessionsMsg::Changes(session) => {
            if let Some(i) = position(app, session) {
                return super::update(app, Msg::OpenPaneGit(i));
            }
        }
        SessionsMsg::AskClose(sessions) => app.sessions.closing = sessions,
        SessionsMsg::KeepOpen => app.sessions.closing.clear(),
        SessionsMsg::ConfirmClose => close_reviewed(app),
        SessionsMsg::Drag(session) => app.sessions.drag = Some(session),
        SessionsMsg::Click(session) => {
            app.sessions.drag = None;
            return peek(app, session);
        }
        SessionsMsg::OverReviewed(over) => app.sessions.over_reviewed = over,
        SessionsMsg::Drop => {
            let dragged = app.sessions.drag.take();
            if let Some(session) = dragged.filter(|_| app.sessions.over_reviewed) {
                super::sidebar::mark_seen(app, session);
            }
        }
        SessionsMsg::Tab(tab) => return show_side(app, tab),
        SessionsMsg::AllChanges(session) => app.sessions.all_changes = Some(session),
        SessionsMsg::ChangedFile(folder, path) => {
            app.files.set_folder(Some(folder));
            app.files.mode = crate::files_ui::FilesMode::SourceControl;
            let shown = super::update(app, Msg::SetLayout(Layout::Files));
            let diff = super::files::files_update(app, crate::files_ui::FilesMsg::ScmSelect(path));
            return Task::batch([shown, diff]);
        }
        SessionsMsg::PanelOpen(open) => {
            // Folded only for want of room: the other panel makes way.
            if open && app.panel.open && !app.side_shown(app.sessions_room()) {
                // Closing reads nothing, so there is no task to keep.
                let _ = super::panel::toggle(app);
            }
            prefs(app, |p| p.panel_open = open);
            super::db::beside::panel_opened(app);
            resize_all(app);
            sync_side(app);
        }
        SessionsMsg::Dock(message) => super::dock_resize::update(app, message),
        SessionsMsg::ResizeStart => {
            app.sessions.resize = Some((-1.0, app.settings.sessions.panel_width));
        }
        SessionsMsg::ResizeEnd => {
            if app.sessions.resize.take().is_some() {
                // The width is already in the settings; this writes the file.
                super::prefs::save_now(app);
            }
        }
        SessionsMsg::MoreTabs => app.sessions.more_tabs = !app.sessions.more_tabs,
        SessionsMsg::PickTab(index) => {
            app.sessions.more_tabs = false;
            return super::update(app, Msg::Focus(index));
        }
        SessionsMsg::Dim => prefs(app, |p| p.dim_others = !p.dim_others),
        SessionsMsg::Layouts => {
            app.show_view_menu = false;
            app.show_more = false;
            app.sessions.layouts_open = !app.sessions.layouts_open;
        }
        SessionsMsg::Style(style) => {
            prefs(app, |p| p.grid_style = style);
            resize_all(app);
        }
        SessionsMsg::FocusMoves => {
            app.sessions.large = app
                .panes
                .get(app.large_pane())
                .map(|p| p.snapshot.session.0);
            prefs(app, |p| p.focus_moves_selected = !p.focus_moves_selected);
            resize_all(app);
        }
        SessionsMsg::OpenLink(url) => open_link(app, &url),
        SessionsMsg::Unhover => app.hover.set(None),
    }
    Task::none()
}
