//! Pane tabs: several sessions sharing one place in the grid, one of them in front. Closing a tab
//! ends its session; a closed agent session can be opened again, never beside itself.

use super::panes::{remove_pane, resize_all};
use super::{change_settings, position, App, Msg};
use crate::care::{Kept, TabBox};
use crate::pane::Pane;
use dawsha_agents::scan::{resume_args, Agent};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use std::time::{Duration, Instant};

/// The tab row's height.
pub const BAR: f32 = 30.0;
/// How long "Closed … Reopen" stays.
const OFFER: Duration = Duration::from_secs(8);
/// Spawn requests of this module, kept apart from the other askers' numbers.
const REQUESTS: u64 = 1 << 62;

/// Where a session started by this module belongs.
#[derive(Debug, Clone, Default)]
pub struct Join {
    /// The pane it becomes a tab of; None opens its own pane.
    group: Option<SessionId>,
    /// The grid place a reopened pane takes back.
    place: Option<usize>,
    /// The agent session being resumed.
    resumed: Option<String>,
}

/// A session just closed that can be opened again.
#[derive(Debug, Clone)]
pub struct Offer {
    pub closed: Kept,
    folder: String,
    join: Join,
    until: Instant,
}

#[derive(Debug, Default)]
pub struct TabsState {
    /// The pane with several tabs waiting for the close question.
    pub closing: Option<SessionId>,
    pub offer: Option<Offer>,
    requests: u64,
    /// Asked for and not yet answered.
    asked: Vec<(u64, Join)>,
    /// Answered, waiting for the session's first screen.
    arriving: Vec<(SessionId, Join)>,
}

#[derive(Debug, Clone)]
pub enum TabsMsg {
    /// A new tab of this launcher in the session's pane.
    New(u64, usize),
    /// Bring this tab to the front.
    Show(u64),
    /// Close the whole pane of this session, asking when it has several tabs.
    AskClosePane(u64),
    KeepPane,
    ClosePane,
    /// The next tab of the focused pane, or the one before.
    Cycle(bool),
    Reopen,
    DismissOffer,
    /// Open a closed session, by agent and session id.
    Resume(String, String),
    /// Move the session's pane to this place in the grid.
    MoveTo(u64, usize),
    /// Move the focused pane one place back or forward, or to an end.
    Move(Place),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Back,
    Forward,
    First,
    Last,
}

/// The pane a session is a tab of.
pub fn group_of(pane: &Pane) -> SessionId {
    pane.group.unwrap_or(pane.snapshot.session)
}

/// The indices of the tabs in `group`, in tab order.
pub fn members(app: &App, group: SessionId) -> Vec<usize> {
    (0..app.panes.len())
        .filter(|&i| group_of(&app.panes[i]) == group)
        .collect()
}

/// The front tab of every pane, in grid order.
pub fn fronts(app: &App) -> Vec<usize> {
    (0..app.panes.len())
        .filter(|&i| !app.panes[i].behind)
        .collect()
}

/// The pane's number in the grid, from one.
pub fn number(app: &App, i: usize) -> usize {
    let group = app.panes.get(i).map(group_of);
    fronts(app)
        .iter()
        .position(|&at| Some(group_of(&app.panes[at])) == group)
        .map_or(i + 1, |at| at + 1)
}

/// The height the tab row takes over pane `i`'s terminal.
pub fn bar_height(app: &App, i: usize) -> f32 {
    let several = app
        .panes
        .get(i)
        .is_some_and(|pane| members(app, group_of(pane)).len() > 1);
    if several {
        BAR
    } else {
        0.0
    }
}

fn front(app: &mut App, i: usize) {
    let group = group_of(&app.panes[i]);
    for at in members(app, group) {
        app.panes[at].behind = at != i;
    }
}

/// Keeps every pane with one tab in front: the focused one, else one that is not snoozed.
pub(super) fn settle(app: &mut App) {
    let mut changed = false;
    if app.panes.get(app.focused).is_some_and(|pane| pane.behind) {
        front(app, app.focused);
        changed = true;
    }
    for i in 0..app.panes.len() {
        let group = group_of(&app.panes[i]);
        let tabs = members(app, group);
        if tabs[0] != i {
            continue;
        }
        let fronted: Vec<usize> = tabs
            .iter()
            .copied()
            .filter(|&t| !app.panes[t].behind)
            .collect();
        let awake = tabs.iter().copied().find(|&t| app.awake(t));
        let wanted = match (fronted.as_slice(), awake) {
            ([one], Some(other)) if !app.awake(*one) => other,
            ([one], _) => *one,
            ([first, ..], _) => *first,
            ([], other) => other.unwrap_or(i),
        };
        if fronted != [wanted] {
            front(app, wanted);
            changed = true;
        }
    }
    if changed {
        resize_all(app);
    }
}

