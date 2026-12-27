//! The database pane beside the terminals: where it stands, what opens and closes it, and what it shows in place of
//! the Databases page's tabs. It shows the one database state, `app.db`, and is never a session.

use super::{Confirm, DbMsg, DocKind, GridMsg, PaneTarget};
use crate::app::panes::resize_all;
use crate::app::sessions::SessionsMsg;
use crate::app::{change_settings, App, Layout, Msg};
use crate::sessions_prefs::{DB_PANE_DEFAULT, DB_PANE_MAX, DB_PANE_MIN, PANEL_MAX, PANEL_MIN};
use crate::theme::GAP;
use iced::Task;

/// The least width the terminals keep while the pane is wider than its least.
const TERMINALS: f32 = 360.0;
/// The least width the terminals keep at all.
const TERMINALS_LEAST: f32 = 240.0;

/// The pane as the person left it.
#[derive(Debug, Clone, PartialEq)]
pub struct Beside {
    /// The width the person chose.
    pub width: f32,
    /// Whether it stands left of the terminals.
    pub left: bool,
    /// Whether it takes the terminals' room as well.
    pub large: bool,
}

/// What the pane holds while it is open, beside the database state itself.
#[derive(Debug, Default)]
pub struct PaneUi {
    /// The session that had the keyboard when the pane took it; the pane has it while that session stays focused.
    pub keys: Option<u64>,
    /// Whether the person is asked which database to open.
    pub choosing: bool,
    /// Whether the question above was settled for this opening.
    pub(super) decided: bool,
    /// The width when a drag of the gap began.
    pub drag: Option<f32>,
    /// Whether the docked panel is in front where the two share a column.
    pub behind: bool,
    /// Whether an agent showed something in the pane while it was behind.
    pub dot: bool,
    /// The agent that worked after the shown rows were read.
    pub stale: Option<String>,
    /// What the watch for that agent remembers.
    pub(super) watch: super::beside_watch::Watch,
    /// The database did not connect: the pane is a row under the terminals until it does.
    pub down: Option<Down>,
    /// Whether the full error stands open under that row.
    pub details: bool,
}

/// A connection that failed.
#[derive(Debug, Clone)]
pub struct Down {
    pub error: String,
    /// When the pane last changed its height for it.
    pub since: std::time::Instant,
}

/// What a person does with the pane.
#[derive(Debug, Clone)]
pub enum BesideMsg {
    /// Show it beside the terminals and give it the keyboard.
    Open,
    /// Close it, asking first when changes would be lost.
    Close,
    /// Make it large, or small again.
    Large,
    /// Put it left (`true`) or right of the terminals.
    Side(bool),
    /// The gap beside it is held.
    DragStart,
    /// The gap moved this far since it was held.
    Drag(f32),
    /// The gap was let go.
    DragEnd,
    /// The gap was pressed twice: back to the first width.
    DragReset,
    /// A press inside it.
    Focus,
    /// Show or hide the full error of a database that did not connect.
    Details,
    /// The switch of a shared column: the database (`true`) or the docked panel in front.
    Front(bool),
    /// The database chosen where several are saved.
    Connection(String),
    /// Show something else in it.
    Show(PaneTarget),
    /// The Query button: a query on the shown table, or back to the table.
    Query,
    /// Read the shown rows again.
    Refresh,
    /// "Put in terminal".
    Put,
    /// Type the rows into the session in this pane.
    PutInto(usize),
    /// Leave for the Databases page.
    Page,
    /// The popup that chooses a server and a database.
    Pick(super::PickMsg),
}

/// The session the keyboard belongs to, or 0 when there is none.
fn focused_id(app: &App) -> u64 {
    app.panes
        .get(app.focused)
        .map_or(0, |pane| pane.snapshot.session.0)
}

/// Whether the pane is open on this page, in front or behind the docked panel.
pub(crate) fn open_here(app: &App) -> bool {
    app.db_beside.is_some()
        && matches!(
            app.layout,
            Layout::Grid | Layout::Focus | Layout::Panel | Layout::Chat
        )
        && !app.show_settings
        && app.recording_replay.is_none()
        && app.orch.open.is_none()
        && app.orch.morning.is_none()
}

/// Whether the pane is on screen now.
pub(crate) fn shown(app: &App) -> bool {
    open_here(app) && {
        let columns = app.columns();
        !columns.shared || columns.db_front
    }
}

/// The docked panel was opened: it is the one in front of a shared column.
pub(crate) fn panel_opened(app: &mut App) {
    if panel_there(app) {
        app.db.pane.behind = true;
    }
}

/// Whether a panel is open that the pane may have to share its column with.
fn panel_there(app: &App) -> bool {
    app.drawer_open() || (app.layout == Layout::Panel && app.settings.sessions.panel_open)
}

