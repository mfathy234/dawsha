//! The cards above the message box: an agent's question, a menu, an approval, a usage limit and the bell.

use super::{position, App, Msg};
use crate::chat_compose::{
    ask_key, detect_terminal_menu, gate, limit_of, permission_of, plan, read_ask, screen_tail,
    shows, Ask, Gate, Need, Pick, Question, Screen, Step, CONTEXT_NOTE_AT, RETRY_MS, SCREEN_ROWS,
};
use crate::pane::Kind;
use dawsha_core::ids::SessionId;
use dawsha_core::message::Message;
use dawsha_status::prompt::parse_menu_prompt;
use dawsha_status::rules::RuleState;
use dawsha_system::NotificationText;
use iced::Task;
use std::sync::Arc;
use std::time::{Duration, Instant};

const CHECK_EVERY: Duration = Duration::from_millis(400);
const CHANGED: &str = "The question on screen changed. Nothing was sent.";
const CHANGED_PART: &str = "The question on screen changed. Nothing more was sent.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permit {
    Allow,
    Always,
    Deny,
}

#[derive(Debug, Clone)]
pub enum DockMsg {
    /// The question's key as it was drawn, and the chosen row's number, which answers at once.
    Answer(SessionId, String, u32),
    /// Ticks or unticks a row of one of the questions.
    Toggle(usize, u32),
    Other(usize, String),
    /// Sends what is chosen to the question with this key.
    Send(SessionId, String),
    /// The keys of an answer still to press, the questions they answer, and whether these came from the screen.
    Steps(SessionId, Arc<Vec<Question>>, bool, Vec<Step>),
    ShowTerminal,
    /// An answer to the approval whose prompt was drawn.
    Permit(SessionId, String, Permit),
    SendAtReset(i64),
    NotifyAtReset(i64),
    ToggleWork,
    ShowWork(String),
}

/// Brings the row that started a piece of background work into view, opened.
fn jump_to_launch(app: &mut App, id: &str) -> Task<Msg> {
    let Some(session) = app.chat.active_session() else {
        return Task::none();
    };
    let work = &app.chat.compose.background;
    let Some(launch) = work.iter().find(|w| w.id == id).map(|w| w.launch.clone()) else {
        return Task::none();
    };
    let rows = app.chat.visible_rows();
    let place = rows
        .iter()
        .position(|row| row.tool.as_ref().is_some_and(|call| call.id == launch));
    let Some(place) = place else {
        return Task::none();
    };
    let skipped = app.chat.row_count().saturating_sub(rows.len());
    app.turns.open_tools.insert(launch);
    super::chat_view::show_row(app, session, skipped + place)
}

pub(super) fn update(app: &mut App, message: DockMsg) -> Task<Msg> {
    match message {
        DockMsg::Answer(session, key, number) => {
            let pick = Pick {
                numbers: vec![number],
                other: String::new(),
            };
            return answer(app, session, &key, vec![pick]);
        }
        DockMsg::Toggle(at, number) => toggle(app, at, number),
        DockMsg::Other(at, words) => other(app, at, words),
        DockMsg::Send(session, key) => {
            let picks = app.chat.compose.screen.picks.clone();
            let ready = app
                .chat
                .compose
                .screen
                .ask
                .as_ref()
                .is_some_and(|ask| ask.answered_by(&picks));
            if ready {
                return answer(app, session, &key, picks);
            }
        }
        DockMsg::Steps(session, questions, exact, steps) => {
            return press(app, session, questions, exact, steps)
        }
        DockMsg::ShowTerminal => show_terminal(app),
        DockMsg::Permit(session, shown, choice) => permit(app, session, &shown, choice),
        DockMsg::SendAtReset(at) => send_at(app, at),
        DockMsg::NotifyAtReset(at) => {
            app.chat.compose.screen.reminder = Some(at);
        }
        DockMsg::ToggleWork => {
            app.chat.compose.background_open = !app.chat.compose.background_open;
        }
        DockMsg::ShowWork(id) => {
            if !app.chat.compose.background_shown.remove(&id) {
                app.chat.compose.background_shown.insert(id.clone());
                return jump_to_launch(app, &id);
            }
        }
    }
    Task::none()
}

/// The terminal of the agent the box is on.
fn show_terminal(app: &mut App) {
    if let Some(session) = app.chat.active_session() {
        super::chat_panes::show_terminal(app, session);
    }
}