fn key(pane: &Pane) -> Option<String> {
    let started = pane.launch.as_ref()?.started_at;
    Some(super::files::scm::baseline_key(
        pane.snapshot.session,
        started,
    ))
}

/// Writes the grid order and each pane's tabs, for the next window on these sessions.
pub(super) fn save(app: &mut App) {
    let mut boxes: Vec<TabBox> = Vec::new();
    for i in 0..app.panes.len() {
        let tabs = members(app, group_of(&app.panes[i]));
        if tabs[0] != i {
            continue;
        }
        let keys: Vec<String> = tabs.iter().filter_map(|&t| key(&app.panes[t])).collect();
        let front = tabs.iter().position(|&t| !app.panes[t].behind);
        if !keys.is_empty() {
            boxes.push(TabBox {
                tabs: keys,
                front: front.unwrap_or(0),
            });
        }
    }
    if boxes != app.settings.care.boxes() {
        change_settings(app, |s| s.care.set_boxes(&boxes));
    }
}

fn saved_place(boxes: &[TabBox], pane: &Pane) -> Option<(usize, usize)> {
    let key = key(pane)?;
    boxes.iter().enumerate().find_map(|(at, saved)| {
        let tab = saved.tabs.iter().position(|k| *k == key)?;
        Some((at, tab))
    })
}

/// Sorts the panes by `rank`, keeping the focus on its session.
fn sort_panes<K: Ord>(app: &mut App, rank: impl Fn(&Pane) -> K) {
    let focused = app.panes.get(app.focused).map(|p| p.snapshot.session);
    app.panes.sort_by_key(rank);
    if let Some(i) = focused.and_then(|session| position(app, session)) {
        app.focused = i;
    }
}

/// Puts a session whose start is now known back where it was saved.
pub(super) fn restore(app: &mut App, i: usize) {
    let boxes = app.settings.care.boxes();
    let Some(pane) = app.panes.get(i) else { return };
    let Some((at, tab)) = saved_place(&boxes, pane) else {
        return;
    };
    let session = pane.snapshot.session;
    let sibling = app.panes.iter().position(|p| {
        p.snapshot.session != session && saved_place(&boxes, p).is_some_and(|(b, _)| b == at)
    });
    if let Some(sibling) = sibling {
        let group = group_of(&app.panes[sibling]);
        app.panes[i].group = Some(group);
        if tab == boxes[at].front {
            front(app, i);
        } else {
            app.panes[i].behind = true;
            if app.focused == i {
                app.focused = members(app, group)
                    .into_iter()
                    .find(|&t| !app.panes[t].behind)
                    .unwrap_or(sibling);
            }
        }
    }
    sort_panes(app, |pane| {
        saved_place(&boxes, pane).unwrap_or((usize::MAX, 0))
    });
}

fn folder_of(app: &App, i: usize) -> String {
    let pane = &app.panes[i];
    pane.launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .or_else(|| pane.folder.clone())
        .unwrap_or_default()
}

fn ask_session(app: &mut App, launcher: usize, extra: Vec<String>, folder: String, join: Join) {
    app.tabs.requests += 1;
    let request = REQUESTS + app.tabs.requests;
    app.tabs.asked.push((request, join));
    super::launch::spawn_request(app, launcher, extra, folder, Some(request));
}

/// The supervisor said which session answered a request.
pub(super) fn spawned(app: &mut App, request: u64, session: Option<SessionId>) {
    let Some(at) = app.tabs.asked.iter().position(|(r, _)| *r == request) else {
        return;
    };
    let (_, join) = app.tabs.asked.remove(at);
    let Some(session) = session else { return };
    app.tabs.arriving.push((session, join));
    appeared(app, session);
}

/// Joins a session that was asked for here once it has a pane.
pub(super) fn appeared(app: &mut App, session: SessionId) {
    let Some(at) = app.tabs.arriving.iter().position(|(s, _)| *s == session) else {
        return;
    };
    if position(app, session).is_none() {
        return;
    }
    let (_, join) = app.tabs.arriving.remove(at);
    let Some(i) = position(app, session) else {
        return;
    };
    if join.resumed.is_some() {
        app.panes[i].agent_session = join.resumed.clone();
    }
    let group = join.group.filter(|&group| !members(app, group).is_empty());
    match (group, join.place) {
        (Some(group), _) => {
            let mut pane = app.panes.remove(i);
            pane.group = Some(group);
            let after = members(app, group).last().map_or(0, |&last| last + 1);
            app.panes.insert(after, pane);
            app.focused = after;
            front(app, after);
        }
        (None, Some(place)) => move_pane(app, session, place),
        (None, None) => {}
    }
    crate::pane::name_panes(&mut app.panes);
    resize_all(app);
    save(app);
}