/// Whether keys go to the pane and not to a terminal.
pub(crate) fn has_keys(app: &App) -> bool {
    shown(app) && app.db.pane.keys == Some(focused_id(app))
}

/// Gives the pane the keyboard.
pub(super) fn take_keys(app: &mut App) {
    app.db.pane.keys = Some(focused_id(app));
}

/// Gives the keyboard back to the focused terminal.
pub(crate) fn release_keys(app: &mut App) {
    app.db.pane.keys = None;
}

/// The width the pane gets in `room`: the chosen one, less when the terminals would be squeezed.
pub fn fit_width(wanted: f32, room: f32) -> f32 {
    let most = (room - GAP - TERMINALS).min(DB_PANE_MAX);
    let least = DB_PANE_MIN.min(room - GAP - TERMINALS_LEAST);
    wanted.min(most).max(least).max(1.0)
}

fn remember(app: &mut App) {
    let pane = app.db_beside.clone();
    change_settings(app, |settings| {
        let saved = &mut settings.sessions.db_pane;
        saved.open = pane.is_some();
        if let Some(pane) = pane {
            saved.width = pane.width;
            saved.left = pane.left;
        }
    });
}

/// The pane as the settings left it, at start.
pub(crate) fn restored(settings: &crate::settings::Settings) -> Option<Beside> {
    let saved = &settings.sessions.db_pane;
    saved.open.then_some(Beside {
        width: saved.width,
        left: saved.left,
        large: false,
    })
}

/// Shows the pane beside the terminals. With `focus` it also brings the terminals' page forward and takes the
/// keyboard; without, nothing the person is doing moves.
pub(crate) fn open(app: &mut App, focus: bool) -> Task<Msg> {
    let fresh = app.db_beside.is_none();
    if fresh {
        let saved = app.settings.sessions.db_pane.clone();
        app.db_beside = Some(Beside {
            width: saved.width,
            left: saved.left,
            large: false,
        });
        app.db.pane = PaneUi {
            behind: !focus && panel_there(app),
            ..PaneUi::default()
        };
        remember(app);
    }
    if !focus && app.db.pane.behind {
        app.db.pane.dot = true;
    }
    let mut tasks = Vec::new();
    if focus {
        app.show_new = false;
        app.db.pane.behind = false;
        app.db.pane.dot = false;
        if !matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel) || app.show_settings
        {
            tasks.push(crate::app::update(app, Msg::Sessions(SessionsMsg::Open)));
        }
        if !shown(app) {
            tasks.push(crate::app::update(app, Msg::SetLayout(Layout::Grid)));
        }
        app.db.pane.keys = Some(focused_id(app));
    }
    tasks.push(connect(app));
    resize_all(app);
    Task::batch(tasks)
}

/// Reads the saved connections once, then settles which one the pane shows.
fn connect(app: &mut App) -> Task<Msg> {
    if !app.db.loaded && app.db.load_error.is_none() {
        return super::run::load(app);
    }
    settle(app)
}

/// After any database message: decides once per opening whether to ask "Which database?", and remembers the
/// connection in use.
pub(super) fn settle(app: &mut App) -> Task<Msg> {
    mark_selecting(app);
    if app.db_beside.is_none() || !app.db.loaded {
        return Task::none();
    }
    let mut task = Task::none();
    if !app.db.pane.decided {
        app.db.pane.decided = true;
        let last = app.settings.sessions.db_pane.connection.clone();
        let known = |id: &str| app.db.connections.iter().any(|c| c["id"] == id);
        if app.db.connections.len() < 2 || !app.db.docs.is_empty() {
            app.db.pane.choosing = false;
        } else if !last.is_empty() && known(&last) {
            app.db.pane.choosing = false;
            if last != app.db.selected {
                task = super::messages::switch(app, last);
            }
        } else {
            app.db.pane.choosing = true;
        }
    }
    let used = !app.db.pane.choosing && !app.db.docs.is_empty();
    if used && app.settings.sessions.db_pane.connection != app.db.selected {
        let id = app.db.selected.clone();
        change_settings(app, |settings| settings.sessions.db_pane.connection = id);
    }
    follow_connection(app);
    task
}

/// Keeps the pane a row while the database does not connect, a retry included.
fn follow_connection(app: &mut App) {
    let shows = app.db.active_doc().is_some() || app.db.pane.choosing;
    let error = app.db.explorer_error.clone().filter(|_| !shows);
    let was = app.db.pane.down.is_some();
    match error {
        Some(error) => {
            let since = app
                .db
                .pane
                .down
                .as_ref()
                .map_or_else(std::time::Instant::now, |down| down.since);
            app.db.pane.down = Some(Down { error, since });
        }
        None if was && app.db.exploring && !shows => return,
        None => {
            app.db.pane.down = None;
            app.db.pane.details = false;
        }
    }
    if was != app.db.pane.down.is_some() {
        resize_all(app);
    }
}

