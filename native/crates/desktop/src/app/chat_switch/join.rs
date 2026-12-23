//! Bringing the agent for a model into the chat: started, restarted or set.

use super::*;

/// Loads a local model first, off the window's thread; None when there is nothing to load.
pub(super) fn load(app: &mut App, to: &Choice) -> Option<Task<Msg>> {
    let ready = app.chat.next.as_ref().is_some_and(|next| next.prepared);
    if to.model.maker != Maker::Local || ready {
        return None;
    }
    set_stage(app, Stage::Loading);
    app.chat.switching = true;
    app.chat.switch_request = app.chat.switch_request.saturating_add(1);
    let request = app.chat.switch_request;
    let model = to.model.clone();
    Some(crate::work::perform(
        async move { prepare_local(&model) },
        move |result| Msg::ModelLoaded(request, result),
    ))
}

/// The local model is in memory, or why not.
pub(in crate::app) fn loaded(
    app: &mut App,
    request: u64,
    result: Result<u32, String>,
) -> Task<Msg> {
    if !expected(app, request) {
        return Task::none();
    }
    app.chat.switching = false;
    match result {
        Ok(window) => {
            if let Some(next) = app.chat.next.as_mut() {
                if let Some(local) = next.to.model.local.as_mut() {
                    local.loaded = Some(window);
                }
                next.prepared = true;
                next.stage = Stage::Waiting;
            }
            advance(app)
        }
        Err(why) => {
            give_back(app, Some(why));
            Task::none()
        }
    }
}

/// The folder the chat works in, when it is still there.
pub(super) fn folder(app: &App, session: SessionId) -> Result<String, String> {
    let pane = pane_at(app, session);
    let cwd = pane
        .and_then(|p| p.launch.as_ref().map(|launch| launch.cwd.clone()))
        .or_else(|| pane.and_then(|p| p.folder.clone()))
        .ok_or_else(|| "The chat's folder is not known yet.".to_string())?;
    crate::app::resume::checked_folder(&cwd)
        .map_err(|_| format!("The folder {cwd} is not there any more."))
}

/// Starts the program for `to` as a hidden tab of the chat; false when the message went back.
pub(super) fn spawn(
    app: &mut App,
    to: &Choice,
    extra: Vec<String>,
    cwd: String,
    joining: Joining,
) -> bool {
    let kind = kind_of(to.model.maker);
    let launcher = crate::app::LAUNCHERS.iter().position(|(k, ..)| *k == kind);
    let name = kind.label();
    if !crate::app::start_chat::installed(app, kind) {
        give_back(app, Some(format!("{name} is not installed.")));
        return false;
    }
    set_stage(app, starting_stage(None));
    if launcher.is_some_and(|index| crate::app::tabs::join_chat(app, index, extra, cwd, joining)) {
        return true;
    }
    let why = if app.status.is_empty() {
        format!("{name} could not be started.")
    } else {
        std::mem::take(&mut app.status)
    };
    give_back(app, Some(why));
    false
}

pub(super) fn join(app: &mut App, to: Choice, owner: SessionId) {
    let cwd = match folder(app, owner) {
        Ok(cwd) => cwd,
        Err(why) => return give_back(app, Some(why)),
    };
    let extra = start_args(&to.model, to.effort.as_deref(), None);
    let joining = Joining {
        owner,
        replace: None,
    };
    spawn(app, &to, extra, cwd, joining);
}

/// Restarts a member in place on the same conversation with the model wanted.
pub(super) fn restart(app: &mut App, to: Choice, member: SessionId) {
    let cwd = match folder(app, member) {
        Ok(cwd) => cwd,
        Err(why) => return give_back(app, Some(why)),
    };
    let Some(owner) = app.chat.active_session() else {
        return;
    };
    let conversation = pane_at(app, member).and_then(|p| p.agent_session.clone());
    let mut extra = start_args(&to.model, to.effort.as_deref(), conversation.as_deref());
    if let (true, Some(id)) = (extra.is_empty(), conversation.as_deref()) {
        let agent = match kind_of(to.model.maker) {
            Kind::Antigravity => dawsha_agents::scan::Agent::Agy,
            Kind::Codex => dawsha_agents::scan::Agent::Codex,
            _ => dawsha_agents::scan::Agent::Claude,
        };
        extra = dawsha_agents::scan::resume_args(agent, id);
    }
    let joining = Joining {
        owner,
        replace: Some(member),
    };
    if spawn(app, &to, extra, cwd, joining) {
        app.send(Message::Kill { session: member });
    }
}

/// The session asked for is there.
pub(in crate::app) fn arrived(app: &mut App, session: SessionId, joining: &Joining) {
    let Some(new) = position(app, session) else {
        return;
    };
    let owner = joining.owner;
    let before = app.chat.selected();
    app.chat.select(Some(owner));
    let wanted = app.chat.next.as_ref().map(|next| next.to.clone());
    let Some(to) = wanted.filter(|_| {
        matches!(
            app.chat.next.as_ref().map(|next| next.stage),
            Some(Stage::Starting { session: None, .. })
        )
    }) else {
        // Cancelled while it was starting: it is not wanted any more.
        app.send(Message::Kill { session });
        crate::app::panes::remove_pane(app, new);
        app.chat.select(before);
        return;
    };
    let kind = kind_of(to.model.maker);
    // A new Claude not told its model on the command line is told in the box before the message.
    if kind != Kind::Claude || !start_args(&to.model, None, None).is_empty() {
        app.chat.running.insert(session, to.clone());
    }
    app.panes[new].local = to.model.maker == Maker::Local;
    if let Some(old) = joining.replace {
        replace(app, old, session);
    }
    set_stage(app, starting_stage(Some(session)));
    let shown = if joining.replace == Some(owner) {
        session
    } else {
        owner
    };
    if position(app, session) == Some(app.focused) {
        if let Some(at) = position(app, shown) {
            app.focused = at;
        }
    }
    app.chat.select(before.map(|held| {
        if joining.replace == Some(held) {
            session
        } else {
            held
        }
    }));
}