/// Answers an approval, after reading the screen again: nothing is sent unless it still shows what the card shows.
fn permit(app: &mut App, session: SessionId, shown: &str, choice: Permit) {
    let asked = position(app, session)
        .filter(|at| !app.panes[*at].ended() && super::pr_watch::asks_approval(&app.panes[*at]))
        .map(|at| permission_of(&tail_of(app, at)))
        .filter(|now| now.text == shown && app.chat.active_session() == Some(session));
    let bytes = asked.and_then(|now| match choice {
        Permit::Allow => now.allow.then(|| b"\r".to_vec()),
        Permit::Always => now.always.map(|number| number.to_string().into_bytes()),
        Permit::Deny => Some(b"\x1b".to_vec()),
    });
    let answered = app.chat.compose.screen.answered.as_deref() == Some(shown);
    app.chat.compose.checked_at = None;
    let Some(bytes) = bytes.filter(|_| !answered) else {
        app.status = CHANGED.into();
        return;
    };
    app.chat.compose.screen.answered = Some(shown.to_string());
    app.send(Message::Input { session, bytes });
}

fn pick_of(app: &mut App, at: usize) -> Option<(&mut Pick, bool)> {
    let screen = &mut app.chat.compose.screen;
    let multi = screen.ask.as_ref()?.questions.get(at)?.multi;
    let count = screen.ask.as_ref()?.questions.len();
    screen.picks.resize(count, Pick::default());
    screen.picks.get_mut(at).map(|pick| (pick, multi))
}

fn toggle(app: &mut App, at: usize, number: u32) {
    let Some((pick, multi)) = pick_of(app, at) else {
        return;
    };
    if !multi {
        pick.numbers = vec![number];
        pick.other.clear();
    } else if let Some(found) = pick.numbers.iter().position(|n| *n == number) {
        pick.numbers.remove(found);
    } else {
        pick.numbers.push(number);
    }
}

fn other(app: &mut App, at: usize, words: String) {
    if let Some((pick, _)) = pick_of(app, at) {
        pick.numbers.clear();
        pick.other = words;
    }
}

fn tail_of(app: &App, at: usize) -> String {
    screen_tail(&app.panes[at].reading_lines(), SCREEN_ROWS)
}

/// Starts typing an answer only when the question on screen is still the one that was drawn.
fn answer(app: &mut App, session: SessionId, key: &str, picks: Vec<Pick>) -> Task<Msg> {
    let shown = app.chat.active_session() == Some(session)
        && app.chat.compose.screen.answered.as_deref() != Some(key);
    let drawn = app
        .chat
        .compose
        .screen
        .ask
        .clone()
        .filter(|ask| shown && ask.key == key);
    let now = position(app, session)
        .filter(|at| !app.panes[*at].ended())
        .and_then(|at| parse_menu_prompt(&tail_of(app, at)));
    let ask = drawn.filter(|ask| {
        now.as_ref().is_some_and(|prompt| {
            ask_key(prompt) == ask.screen_key
                && ask
                    .questions
                    .first()
                    .is_some_and(|q| shows(prompt, q, ask.exact))
        })
    });
    let steps = ask.as_ref().map(|ask| plan(&ask.questions, &picks));
    let (Some(ask), Some(steps)) = (ask, steps) else {
        app.status = CHANGED.into();
        app.chat.compose.checked_at = None;
        return Task::none();
    };
    app.chat.compose.screen.answered = Some(ask.key.clone());
    app.chat.compose.screen.picks = picks;
    press(app, session, Arc::new(ask.questions), ask.exact, steps)
}

