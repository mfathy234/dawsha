//! The cards above the message box: an agent's question, a menu, an approval, a usage limit, queued messages and the bell.

use super::{position, App, Layout, Msg};
use crate::chat_compose::{
    ask_key, ask_steps, detect_terminal_menu, limit_of, screen_tail, Screen, SCREEN_ROWS,
};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_status::rules::RuleState;
use dawsha_system::NotificationText;
use iced::Task;
use std::time::{Duration, Instant};

const CHECK_EVERY: Duration = Duration::from_millis(400);
/// After a kept message goes in, the agent gets this long to start working before the next one.
const RELEASE_GAP: Duration = Duration::from_secs(3);
const CHANGED: &str = "The question on screen changed. Nothing was sent.";

#[derive(Debug, Clone)]
pub enum DockMsg {
    /// The question's key as it was drawn, and the chosen row's number.
    Answer(SessionId, String, u32),
    Other(String),
    /// Sends the typed words to the question with this key.
    SendOther(SessionId, String),
    /// The keys of an answer still to press.
    Steps(SessionId, Vec<(Vec<u8>, u64)>),
    ShowTerminal,
    SendAtReset(i64),
    NotifyAtReset(i64),
    Bell(SessionId),
}

pub(super) fn update(app: &mut App, message: DockMsg) -> Task<Msg> {
    match message {
        DockMsg::Answer(session, key, number) => return answer(app, session, &key, number, None),
        DockMsg::Other(text) => app.chat.compose.screen.other = text,
        DockMsg::SendOther(session, key) => {
            let words = app.chat.compose.screen.other.clone();
            let number = app
                .chat
                .compose
                .screen
                .ask
                .as_ref()
                .and_then(|ask| ask.prompt.other_number);
            if let Some(number) = number.filter(|_| !words.trim().is_empty()) {
                return answer(app, session, &key, number, Some(&words));
            }
        }
        DockMsg::Steps(session, steps) => return press(app, session, steps),
        DockMsg::ShowTerminal => return Task::done(Msg::SetLayout(Layout::Focus)),
        DockMsg::SendAtReset(at) => send_at(app, at),
        DockMsg::NotifyAtReset(at) => {
            app.chat.compose.screen.reminder = Some(at);
        }
        DockMsg::Bell(session) => {
            if !app.chat.compose.watched.remove(&session) {
                app.chat.compose.watched.insert(session);
            }
        }
    }
    Task::none()
}

fn tail_of(app: &App, at: usize) -> String {
    screen_tail(&app.panes[at].reading_lines(), SCREEN_ROWS)
}

/// Sends the answer only when the question on screen is still the one that was drawn.
fn answer(
    app: &mut App,
    session: SessionId,
    key: &str,
    number: u32,
    other: Option<&str>,
) -> Task<Msg> {
    let shown = app.chat.active_session() == Some(session)
        && app.chat.compose.screen.answered.as_deref() != Some(key);
    let now = position(app, session)
        .filter(|at| shown && !app.panes[*at].ended())
        .and_then(|at| dawsha_status::prompt::parse_menu_prompt(&tail_of(app, at)));
    let valid = now.as_ref().is_some_and(|prompt| {
        ask_key(prompt) == key
            && (prompt.options.iter().any(|option| option.number == number)
                || prompt.other_number == Some(number))
    });
    if !valid {
        app.status = CHANGED.into();
        app.chat.compose.checked_at = None;
        return Task::none();
    }
    app.chat.compose.screen.answered = Some(key.to_string());
    press(app, session, ask_steps(number, other))
}

/// Presses the first key, then comes back for the rest after its wait.
fn press(app: &mut App, session: SessionId, mut steps: Vec<(Vec<u8>, u64)>) -> Task<Msg> {
    if steps.is_empty() {
        return Task::none();
    }
    let alive = position(app, session).is_some_and(|at| {
        !app.panes[at].ended() && !super::pr_watch::asks_approval(&app.panes[at])
    });
    if !alive {
        app.status = CHANGED.into();
        return Task::none();
    }
    let (bytes, wait) = steps.remove(0);
    app.send(Message::Input { session, bytes });
    if steps.is_empty() {
        return Task::none();
    }
    Task::perform(
        async move {
            std::thread::sleep(Duration::from_millis(wait));
            (session, steps)
        },
        |(session, steps)| Msg::Dock(DockMsg::Steps(session, steps)),
    )
}

