//! Who is in a chat: what each agent runs, which may take a message, and how their panes stand.

use super::*;

pub(super) fn pane_at(app: &App, session: SessionId) -> Option<&Pane> {
    position(app, session).map(|at| &app.panes[at])
}

/// What the agent of `session` runs, as far as anything says.
pub(crate) fn current(app: &App, session: SessionId) -> Choice {
    if let Some(known) = app.chat.running.get(&session) {
        return known.clone();
    }
    let pane = pane_at(app, session);
    let (kind, local) = pane.map_or((Kind::Claude, false), |p| (p.kind, p.local));
    let maker = maker_of(kind, local);
    let named = pane
        .and_then(|pane| pane.agent_session.as_ref())
        .and_then(|id| app.live.statuses.get(id))
        .and_then(|status| status.model_name.clone());
    let model =
        named.map_or_else(
            || as_set(maker),
            |name| {
                let lower = name.to_lowercase();
                let found =
                    app.models.now().models.into_iter().find(|model| {
                        model.maker == maker && lower.contains(&model.id.to_lowercase())
                    });
                let mut model = found.unwrap_or_else(|| as_set(maker));
                if maker == Maker::Claude || model.id.is_empty() {
                    model.name = name;
                }
                model
            },
        );
    Choice {
        model,
        effort: app.chat.compose.effort.get(&session).cloned(),
    }
}

/// The model the chat's next message goes to.
pub(crate) fn chosen(app: &App) -> Choice {
    app.chat.choice.clone().unwrap_or_else(|| {
        app.chat.active_session().map_or_else(
            || Choice {
                model: as_set(Maker::Claude),
                effort: None,
            },
            |session| current(app, session),
        )
    })
}

/// Notes which model answered last, before another one takes over, so its replies are headed by it.
pub(super) fn name_last(app: &mut App) {
    let Some(last) = app.chat.stretches.last().filter(|s| s.model.is_none()) else {
        return;
    };
    let model = current(app, last.session).model;
    if !model.name.is_empty() {
        if let Some(last) = app.chat.stretches.last_mut() {
            last.model = Some(full_name(&model));
        }
    }
}

pub(super) fn differs(wanted: &Choice, has: &Choice) -> bool {
    must_change(&wanted.model, &has.model)
        || (wanted.effort.is_some() && wanted.effort != has.effort)
}

/// Where a message with `draft` goes when the agent that answers cannot take it as it is, and whether only once.
pub(in crate::app) fn elsewhere(app: &App, draft: &str) -> Option<(Choice, bool)> {
    let active = app.chat.active_session()?;
    pane_at(app, active)?.kind.agent()?;
    let has = current(app, active);
    if let Some(model) = asked_once(draft, &app.models.now().models) {
        // A model named in the message gets it, never the chosen one instead.
        let ended = pane_at(app, active).is_some_and(Pane::ended);
        let load = has.model.local.is_some() && !busy(app);
        let direct = !must_change(&model, &has.model) && app.chat.next.is_none() && !ended && !load;
        return (!direct).then_some((
            Choice {
                model,
                effort: None,
            },
            true,
        ));
    }
    let wanted = chosen(app);
    let ended = pane_at(app, active).is_some_and(Pane::ended);
    let load = has.model.local.is_some() && !busy(app);
    (app.chat.next.is_some() || ended || load || differs(&wanted, &has)).then_some((wanted, false))
}

/// The agents of the selected chat that are open, each once, the one that answers last.
pub(crate) fn members(app: &App) -> Vec<SessionId> {
    let mut found: Vec<SessionId> = Vec::new();
    for stretch in &app.chat.stretches {
        found.retain(|held| *held != stretch.session);
        found.push(stretch.session);
    }
    found.retain(|session| position(app, *session).is_some());
    found
}

/// Whether the selected chat was handed on at a usage limit, so nothing started for it may have full access.
pub(in crate::app) fn capped_chat(app: &App) -> bool {
    members(app)
        .into_iter()
        .chain(app.chat.selected())
        .chain(app.chat.active_session())
        .any(|session| pane_at(app, session).is_some_and(|p| p.handed || p.capped))
}