/// Moves the pane holding `session`, tabs and all, to `place` in the grid.
pub(super) fn move_pane(app: &mut App, session: SessionId, place: usize) {
    let Some(i) = position(app, session) else {
        return;
    };
    let moved = group_of(&app.panes[i]);
    let mut order: Vec<SessionId> = Vec::new();
    for pane in &app.panes {
        let group = group_of(pane);
        if !order.contains(&group) {
            order.push(group);
        }
    }
    let Some(from) = order.iter().position(|&g| g == moved) else {
        return;
    };
    let to = place.min(order.len() - 1);
    if from != to {
        let group = order.remove(from);
        order.insert(to, group);
        sort_panes(app, |pane| order.iter().position(|&g| g == group_of(pane)));
    }
    app.focused = position(app, session).unwrap_or(app.focused);
    resize_all(app);
    save(app);
}

/// Moves tab `session` to the place of tab `target` in the same pane.
pub(super) fn move_tab(app: &mut App, session: SessionId, target: SessionId) {
    let (Some(from), Some(to)) = (position(app, session), position(app, target)) else {
        return;
    };
    if from == to || group_of(&app.panes[from]) != group_of(&app.panes[to]) {
        return;
    }
    let focused = app.panes.get(app.focused).map(|p| p.snapshot.session);
    let pane = app.panes.remove(from);
    app.panes.insert(to, pane);
    if let Some(i) = focused.and_then(|s| position(app, s)) {
        app.focused = i;
    }
    save(app);
}

/// Before pane `i` is removed: keeps a closed agent session and remembers where it was.
pub(super) fn closing(app: &mut App, i: usize, offer: bool) {
    let Some(pane) = app.panes.get(i) else { return };
    let (Some(agent), Some(id)) = (pane.kind.agent(), pane.agent_session.clone()) else {
        return;
    };
    let project = super::sidebar::sessions(app)
        .into_iter()
        .find(|s| s.pane == i)
        .map(|s| s.project)
        .unwrap_or_default();
    let closed = Kept {
        agent: agent.to_string(),
        session: id.clone(),
        project,
        title: pane.name.clone(),
        closed_at: super::care::now_millis(),
    };
    let group = group_of(pane);
    let alone = members(app, group).len() < 2;
    let join = Join {
        group: (!alone).then_some(group),
        place: alone.then(|| number(app, i) - 1),
        resumed: Some(id),
    };
    let folder = folder_of(app, i);
    change_settings(app, |s| s.care.close(&closed));
    if offer {
        app.tabs.offer = Some(Offer {
            closed,
            folder,
            join,
            until: Instant::now() + OFFER,
        });
    }
}

/// After pane `i` of `group` was removed: the tab beside it comes to the front.
pub(super) fn removed(app: &mut App, i: usize, group: SessionId, was_focused: bool) {
    let left = members(app, group);
    let beside = left
        .iter()
        .copied()
        .find(|&t| t >= i)
        .or(left.last().copied());
    if let Some(next) = beside {
        if left.iter().all(|&t| app.panes[t].behind) {
            front(app, next);
            if was_focused {
                app.focused = next;
            }
        }
    }
}

fn agent_of(name: &str) -> Option<(Agent, usize)> {
    match name {
        "claude" => Some((Agent::Claude, 1)),
        "codex" => Some((Agent::Codex, 2)),
        "agy" => Some((Agent::Agy, 3)),
        _ => None,
    }
}

/// Opens a closed session, or goes to it when it is open already.
fn resume(app: &mut App, closed: &Kept, folder: &str, join: Join) -> Option<usize> {
    let open = app
        .panes
        .iter()
        .position(|p| !p.ended() && p.agent_session.as_deref() == Some(closed.session.as_str()));
    if open.is_some() {
        return open;
    }
    let pending = app
        .tabs
        .asked
        .iter()
        .map(|(_, j)| j)
        .chain(app.tabs.arriving.iter().map(|(_, j)| j))
        .any(|j| j.resumed.as_deref() == Some(closed.session.as_str()));
    let (agent, launcher) = agent_of(&closed.agent)?;
    if pending {
        return None;
    }
    match super::resume::checked_folder(folder) {
        Ok(folder) => {
            let extra = resume_args(agent, &closed.session);
            ask_session(app, launcher, extra, folder, join);
        }
        Err(error) => app.status = error,
    }
    None
}