/// Presses the next key if the screen still allows it, then comes back for the rest after its wait.
fn press(
    app: &mut App,
    session: SessionId,
    questions: Arc<Vec<Question>>,
    exact: bool,
    mut steps: Vec<Step>,
) -> Task<Msg> {
    let Some(step) = steps.first().cloned() else {
        return Task::none();
    };
    let changed = if step.first { CHANGED } else { CHANGED_PART };
    let at = position(app, session)
        .filter(|at| !app.panes[*at].ended() && !super::pr_watch::asks_approval(&app.panes[*at]));
    let Some(at) = at else {
        app.status = changed.into();
        return Task::none();
    };
    let wait = match gate(&step, &questions, exact, &tail_of(app, at)) {
        Gate::Go(bytes) => {
            app.send(Message::Input { session, bytes });
            steps.remove(0);
            step.wait
        }
        Gate::Wait if step.tries > 0 => {
            steps[0].tries -= 1;
            RETRY_MS
        }
        Gate::Wait if step.need == Need::Review => return Task::none(),
        _ => {
            app.status = changed.into();
            return Task::none();
        }
    };
    if steps.is_empty() {
        return Task::none();
    }
    crate::work::perform(
        async move {
            std::thread::sleep(Duration::from_millis(wait));
            (session, questions, exact, steps)
        },
        |(session, questions, exact, steps)| {
            Msg::Dock(DockMsg::Steps(session, questions, exact, steps))
        },
    )
}

/// Keeps the message the limit stopped, to be typed once the limit has reset.
fn send_at(app: &mut App, at: i64) {
    let Some(session) = app.chat.active_session() else {
        return;
    };
    let kept = app
        .chat
        .compose
        .pending
        .iter()
        .any(|p| p.session == session && p.send_at == Some(at));
    if kept {
        return;
    }
    if let Some(text) = app.chat.stopped_message() {
        app.chat.compose.queue(session, text, Some(at));
    }
}

/// Looks at the active agent's screen, and lets go of what was waiting for any agent.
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
    look(app, now_ms);
    super::chat_sent::settle(app, now);
    super::chat_queue::release(app, now, now_ms)
}

/// The logged question when it is the one on screen, else the numbered rows on screen.
fn question_of(app: &App, session: SessionId, tail: &str) -> Option<Ask> {
    let seen = read_ask(tail);
    let logged = app
        .chat
        .compose
        .logged
        .as_ref()
        .filter(|(of, _)| *of == session)
        .map(|(_, ask)| ask);
    let Some(logged) = logged else {
        return seen;
    };
    let key = format!("log:{}", logged.id);
    let screen = &app.chat.compose.screen;
    // While its keys are going in, the card stays as it was answered.
    if screen.answered.as_deref() == Some(key.as_str()) {
        return screen.ask.clone();
    }
    let prompt = parse_menu_prompt(tail);
    let first = logged.questions.first();
    match prompt {
        Some(prompt) if first.is_some_and(|q| shows(&prompt, q, false)) => Some(Ask {
            key,
            screen_key: ask_key(&prompt),
            questions: logged.questions.clone(),
            exact: false,
        }),
        _ => seen,
    }
}

/// Reads the active agent's pane into the cards. Answered and chosen state lasts while the same question does.
pub fn look(app: &mut App, now_ms: i64) {
    let Some((session, at)) = app
        .chat
        .active_session()
        .and_then(|session| position(app, session).map(|at| (session, at)))
    else {
        app.chat.compose.screen = Screen::default();
        return;
    };
    let pane = &app.panes[at];
    let tail = tail_of(app, at);
    let approval = super::pr_watch::asks_approval(pane);
    let ended = pane.ended();
    let working = !ended && pane.activity == Some(RuleState::Working);
    let ask = (!approval && !ended)
        .then(|| question_of(app, session, &tail))
        .flatten();
    let menu = ask.is_none() && !approval && detect_terminal_menu(&tail);
    let status = pane
        .agent_session
        .as_ref()
        .and_then(|id| app.live.statuses.get(id));
    let limit = limit_of(status, now_ms).filter(|_| !working && !ended);
    let percent =
        status.and_then(|status| crate::chat_compose::context_percent(status.context_percent));
    if percent.is_some_and(|percent| percent < CONTEXT_NOTE_AT) {
        app.chat.compose.note_dismissed = false;
    }
    let permission = (approval && !ended).then(|| permission_of(&tail));
    let screen = &mut app.chat.compose.screen;
    let same_prompt =
        screen.permission.as_ref().map(|p| &p.text) == permission.as_ref().map(|p| &p.text);
    if screen.ask.as_ref().map(|a| &a.key) != ask.as_ref().map(|a| &a.key) || !same_prompt {
        screen.picks.clear();
        screen.answered = None;
    }
    screen.working = working;
    screen.ended = ended;
    screen.approval = approval;
    screen.permission = permission;
    screen.ask = ask;
    screen.menu = menu;
    screen.limit = limit;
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