/// Row numbers select rows only while the pane shows the documents.
fn mark_selecting(app: &mut App) {
    let on = shown(app);
    for doc in &mut app.db.docs {
        doc.selecting = on;
        if !on && app.db_beside.is_none() {
            doc.grid.selected.clear();
            doc.grid.anchor = None;
        }
    }
}

/// Whether a message is something the person did inside the pane, which gives it the keyboard.
pub(super) fn takes_keys(message: &DbMsg) -> bool {
    !matches!(
        message,
        DbMsg::Finished(_)
            | DbMsg::Exported(..)
            | DbMsg::FilePicked(_)
            | DbMsg::Demo(_)
            | DbMsg::Load
            | DbMsg::ContextAt(..)
            | DbMsg::EditorScrolled(_)
            | DbMsg::AskSession(_)
            | DbMsg::AskNew(_)
            | DbMsg::Agent(_)
            | DbMsg::Grid(
                GridMsg::Hover(_)
                    | GridMsg::Unhover(_)
                    | GridMsg::Scrolled(..)
                    | GridMsg::PointerMoved(_)
                    | GridMsg::PointerReleased
            )
            | DbMsg::Beside(
                BesideMsg::Open
                    | BesideMsg::Close
                    | BesideMsg::PutInto(_)
                    | BesideMsg::Page
                    | BesideMsg::DragStart
                    | BesideMsg::Drag(_)
                    | BesideMsg::DragEnd
                    | BesideMsg::DragReset
            )
    )
}

/// Closes the pane; what it showed stays open for the Databases page.
fn close_now(app: &mut App) -> Task<Msg> {
    app.db_beside = None;
    app.db.pane = PaneUi::default();
    app.db.menu = None;
    app.db.context = None;
    mark_selecting(app);
    remember(app);
    resize_all(app);
    Task::none()
}

/// Drops every pending change, then closes the pane: what the person agreed to.
pub(super) fn close_discarding(app: &mut App) -> Task<Msg> {
    for doc in &mut app.db.docs {
        doc.grid.editing = None;
        if let Some(edits) = doc.edits.as_mut() {
            edits.discard();
            super::grid_update::changed(doc);
            doc.arrange();
        }
    }
    close_now(app)
}

fn discard(app: &mut App, id: u64) {
    if let Some(doc) = app.db.doc_mut(id) {
        doc.grid.editing = None;
        if let Some(edits) = doc.edits.as_mut() {
            edits.discard();
            super::grid_update::changed(doc);
            doc.arrange();
        }
    }
}

/// Shows `to` after the person agreed to lose the changes of document `id`.
pub(super) fn switch_discarding(app: &mut App, id: u64, to: PaneTarget) -> Task<Msg> {
    discard(app, id);
    show_now(app, to)
}

fn show(app: &mut App, to: PaneTarget) -> Task<Msg> {
    app.db.menu = None;
    super::messages::leave_cell(app);
    let shown = app.db.active_doc().map(|doc| (doc.id, doc.unsaved()));
    if let Some((doc, unsaved)) = shown {
        if to == PaneTarget::Doc(doc) {
            return Task::none();
        }
        if unsaved > 0 {
            app.db.confirm = Some(Confirm::PaneSwitch { doc, to });
            return Task::none();
        }
    }
    show_now(app, to)
}

fn show_now(app: &mut App, to: PaneTarget) -> Task<Msg> {
    let message = match to {
        PaneTarget::Table(table) => DbMsg::OpenTable(table, false),
        PaneTarget::Doc(id) => DbMsg::Activate(id),
        PaneTarget::Query => DbMsg::QueryTable,
        PaneTarget::NewQuery => DbMsg::NewQuery,
    };
    super::messages::apply(app, message)
}

/// The Query button: back to the last table from a query, else the newest open query, else a new one on the table.
fn query(app: &mut App) -> Task<Msg> {
    let on_query = app
        .db
        .active_doc()
        .is_some_and(|doc| matches!(doc.kind, DocKind::Query { .. }));
    let other = app
        .db
        .docs
        .iter()
        .rev()
        .find(|doc| matches!(doc.kind, DocKind::Query { .. }) != on_query)
        .map(|doc| doc.id);
    match (on_query, other) {
        (_, Some(id)) => show(app, PaneTarget::Doc(id)),
        (true, None) => Task::none(),
        (false, None) => show(app, PaneTarget::Query),
    }
}

fn refresh(app: &mut App) -> Task<Msg> {
    let message = match app.db.active_doc().map(|doc| &doc.kind) {
        Some(DocKind::Table { .. }) => DbMsg::Grid(GridMsg::Reload),
        Some(DocKind::Query { .. }) => DbMsg::Run,
        None => DbMsg::RefreshTables,
    };
    super::messages::apply(app, message)
}