/// Keeps the message the limit stopped, to be typed once the limit has reset.
fn send_at(app: &mut App, at: i64) {
    let Some(session) = app.chat.active_session() else {
        return;
    };
    if app
        .chat
        .compose
        .pending
        .iter()
        .any(|p| p.send_at == Some(at))
    {
        return;
    }
    if let Some(text) = app.chat.stopped_message() {
        app.chat.compose.queue(session, text, Some(at));
    }
}

/// Looks at the active agent's screen, and lets go of what was waiting for it.
pub(super) fn tick(app: &mut App, now: Instant) -> Task<Msg> {
    let due = app
        .chat
        .compose
        .checked_at
        .is_none_or(|at| now.duration_since(at) >= CHECK_EVERY);
    if !due {
        return Task::none();
    }
    app.chat.compose.checked_at = Some(now);
    let now_ms = chrono::Utc::now().timestamp_millis();
    remind(app, now_ms);
    tell_watched(app);
    look(app, now_ms);
    release(app, now, now_ms)
}

/// Reads the active agent's pane into the cards. Answered and typed state lasts while the same question does.
pub fn look(app: &mut App, now_ms: i64) {
    let Some(at) = app
        .chat
        .active_session()
        .and_then(|session| position(app, session))
    else {
        app.chat.compose.screen = Screen::default();
        return;
    };
    let pane = &app.panes[at];
    let tail = tail_of(app, at);
    let approval = super::pr_watch::asks_approval(pane);
    let working = !pane.ended() && pane.activity == Some(RuleState::Working);
    let ask = (!approval && !pane.ended())
        .then(|| crate::chat_compose::read_ask(&tail))
        .flatten();
    let menu = ask.is_none() && !approval && detect_terminal_menu(&tail);
    let status = pane
        .agent_session
        .as_ref()
        .and_then(|id| app.live.statuses.get(id));
    let limit = limit_of(status, now_ms).filter(|_| !working && !pane.ended());
    let ended = pane.ended();
    let screen = &mut app.chat.compose.screen;
    if screen.ask.as_ref().map(|a| &a.key) != ask.as_ref().map(|a| &a.key) {
        screen.other.clear();
        screen.answered = None;
    }
    screen.working = working;
    screen.ended = ended;
    screen.approval = approval;
    screen.ask = ask;
    screen.menu = menu;
    screen.limit = limit;
}

fn release(app: &mut App, now: Instant, now_ms: i64) -> Task<Msg> {
    let screen = &app.chat.compose.screen;
    let cooling = screen
        .released_at
        .is_some_and(|at| now.duration_since(at) < RELEASE_GAP);
    if screen.blocked() || screen.working || screen.limit.is_some() || cooling {
        return Task::none();
    }
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let Some(id) = app.chat.compose.due(session, now_ms) else {
        return Task::none();
    };
    let Some(at) = position(app, session) else {
        return Task::none();
    };
    let Some(index) = app.chat.compose.pending.iter().position(|p| p.id == id) else {
        return Task::none();
    };
    let text = app.chat.compose.pending[index].text.clone();
    app.chat.compose.screen.released_at = Some(now);
    match super::pr_watch::type_into_pane(app, at, &text) {
        Some(task) => {
            app.chat.compose.pending.remove(index);
            task
        }
        None => Task::none(),
    }
}

fn remind(app: &mut App, now_ms: i64) {
    if app
        .chat
        .compose
        .screen
        .reminder
        .is_none_or(|at| at > now_ms)
    {
        return;
    }
    app.chat.compose.screen.reminder = None;
    let kind = app.chat.active_kind().unwrap_or(Kind::Claude);
    toast(
        app,
        format!("{} is ready again", kind.label()),
        "The usage limit has reset. You can carry on.",
    );
}

/// The turns someone asked about have finished.
fn tell_watched(app: &mut App) {
    let done: Vec<SessionId> = app
        .chat
        .compose
        .watched
        .iter()
        .copied()
        .filter(|session| {
            position(app, *session)
                .is_none_or(|at| app.panes[at].activity != Some(RuleState::Working))
        })
        .collect();
    for session in done {
        app.chat.compose.watched.remove(&session);
        if let Some(at) = position(app, session) {
            let title = format!("{} is done", app.panes[at].name);
            toast(app, title, "The reply you asked about has finished.");
        }
    }
}

fn toast(app: &mut App, title: String, body: &str) {
    let text = NotificationText {
        title,
        body: body.into(),
        attribution: "Dawsha".into(),
    };
    let session = app.chat.active_session().map_or(0, |s| s.0);
    app.status = format!("{}. {body}", text.title);
    if app.settings_file.is_none() {
        return;
    }
    if let Err(error) = crate::notify_toast::show(&text, false, session, None) {
        app.status = error;
    }
}
