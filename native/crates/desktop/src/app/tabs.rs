//! Pane tabs: several sessions sharing one place in the grid, one of them in front. Closing a tab
//! ends its session; a closed agent session can be opened again, never beside itself.

use super::panes::{remove_pane, resize_all};
use super::{change_settings, position, App, Msg};
use crate::app::pane_menu::{PaneMenu, Sub};
use crate::app::sidebar::Menu;
use crate::care::Kept;
use crate::pane::Pane;
use crate::worktree_setup::Account;
use dawsha_agents::scan::{resume_args, Agent};
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use std::time::{Duration, Instant};

/// The tab row's height.
pub const BAR: f32 = 30.0;
/// How long "Closed … Reopen" stays.
const OFFER: Duration = Duration::from_secs(8);
/// Spawn requests of this module: scheduled starts count up from `1 << 62`, so these begin far above.
const REQUESTS: u64 = (1 << 62) + (1 << 61);

/// Where a session started by this module belongs.
#[derive(Debug, Clone, Default)]
pub struct Join {
    /// The pane it becomes a tab of; None opens its own pane.
    group: Option<SessionId>,
    /// The grid place a reopened pane takes back.
    place: Option<usize>,
    /// The agent session being resumed.
    resumed: Option<String>,
    /// The closed or saved pane it was part of, and its place among that pane's tabs.
    batch: Option<(u64, usize)>,
    /// It was the tab in front of a saved pane.
    front: bool,
    /// An agent started for a chat.
    member: Option<super::chat_switch::Joining>,
}

/// The sessions just closed that can be opened again, in tab order.
#[derive(Debug, Clone)]
pub struct Offer {
    /// What the notice calls them.
    pub name: String,
    closed: Vec<(Kept, String)>,
    /// The pane a single tab goes back to; None brings back a pane of its own.
    group: Option<SessionId>,
    place: usize,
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
    /// The reopened tabs already on screen, by batch and place.
    reopened: Vec<(u64, usize, SessionId)>,
    /// The tab that stays in front of each saved pane, by batch.
    fronted: Vec<(u64, SessionId)>,
}