/// The closed sessions of known projects that are not open, newest first.
pub fn closed_sessions(app: &App) -> Vec<Kept> {
    let projects = super::sidebar::projects(app);
    app.settings
        .care
        .kept_list()
        .into_iter()
        .filter(|k| projects.iter().any(|p| p.id == k.project))
        .filter(|k| {
            !app.panes
                .iter()
                .any(|p| p.agent_session.as_deref() == Some(k.session.as_str()))
        })
        .collect()
}

fn close_pane(app: &mut App, group: SessionId) {
    let sessions: Vec<SessionId> = members(app, group)
        .into_iter()
        .map(|i| app.panes[i].snapshot.session)
        .collect();
    for session in sessions {
        if let Some(i) = position(app, session) {
            if !app.panes[i].ended() {
                app.send(Message::Kill { session });
            }
            remove_pane(app, i);
        }
    }
    save(app);
}

pub(super) fn tick(app: &mut App, now: Instant) {
    if app.tabs.offer.as_ref().is_some_and(|o| now >= o.until) {
        app.tabs.offer = None;
    }
}

pub(super) fn update(app: &mut App, message: TabsMsg) -> iced::Task<Msg> {
    match message {
        TabsMsg::New(session, launcher) => {
            app.sidebar.menu = None;
            if let Some(i) = position(app, SessionId(session)) {
                let join = Join {
                    group: Some(group_of(&app.panes[i])),
                    ..Join::default()
                };
                let folder = folder_of(app, i);
                ask_session(app, launcher, Vec::new(), folder, join);
            }
        }
        TabsMsg::Show(session) => {
            if let Some(i) = position(app, SessionId(session)) {
                let task = super::update(app, Msg::Focus(i));
                settle(app);
                save(app);
                return task;
            }
        }
        TabsMsg::AskClosePane(session) => {
            let Some(i) = position(app, SessionId(session)) else {
                return iced::Task::none();
            };
            let group = group_of(&app.panes[i]);
            let tabs = members(app, group);
            if tabs.len() < 2 {
                return super::update(app, Msg::AskClose(i));
            }
            let running = tabs.iter().any(|&t| !app.panes[t].ended());
            if running && app.settings.confirm_close {
                app.tabs.closing = Some(group);
            } else {
                close_pane(app, group);
            }
        }
        TabsMsg::KeepPane => app.tabs.closing = None,
        TabsMsg::ClosePane => {
            if let Some(group) = app.tabs.closing.take() {
                close_pane(app, group);
            }
        }
        TabsMsg::Cycle(forward) => {
            let Some(pane) = app.panes.get(app.focused) else {
                return iced::Task::none();
            };
            let tabs = members(app, group_of(pane));
            let at = tabs.iter().position(|&t| t == app.focused);
            if let Some(at) = at.filter(|_| tabs.len() > 1) {
                let step = if forward { 1 } else { tabs.len() - 1 };
                let next = app.panes[tabs[(at + step) % tabs.len()]].snapshot.session;
                return update(app, TabsMsg::Show(next.0));
            }
        }
        TabsMsg::Reopen => {
            if let Some(offer) = app.tabs.offer.take() {
                let open = resume(app, &offer.closed, &offer.folder, offer.join);
                if let Some(i) = open {
                    return super::update(app, Msg::Focus(i));
                }
            }
        }
        TabsMsg::DismissOffer => app.tabs.offer = None,
        TabsMsg::Resume(agent, id) => {
            let kept = app
                .settings
                .care
                .kept_list()
                .into_iter()
                .find(|k| k.agent == agent && k.session == id);
            let folder = kept
                .as_ref()
                .and_then(|k| super::sidebar_actions::find(app, &k.project).map(|p| p.folder));
            if let (Some(kept), Some(folder)) = (kept, folder) {
                let join = Join {
                    resumed: Some(id),
                    ..Join::default()
                };
                let shown = super::update(app, Msg::SetLayout(super::Layout::Grid));
                let open = resume(app, &kept, &folder, join);
                if let Some(i) = open {
                    return iced::Task::batch([shown, super::update(app, Msg::Focus(i))]);
                }
                return shown;
            }
        }
        TabsMsg::MoveTo(session, place) => {
            app.sidebar.menu = None;
            move_pane(app, SessionId(session), place);
        }
        TabsMsg::Move(place) => {
            let Some(pane) = app.panes.get(app.focused) else {
                return iced::Task::none();
            };
            let session = pane.snapshot.session;
            let at = number(app, app.focused) - 1;
            let last = fronts(app).len().saturating_sub(1);
            let to = match place {
                Place::Back => at.saturating_sub(1),
                Place::Forward => (at + 1).min(last),
                Place::First => 0,
                Place::Last => last,
            };
            move_pane(app, session, to);
        }
    }
    iced::Task::none()
}