/// Whether any agent of the chat is working, so no other may start.
pub(crate) fn busy(app: &App) -> bool {
    app.chat.compose.screen.working
        || members(app).into_iter().any(|session| {
            pane_at(app, session)
                .is_some_and(|p| !p.ended() && p.activity == Some(RuleState::Working))
        })
}

/// Whether a question or a menu stands on the agent's screen.
pub(super) fn asking(pane: &Pane) -> bool {
    let tail = screen_tail(&pane.reading_lines(), SCREEN_ROWS);
    crate::app::pr_watch::asks_now(pane)
        || crate::app::pr_watch::asks_approval(pane)
        || detect_terminal_menu(&tail)
        || read_ask(&tail).is_some()
}

/// Whether the agent's input box is on screen with no question in front of it.
pub(in crate::app) fn ready(pane: &Pane) -> bool {
    let tail = screen_tail(&pane.reading_lines(), SCREEN_ROWS);
    !pane.ended()
        && pane.activity != Some(RuleState::Working)
        && tail.contains(['\u{203a}', '\u{276f}', '>'])
        && !asking(pane)
}

/// What a chat is called: the name it was given, or its first agent's. The agent's own label is no name, so a chat
/// that has none yet takes one as soon as it is known.
fn title_of(first: &Pane) -> Option<String> {
    let topic = first
        .topic
        .as_ref()
        .filter(|topic| Some(&topic.of) == first.agent_session.as_ref());
    first
        .chat_title
        .clone()
        .or_else(|| first.mine.name.clone())
        .or_else(|| topic.map(|topic| topic.title.clone()))
}

/// Keeps every pane of a chat beside the one that answers, hidden.
pub(in crate::app) fn sync(app: &mut App) {
    let mut chats: Vec<(SessionId, Vec<SessionId>)> = Vec::new();
    for owner in app.chat.sessions() {
        let Some(chat) = app.chat.of(owner) else {
            continue;
        };
        let mut held: Vec<SessionId> = Vec::new();
        for stretch in &chat.stretches {
            if !held.contains(&stretch.session) && position(app, stretch.session).is_some() {
                held.push(stretch.session);
            }
        }
        if let Some(Stage::Starting {
            session: Some(joining),
            ..
        }) = chat.next.as_ref().map(|next| next.stage)
        {
            if !held.contains(&joining) && position(app, joining).is_some() {
                held.push(joining);
            }
        }
        if held.len() > 1 {
            let shown = chat.peek.filter(|p| held.contains(p)).unwrap_or(owner);
            chats.push((shown, held));
        }
    }
    let mut members: Vec<SessionId> = Vec::new();
    let mut moved = false;
    for (shown, held) in chats {
        let Some(first) = position(app, held[0]) else {
            continue;
        };
        let group = crate::app::tabs::group_of(&app.panes[first]);
        let title = title_of(&app.panes[first]).or_else(|| {
            let mut others = held.iter().filter_map(|s| pane_at(app, *s));
            others.find_map(|pane| pane.chat_title.clone())
        });
        let focused = held.iter().any(|s| position(app, *s) == Some(app.focused));
        for session in &held {
            let Some(at) = position(app, *session) else {
                continue;
            };
            let pane = &mut app.panes[at];
            let aside = *session != shown;
            moved |= pane.group != Some(group) || pane.aside != aside;
            pane.group = Some(group);
            pane.aside = aside;
            pane.member = true;
            pane.chat_title.clone_from(&title);
            members.push(*session);
        }
        let tabs = crate::app::tabs::members(app, group);
        // A shell tab the person put in front stays there.
        let front_is_member = tabs
            .iter()
            .any(|&i| !app.panes[i].behind && app.panes[i].member);
        if let Some(at) = position(app, shown).filter(|_| front_is_member) {
            if app.panes[at].behind || focused {
                for i in tabs {
                    app.panes[i].behind = i != at;
                }
                if focused {
                    app.focused = at;
                }
            }
        }
    }
    for pane in &mut app.panes {
        if pane.member && !members.contains(&pane.snapshot.session) {
            pane.member = false;
            pane.aside = false;
            pane.chat_title = None;
            moved = true;
        }
    }
    if moved {
        crate::app::tabs::gather(app);
        crate::pane::name_panes(&mut app.panes);
        crate::app::panes::resize_all(app);
    }
}