fn resize(app: &mut App, change: impl FnOnce(&mut Beside)) {
    if let Some(pane) = app.db_beside.as_mut() {
        change(pane);
    }
}

fn dragged(app: &mut App, delta: f32) {
    let Some(from) = app.db.pane.drag else {
        return;
    };
    let wanted = if app.db_pane_left() {
        from + delta
    } else {
        from - delta
    };
    resize(app, |pane| {
        pane.width = wanted.clamp(DB_PANE_MIN, DB_PANE_MAX)
    });
    if app.columns().shared {
        // One column, one width: the panel behind it follows.
        app.settings.sessions.panel_width = wanted.clamp(PANEL_MIN, PANEL_MAX).round();
    }
    // What the window cannot give is not kept as a wish, so the next move starts where the edge is.
    let shown = app.db_pane_width().round();
    if !app.db_pane_fills() {
        resize(app, |pane| {
            pane.width = shown.clamp(DB_PANE_MIN, DB_PANE_MAX)
        });
    }
}

/// Applies one action on the pane.
pub(super) fn update(app: &mut App, message: BesideMsg) -> Task<Msg> {
    match message {
        BesideMsg::Open => return open(app, true),
        BesideMsg::Close => {
            app.db.menu = None;
            app.db.hold_cells();
            if app.db.pending_changes() > 0 {
                app.db.confirm = Some(Confirm::ClosePane);
                return Task::none();
            }
            return close_now(app);
        }
        BesideMsg::Large => {
            app.db.menu = None;
            resize(app, |pane| pane.large = !pane.large);
            resize_all(app);
        }
        BesideMsg::Side(left) => {
            app.db.menu = None;
            resize(app, |pane| pane.left = left);
            remember(app);
            resize_all(app);
        }
        BesideMsg::DragStart => app.db.pane.drag = Some(app.db_pane_width()),
        BesideMsg::Drag(delta) => dragged(app, delta),
        BesideMsg::DragEnd => {
            if app.db.pane.drag.take().is_some() {
                remember(app);
                crate::app::prefs::save_now(app);
                resize_all(app);
            }
        }
        BesideMsg::DragReset => {
            app.db.pane.drag = None;
            resize(app, |pane| pane.width = DB_PANE_DEFAULT);
            remember(app);
            resize_all(app);
        }
        BesideMsg::Focus => {}
        BesideMsg::Details => {
            app.db.pane.details = !app.db.pane.details;
            if let Some(down) = app.db.pane.down.as_mut() {
                down.since = std::time::Instant::now();
            }
            resize_all(app);
        }
        BesideMsg::Front(database) => {
            app.db.pane.behind = !database;
            if database {
                app.db.pane.dot = false;
            }
            resize_all(app);
            return connect(app);
        }
        BesideMsg::Connection(id) => {
            app.db.pane.choosing = false;
            if id != app.db.selected && app.db.connections.iter().any(|c| c["id"] == id.as_str()) {
                return super::messages::switch(app, id);
            }
        }
        BesideMsg::Pick(message) => return super::pick::update(app, message),
        BesideMsg::Show(to) => return show(app, to),
        BesideMsg::Query => return query(app),
        BesideMsg::Refresh => return refresh(app),
        BesideMsg::Put => return super::beside_rows::put(app),
        BesideMsg::PutInto(index) => return super::beside_rows::put_into(app, index),
        BesideMsg::Page => {
            app.db.menu = None;
            return crate::app::update(app, Msg::SetLayout(Layout::Databases));
        }
    }
    Task::none()
}

/// Each tick: reads the connections of a pane restored at start, and looks whether an agent worked since the rows
/// were read.
pub(crate) fn tick(app: &mut App) -> Task<Msg> {
    if app.db_beside.is_none() {
        return Task::none();
    }
    mark_selecting(app);
    super::beside_watch::look(app);
    if shown(app) && !app.db.loaded && app.db.load_error.is_none() && app.db.request == 0 {
        return super::run::load(app);
    }
    Task::none()
}

/// What of the pane the window's picture depends on, for the check that decides a repaint.
pub(crate) fn print(app: &App) -> impl std::fmt::Debug + '_ {
    let doc = app.db.active_doc();
    (
        shown(app),
        app.db.pane.stale.as_deref(),
        app.db.pane.choosing,
        doc.map(|doc| (doc.id, doc.running, doc.saving, doc.note.as_deref())),
        doc.and_then(|doc| doc.result.as_deref())
            .map(|rows| rows.rows.len()),
        app.db.tables.len(),
        super::pick::print(&app.db),
    )
}