#[derive(Debug, Clone)]
pub enum TabsMsg {
    /// A new tab of this launcher in the session's pane.
    New(u64, usize),
    /// Open the pane menu's agent choice under this point.
    Picker(u64, f32, f32),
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

/// The tabs of `group` that show: a chat's other agents do not.
pub fn listed(app: &App, group: SessionId) -> Vec<usize> {
    members(app, group)
        .into_iter()
        .filter(|&i| !app.panes[i].aside)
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
        .is_some_and(|pane| listed(app, group_of(pane)).len() > 1);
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

/// Sorts the panes by `rank`, keeping the focus on its session.
fn sort_panes<K: Ord>(app: &mut App, rank: impl Fn(&Pane) -> K) {
    let focused = app.panes.get(app.focused).map(|p| p.snapshot.session);
    app.panes.sort_by_key(rank);
    if let Some(i) = focused.and_then(|session| position(app, session)) {
        app.focused = i;
    }
}

fn order(app: &App) -> Vec<SessionId> {
    let mut order: Vec<SessionId> = Vec::new();
    for pane in &app.panes {
        let group = group_of(pane);
        if !order.contains(&group) {
            order.push(group);
        }
    }
    order
}

/// Puts the tabs of each pane beside each other.
pub(super) fn gather(app: &mut App) {
    let order = order(app);
    sort_panes(app, |pane| order.iter().position(|&g| g == group_of(pane)));
}

/// Makes pane `i` a tab of `group`, in front of it or behind.
pub(super) fn adopt(app: &mut App, i: usize, group: SessionId, in_front: bool) {
    let focused = app
        .panes
        .get(app.focused)
        .is_some_and(|pane| group_of(pane) == group);
    app.panes[i].group = Some(group);
    if in_front {
        front(app, i);
        if focused {
            app.focused = i;
        }
        return;
    }
    app.panes[i].behind = true;
    if app.focused == i {
        let shown = members(app, group)
            .into_iter()
            .find(|&t| !app.panes[t].behind);
        app.focused = shown.unwrap_or(i);
    }
}

/// The session in front of the pane holding pane `i`.
pub(super) fn front_of(app: &App, i: usize) -> SessionId {
    let group = group_of(&app.panes[i]);
    members(app, group)
        .into_iter()
        .find(|&t| !app.panes[t].behind)
        .map_or(app.panes[i].snapshot.session, |t| {
            app.panes[t].snapshot.session
        })
}

/// Whether the pane holding pane `i` is pinned beside a maximised one.
pub fn pinned(app: &App, i: usize) -> bool {
    app.panes.get(i).is_some_and(|pane| {
        members(app, group_of(pane))
            .into_iter()
            .any(|t| app.panes[t].mine.pinned)
    })
}

fn folder_of(app: &App, i: usize) -> String {
    let pane = &app.panes[i];
    pane.launch
        .as_ref()
        .map(|launch| launch.cwd.clone())
        .or_else(|| pane.folder.clone())
        .unwrap_or_default()
}

fn ask_session(
    app: &mut App,
    launcher: usize,
    extra: Vec<String>,
    folder: String,
    join: Join,
    account: Account,
) -> bool {
    app.tabs.requests += 1;
    let request = REQUESTS + app.tabs.requests;
    let capped = join.member.as_ref().is_some_and(|member| member.capped);
    app.tabs.asked.push((request, join));
    let request = Some(request);
    super::launch::spawn_capped(app, launcher, extra, folder, request, capped, account).is_some()
}

/// Starts a launcher as a new tab of the pane holding pane `i`, in that pane's folder.
pub(super) fn add_tab(app: &mut App, i: usize, launcher: usize) -> bool {
    let Some(pane) = app.panes.get(i) else {
        return false;
    };
    let join = Join {
        group: Some(group_of(pane)),
        ..Join::default()
    };
    let account = Account::Same(pane.account.clone());
    let folder = folder_of(app, i);
    ask_session(app, launcher, Vec::new(), folder, join, account)
}

/// Starts launcher `index` in `cwd` as a hidden agent of a chat.
pub(super) fn join_chat(
    app: &mut App,
    index: usize,
    extra: Vec<String>,
    cwd: String,
    member: super::chat_switch::Joining,
) -> bool {
    let of = member.replace.unwrap_or(member.owner);
    let account = Account::Same(super::own_account::of(app, of));
    let join = Join {
        member: Some(member),
        ..Join::default()
    };
    ask_session(app, index, extra, cwd, join, account)
}

/// The first of the batch numbers for one saved layout's panes.
pub(super) fn batch(app: &mut App) -> u64 {
    app.tabs.requests += 1;
    app.tabs.requests << 16
}

/// Starts a session as a tab of a saved pane: `tab` is that pane's batch, the tab's place and whether it is in front.
pub(super) fn start_tab(
    app: &mut App,
    launcher: usize,
    extra: Vec<String>,
    folder: String,
    tab: (u64, usize, bool),
) {
    let (batch, order, front) = tab;
    let join = Join {
        batch: Some((batch, order)),
        front,
        ..Join::default()
    };
    ask_session(app, launcher, extra, folder, join, Account::Kept);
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
    if let Some(member) = &join.member {
        return super::chat_switch::arrived(app, session, member);
    }
    if join.resumed.is_some() {
        app.panes[i].agent_session = join.resumed.clone();
    }
    let group = join.group.filter(|&group| !members(app, group).is_empty());
    if let Some((batch, order)) = join.batch {
        rejoin(app, session, batch, order, join.place);
        if join.front {
            app.tabs.fronted.push((batch, session));
        }
        let kept = app.tabs.fronted.iter().find(|(b, _)| *b == batch);
        if let Some(i) = kept.and_then(|&(_, s)| position(app, s)) {
            front(app, i);
            app.focused = i;
        }
    } else if let Some(group) = group {
        let mut pane = app.panes.remove(i);
        pane.group = Some(group);
        let after = members(app, group).last().map_or(0, |&last| last + 1);
        app.panes.insert(after, pane);
        app.focused = after;
        front(app, after);
    } else if let Some(place) = join.place {
        move_pane(app, session, place);
    }
    crate::pane::name_panes(&mut app.panes);
    resize_all(app);
}

/// A tab of a closed pane came back: beside those already there, in their old order.
fn rejoin(app: &mut App, session: SessionId, batch: u64, order: usize, place: Option<usize>) {
    let there: Vec<(usize, SessionId)> = app
        .tabs
        .reopened
        .iter()
        .filter(|(b, _, s)| *b == batch && position(app, *s).is_some())
        .map(|&(_, o, s)| (o, s))
        .collect();
    app.tabs.reopened.push((batch, order, session));
    let Some(group) = there
        .first()
        .and_then(|&(_, s)| position(app, s))
        .map(|i| group_of(&app.panes[i]))
    else {
        if let Some(place) = place {
            move_pane(app, session, place);
        }
        return;
    };
    let Some(i) = position(app, session) else {
        return;
    };
    let mut pane = app.panes.remove(i);
    pane.group = Some(group);
    let later = there.iter().filter(|(o, _)| *o > order).min();
    let at = later
        .and_then(|&(_, s)| position(app, s))
        .unwrap_or_else(|| members(app, group).last().map_or(0, |&last| last + 1));
    app.panes.insert(at, pane);
    app.focused = at;
    front(app, at);
}

/// Moves the pane holding `session`, tabs and all, to `place` in the grid.
pub(super) fn move_pane(app: &mut App, session: SessionId, place: usize) {
    let Some(i) = position(app, session) else {
        return;
    };
    let moved = group_of(&app.panes[i]);
    let starred: Vec<SessionId> = app
        .panes
        .iter()
        .filter(|pane| pane.mine.starred)
        .map(group_of)
        .collect();
    let mut order = order(app);
    // Starred panes come first, as released; a move stays among its own kind.
    order.sort_by_key(|group| !starred.contains(group));
    let Some(from) = order.iter().position(|&g| g == moved) else {
        return;
    };
    let count = order.iter().filter(|g| starred.contains(g)).count();
    let to = if starred.contains(&moved) {
        place.min(count - 1)
    } else {
        place.clamp(count, order.len() - 1)
    };
    let group = order.remove(from);
    order.insert(to, group);
    sort_panes(app, |pane| order.iter().position(|&g| g == group_of(pane)));
    app.focused = position(app, session).unwrap_or(app.focused);
    resize_all(app);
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
}

/// The closed-session record of pane `i` and the folder to reopen it in; shells have nothing to resume.
fn kept_of(app: &App, i: usize) -> Option<(Kept, String)> {
    let pane = app.panes.get(i)?;
    let (agent, id) = (pane.kind.agent()?, pane.agent_session.clone()?);
    let session = super::sidebar::sessions(app)
        .into_iter()
        .find(|s| s.pane == i);
    let title = session
        .as_ref()
        .map_or_else(|| pane.name.clone(), |s| s.title.clone());
    let kept = Kept {
        agent: agent.to_string(),
        session: id,
        project: session.map(|s| s.project).unwrap_or_default(),
        title,
        closed_at: super::care::now_millis(),
    };
    Some((kept, folder_of(app, i)))
}

/// Before pane `i` is removed: keeps a closed agent session and offers it back.
pub(super) fn closing(app: &mut App, i: usize, offer: bool) {
    let Some((closed, folder)) = kept_of(app, i) else {
        return;
    };
    change_settings(app, |s| s.care.close(&closed));
    if offer {
        let group = group_of(&app.panes[i]);
        let alone = members(app, group).len() < 2;
        app.tabs.offer = Some(Offer {
            name: closed.title.clone(),
            closed: vec![(closed, folder)],
            group: (!alone).then_some(group),
            place: number(app, i) - 1,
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
    if pending || super::restore::coming(app, &closed.session) {
        return None;
    }
    match super::resume::checked_folder(folder) {
        Ok(folder) => {
            let extra = resume_args(agent, &closed.session);
            ask_session(app, launcher, extra, folder, join, Account::Kept);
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
    let tabs = members(app, group);
    let front = tabs.iter().copied().find(|&t| !app.panes[t].behind);
    let closed: Vec<(Kept, String)> = tabs.iter().filter_map(|&t| kept_of(app, t)).collect();
    let name = front.map(|t| app.panes[t].name.clone());
    let place = front.map_or(0, |t| number(app, t) - 1);
    let sessions: Vec<SessionId> = tabs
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
    if let (Some(name), false) = (name, closed.is_empty()) {
        app.tabs.offer = Some(Offer {
            name,
            closed,
            group: None,
            place,
            until: Instant::now() + OFFER,
        });
    }
}

/// Opens the closed sessions again in their old order, in one pane.
fn reopen(app: &mut App, offer: Offer) -> iced::Task<Msg> {
    app.tabs.requests += 1;
    let batch = app.tabs.requests;
    let mut open = None;
    for (order, (closed, folder)) in offer.closed.iter().enumerate() {
        let join = Join {
            group: offer.group,
            place: offer.group.is_none().then_some(offer.place),
            resumed: Some(closed.session.clone()),
            batch: offer.group.is_none().then_some((batch, order)),
            front: false,
            member: None,
        };
        open = resume(app, closed, folder, join).or(open);
    }
    open.map_or_else(iced::Task::none, |i| super::update(app, Msg::Focus(i)))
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
                add_tab(app, i, launcher);
            }
        }
        TabsMsg::Picker(session, right, top) => {
            let menu = Menu::Pane(session, right, top);
            let open = app.pane_menu.picker
                && app
                    .sidebar
                    .menu
                    .as_ref()
                    .is_some_and(|m| m.same_target(&menu));
            app.sidebar.menu = (!open).then_some(menu);
            app.pane_menu = PaneMenu {
                sub: Some(Sub::Terminal),
                picker: true,
                cursor: 0,
            };
        }
        TabsMsg::Show(session) => {
            if let Some(i) = position(app, SessionId(session)) {
                let task = super::update(app, Msg::Focus(i));
                settle(app);
                return task;
            }
        }
        TabsMsg::AskClosePane(session) => {
            let Some(i) = position(app, SessionId(session)) else {
                return iced::Task::none();
            };
            let group = group_of(&app.panes[i]);
            let tabs = members(app, group);
            let shown = listed(app, group);
            if shown.len() < 2 {
                let i = shown.first().copied().unwrap_or(i);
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
            let tabs = listed(app, group_of(pane));
            let at = tabs.iter().position(|&t| t == app.focused);
            if let Some(at) = at.filter(|_| tabs.len() > 1) {
                let step = if forward { 1 } else { tabs.len() - 1 };
                let next = app.panes[tabs[(at + step) % tabs.len()]].snapshot.session;
                return update(app, TabsMsg::Show(next.0));
            }
        }
        TabsMsg::Reopen => {
            if let Some(offer) = app.tabs.offer.take() {
                return reopen(app, offer);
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
                let shown = super::update(app, Msg::Sessions(super::sessions::SessionsMsg::Show));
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