/// The new session takes the old one's place, in the grid and in the chat.
pub(super) fn replace(app: &mut App, old: SessionId, new: SessionId) {
    let (Some(from), Some(at)) = (position(app, old), position(app, new)) else {
        return renamed(app, old, new);
    };
    let mut pane = app.panes.remove(at);
    let from = if at < from { from - 1 } else { from };
    let held = &app.panes[from];
    pane.rank = held.rank;
    pane.mine = held.mine.clone();
    pane.group = Some(crate::app::tabs::group_of(held));
    pane.behind = held.behind;
    pane.member = held.member;
    pane.chat_title.clone_from(&held.chat_title);
    pane.agent_session.clone_from(&held.agent_session);
    let looking = app.focused == from || app.focused == at;
    crate::app::care::forget(app, from);
    app.panes[from] = pane;
    crate::app::care::persist(app, from);
    if looking {
        app.focused = from;
    }
    renamed(app, old, new);
    crate::pane::name_panes(&mut app.panes);
    crate::app::panes::resize_all(app);
}

/// Every chat that knew the session `old` knows it as `new`.
pub(in crate::app) fn renamed(app: &mut App, old: SessionId, new: SessionId) {
    let selected = app.chat.selected();
    for owner in app.chat.sessions() {
        let Some(chat) = app.chat.of_mut(owner) else {
            continue;
        };
        for stretch in &mut chat.stretches {
            if stretch.session == old {
                stretch.session = new;
            }
        }
        if let Some(seen) = chat.seen.remove(&old) {
            chat.seen.insert(new, seen);
        }
        if let Some(running) = chat.running.remove(&old) {
            chat.running.entry(new).or_insert(running);
        }
        if let Some(history) = chat.compose.history.remove(&old) {
            chat.compose.history.insert(new, history);
        }
        for item in &mut chat.compose.pending {
            if item.session == old {
                item.session = new;
            }
        }
        if owner == old {
            if let Some(chat) = app.chat.remove(old) {
                app.chat.insert(new, chat);
            }
        }
    }
    app.chat
        .select(selected.map(|held| if held == old { new } else { held }));
}

/// Types what the agent still needs to be set, then hands over once its box is ready.
pub(super) fn starting(
    app: &mut App,
    to: Choice,
    session: Option<SessionId>,
    since: Instant,
) -> Task<Msg> {
    let name = kind_of(to.model.maker).label();
    let late = since.elapsed() >= START_WAIT;
    let Some(session) = session else {
        if late {
            give_back(app, Some(format!("{name} did not start within a minute.")));
        }
        return Task::none();
    };
    let Some(pane) = pane_at(app, session).filter(|p| !p.ended()) else {
        give_back(app, Some(format!("{name} stopped while starting.")));
        return Task::none();
    };
    // Claude asks once more about the switch the person just made in the picker; any other question is theirs.
    let set = app.chat.running.get(&session);
    if since.elapsed() >= SETTLE
        && set.is_some_and(|has| !has.model.id.is_empty() && has.model.id == to.model.id)
        && asks_switch(
            &screen_tail(&pane.reading_lines(), SCREEN_ROWS),
            &to.model.name,
        )
    {
        app.send(Message::Input {
            session,
            bytes: b"\r".to_vec(),
        });
        set_stage(app, starting_stage(Some(session)));
        return Task::none();
    }
    // A question keeps the message here for as long as it takes to answer.
    if asking(pane) || busy(app) {
        return Task::none();
    }
    if since.elapsed() < SETTLE || !ready(pane) {
        if late {
            give_back(app, Some(format!("{name} did not start within a minute.")));
        }
        return Task::none();
    }
    if to.model.maker == Maker::Claude {
        if let Some(command) = setting(app, session, &to) {
            if let Some(bytes) = composer_bytes(&command) {
                app.send(Message::Input { session, bytes });
                set_stage(app, starting_stage(Some(session)));
                return crate::app::chat::submit_later(session, Kind::Claude);
            }
        }
    }
    hand(app, session)
}

/// The next command that brings a Claude session to `to`, noted as done.
pub(super) fn setting(app: &mut App, session: SessionId, to: &Choice) -> Option<String> {
    let has = current(app, session);
    let model = must_change(&to.model, &has.model).then(|| to.model.id.clone());
    if let Some(id) = model {
        let now = Choice {
            model: to.model.clone(),
            effort: has.effort,
        };
        app.chat.running.insert(session, now);
        return Some(format!("/model {id}"));
    }
    let effort = to
        .effort
        .clone()
        .filter(|e| has.effort.as_ref() != Some(e))?;
    app.chat.compose.effort.insert(session, effort.clone());
    let now = Choice {
        model: has.model,
        effort: Some(effort.clone()),
    };
    app.chat.running.insert(session, now);
    Some(format!("/effort {effort}"))
}
