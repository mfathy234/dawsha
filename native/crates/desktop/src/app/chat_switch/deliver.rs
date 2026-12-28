//! What the agent missed is put together and the held message typed in.

use super::*;

/// The agent is ready: what it missed is put together.
pub(super) fn hand(app: &mut App, to: SessionId) -> Task<Msg> {
    if app.chat.active_session() == Some(to) {
        let handover = Handover {
            text: String::new(),
            turns: 0,
            tokens: 0,
            trimmed: false,
            joined: false,
        };
        return type_in(app, to, None, handover, None);
    }
    let Some(pane) = pane_at(app, to) else {
        return Task::none();
    };
    let request = request_for(pane);
    set_stage(app, Stage::Handing(to));
    app.chat.switching = true;
    app.chat.switch_request = app.chat.switch_request.saturating_add(1);
    let switch_request = app.chat.switch_request;
    let homes = app.locations.sessions.clone();
    crate::work::perform(
        async move { read_log(homes.as_ref(), request, None) },
        move |result| Msg::ChatSwitched(to, switch_request, result),
    )
}

pub(super) fn expected(app: &App, request: u64) -> bool {
    app.chat.switching && app.chat.switch_request == request
}

/// The target's log is read: the handover is built, and written to a file when it is long.
pub(in crate::app) fn finish(
    app: &mut App,
    to: SessionId,
    request: u64,
    result: Result<LogRead, String>,
) -> Task<Msg> {
    if !expected(app, request) {
        return Task::none();
    }
    let read = match result {
        Ok(read) => read,
        Err(error) => {
            let why = format!("The chat could not be handed over: {error}");
            give_back(app, Some(why));
            return Task::none();
        }
    };
    let Some(kind) = pane_at(app, to).map(|p| p.kind) else {
        give_back(app, Some("The agent for this message is gone.".into()));
        return Task::none();
    };
    let handover = crate::app::chat::build_handover(app, to, kind);
    let nothing = !handover.joined && handover.turns == 0;
    if nothing || delivery(&handover) == Delivery::Inline {
        return type_in(app, to, Some(read), handover, None);
    }
    let from = app.chat.active_session().map_or(0, |session| session.0);
    let name = format!("handover-{from}-{}.md", now_millis());
    let relay = app
        .chat
        .relay_id
        .clone()
        .unwrap_or_else(|| format!("session-{}", to.0));
    let folder = std::env::temp_dir().join(HANDOVER_DIR);
    let text = handover.text.clone();
    crate::work::perform(
        async move { write_handover(&folder, &relay, &name, &text).map_err(|error| error.to_string()) },
        move |result| Msg::HandoverWritten(to, request, read, handover, result),
    )
}

pub(in crate::app) fn written(
    app: &mut App,
    to: SessionId,
    request: u64,
    read: LogRead,
    handover: Handover,
    result: Result<PathBuf, String>,
) -> Task<Msg> {
    if !expected(app, request) {
        return Task::none();
    }
    match result {
        Ok(path) => type_in(app, to, Some(read), handover, Some(path)),
        Err(error) => {
            let why = format!("Could not save the handover transcript: {error}");
            give_back(app, Some(why));
            Task::none()
        }
    }
}

/// The one place a held message is typed: after this it is not held any more.
pub(super) fn type_in(
    app: &mut App,
    to: SessionId,
    read: Option<LogRead>,
    handover: Handover,
    path: Option<PathBuf>,
) -> Task<Msg> {
    app.chat.switching = false;
    let Some(pane) = pane_at(app, to).filter(|p| !p.ended()) else {
        give_back(app, Some("The agent for this message stopped.".into()));
        return Task::none();
    };
    // A question may have come up since: wait for it to be answered.
    if asking(pane) || busy(app) {
        set_stage(app, starting_stage(Some(to)));
        return Task::none();
    }
    let kind = pane.kind;
    // Text left unsent in another agent's terminal would go in with the message.
    if app.chat.active_session() != Some(to) && app.pr_watch.typed.contains(&to) {
        let why = "That agent's terminal has text that was not sent. Send or clear it, then send this again.";
        give_back(app, Some(why.into()));
        return Task::none();
    }
    let Some(next) = app.chat.next.take() else {
        return Task::none();
    };
    let from = app.chat.active_session();
    let plain = from == Some(to) && (next.same || app.chat.rows().is_empty());
    let text = if plain {
        next.text.clone()
    } else {
        prompt(&handover, path.as_deref(), &next.text, next.resend)
    };
    if !plain {
        let has = current(app, to);
        let model = if next.to.model.id.is_empty() {
            has.model
        } else {
            next.to.model.clone()
        };
        let divider = divider_text(&short_name(&model), &handover);
        let mut name = full_name(&model);
        if next.once {
            name.push_str(", for this message only");
        }
        let before = match &read {
            Some(read) => read.handovers,
            None => prompts_in(app, to),
        };
        // What was attached since belongs to the next message.
        let attached = std::mem::take(&mut app.chat.attachments);
        app.chat.switch(to, kind, before, divider, Some(name));
        app.chat.attachments = attached;
        let stretch = app.chat.stretches.len() - 1;
        app.chat.got.insert(stretch, handover.text);
        app.chat.handover_file = path;
    }
    app.chat.error = None;
    follow_agent(app, from, to);
    // The thread is a new list for the new agent, which starts at its top.
    app.chat.view.scrolled_up = false;
    crate::app::chat_dock::look(app, chrono::Utc::now().timestamp_millis());
    let Some(bytes) = crate::app::chat::type_message(app, to, &text) else {
        return Task::none();
    };
    if !next.resend {
        crate::app::chat_sent::note(app, to, &next.text);
    }
    crate::app::when_done::typed(app, to, &bytes);
    if kind == Kind::Codex {
        let confirm = crate::app::chat_view::confirm::Confirm::new(to, text.clone());
        app.chat.view.confirm = Some(confirm);
    }
    let after = Task::batch([
        crate::app::turns::snapshot_then_submit(app, to, kind, &text),
        crate::app::chat::read_active(app),
        crate::app::chat::commands_for_active(app),
        crate::app::chat_view::follow(app),
    ]);
    crate::app::chat_panes::tagged(to, after)
}

/// How many handover prompts the session's log holds, from the stretches this chat gave it.
pub(super) fn prompts_in(app: &App, session: SessionId) -> usize {
    app.chat
        .stretches
        .iter()
        .filter(|stretch| stretch.session == session)
        .filter_map(|stretch| stretch.part)
        .max()
        .unwrap_or(0)
}

/// The chat moves to the pane of the agent that now answers.
pub(super) fn follow_agent(app: &mut App, from: Option<SessionId>, to: SessionId) {
    let Some(from) = from.filter(|from| *from != to) else {
        return;
    };
    let looking = position(app, from) == Some(app.focused);
    let owner = app.chat.selected().unwrap_or(from);
    let mut moved = app.chat.remove(owner).unwrap_or_default();
    if let Some(there) = app.chat.remove(to) {
        if let Some(history) = there.compose.history.get(&to) {
            moved.compose.history.insert(to, history.clone());
        }
    }
    moved.shown = true;
    moved.peek = None;
    app.chat.insert(to, moved);
    app.chat.select(Some(to));
    if let Some(at) = position(app, to).filter(|_| looking) {
        app.focused = at;
    }
}
