//! Which chat a message is for, and which panes show their chat rather than their terminal.

use super::{position, App, Layout, Msg};
use crate::app::{chat_box::ComposeMsg, chat_view::ChatViewMsg};
use crate::chat_select::SelectMsg;
use dawsha_core::ids::SessionId;
use iced::widget::operation;
use iced::widget::text_editor::Action;
use iced::Task;

/// What one update started with, so it can leave the selection as it found it.
pub(super) struct Routed {
    session: Option<SessionId>,
    before: Option<SessionId>,
    focused: usize,
}

/// Messages of `session`'s chat come back to it, however the focus has moved meanwhile.
pub(super) fn tagged(session: SessionId, task: Task<Msg>) -> Task<Msg> {
    task.map(move |message| match message {
        Msg::PaneChat(..) | Msg::FromPane(..) => message,
        other => Msg::PaneChat(session, Box::new(other)),
    })
}

fn focused_session(app: &App) -> Option<SessionId> {
    app.panes.get(app.focused).map(|pane| pane.snapshot.session)
}

impl App {
    /// The focused pane is on screen and shows its chat.
    pub fn chat_shown(&self) -> bool {
        matches!(self.layout, Layout::Grid | Layout::Focus | Layout::Panel)
            && !self.show_settings
            && focused_session(self).is_some_and(|session| self.chat.shown(session))
    }

    /// This pane's chat is on screen.
    pub(crate) fn chat_on_screen(&self, session: SessionId) -> bool {
        self.chat.shown(session)
            && !self.show_settings
            && self.window_visible
            && self
                .visible()
                .iter()
                .any(|(at, _)| self.panes[*at].snapshot.session == session)
    }

    /// Makes `app.chat` the focused pane's again.
    pub(crate) fn select_focused_chat(&self) {
        self.chat.select(focused_session(self));
    }
}

/// Old settings and layouts name a whole-window chat; it is the focused pane's chat now.
fn normalize(app: &mut App) {
    let old = app.layout == Layout::Chat;
    if old {
        app.layout = Layout::Focus;
    }
    app.chat.adopt(old);
    if old {
        let pane = app.panes.get(app.focused);
        if let Some((session, kind)) = pane.map(|p| (p.snapshot.session, p.kind)) {
            if kind.agent().is_some() {
                let chat = app.chat.ensure(session);
                chat.start(session, kind);
                chat.shown = true;
            }
        }
    }
    prune(app);
}

/// Drops the chats of closed panes, once nothing is left to send or to say about them.
fn prune(app: &mut App) {
    for session in app.chat.sessions() {
        let open = position(app, session).is_some();
        let Some(chat) = app.chat.of_mut(session) else {
            continue;
        };
        chat.had_pane |= open;
        if !open && chat.had_pane && chat.compose.pending.is_empty() {
            app.chat.remove(session);
        }
    }
}

/// The chat an answer names, however it arrives.
fn addressed(app: &App, message: &Msg) -> Option<SessionId> {
    match message {
        Msg::ChatRead(session, ..)
        | Msg::ChatImagePicked(session, ..)
        | Msg::ChatLightboxOpen(session, ..) => app.chat.of(*session).map(|_| *session),
        Msg::ChatSwitched(_, request, _)
        | Msg::HandoverWritten(_, request, ..)
        | Msg::ModelLoaded(request, _) => app.chat.sessions().into_iter().find(|session| {
            app.chat
                .of(*session)
                .is_some_and(|c| c.switching && c.switch_request == *request)
        }),
        _ => None,
    }
}

/// A press in a pane makes it the focused one; scrolling and background answers do not.
fn takes_focus(message: &Msg) -> bool {
    !matches!(
        message,
        Msg::ChatScrolled(_)
            | Msg::ChatView(ChatViewMsg::Scrolled { .. } | ChatViewMsg::Revealed(_))
            | Msg::ChatView(ChatViewMsg::Select(
                SelectMsg::Drag { .. } | SelectMsg::Outside
            ))
            | Msg::Compose(ComposeMsg::Edit(Action::Scroll { .. }))
    )
}

/// Takes the pane off a message and selects the chat it is for.
pub(super) fn route(app: &mut App, message: Msg) -> (Routed, Msg, Task<Msg>) {
    normalize(app);
    let before = app.chat.selected();
    let focused = app.focused;
    let mut moved = Task::none();
    let (session, message) = match message {
        Msg::FromPane(session, inner) => {
            let at = position(app, session).filter(|at| *at != app.focused);
            if let Some(at) = at.filter(|_| takes_focus(&inner)) {
                moved = super::update(app, Msg::Focus(at));
            }
            app.chat.select(Some(session));
            (Some(session), *inner)
        }
        Msg::PaneChat(session, inner) => {
            app.chat.select(Some(session));
            (Some(session), *inner)
        }
        other => {
            if let Some(session) = addressed(app, &other) {
                app.chat.select(Some(session));
            } else if app.chat.depth == 0 {
                app.select_focused_chat();
            }
            (app.chat.selected(), other)
        }
    };
    app.chat.depth = app.chat.depth.saturating_add(1);
    let routed = Routed {
        session,
        before,
        focused,
    };
    (routed, message, moved)
}

/// Ends a message that only brought terminal text, so no chat has anything to catch up on.
pub(super) fn release(app: &mut App, routed: Routed) {
    app.chat.depth = app.chat.depth.saturating_sub(1);
    if app.chat.depth > 0 {
        app.chat.select(routed.before);
    } else {
        app.select_focused_chat();
    }
}

/// Sends what the update asked for back to the same chat, and moves the keyboard with the focus.
pub(super) fn settle(app: &mut App, routed: Routed, task: Task<Msg>) -> Task<Msg> {
    app.chat.depth = app.chat.depth.saturating_sub(1);
    normalize(app);
    let revived = if app.chat.depth == 0 {
        let revived = super::chat_memory::revive(app);
        super::chat_switch::sync(app);
        revived
    } else {
        Task::none()
    };
    let task = match routed.session {
        Some(session) => tagged(session, task),
        None => task,
    };
    if app.chat.depth > 0 {
        app.chat.select(routed.before);
        return task;
    }
    let keyboard = keyboard_follows(app, routed.focused);
    if super::sessions::is_sessions(app.layout) {
        app.sessions.stood = Some(app.layout);
    }
    let places = places_kept(app);
    app.select_focused_chat();
    Task::batch([task, keyboard, revived, places])
}

/// Brings every chat back to where it stood when it comes on screen again. A thread that is drawn anew starts at its
/// top, and would take that for the person scrolling up.
fn places_kept(app: &mut App) -> Task<Msg> {
    let any = app.chat.sessions().into_iter().any(|at| app.chat.shown(at));
    let stands = (any && !app.show_settings).then(|| {
        let shown = app.visible().into_iter();
        let shown = shown.map(|(at, _)| app.panes[at].snapshot.session);
        // A side chat beside a thread, or in its place, draws the thread anew when it opens and closes.
        let shown = shown.map(|session| (session, app.side_chats.open.contains_key(&session)));
        (app.layout, shown.collect::<Vec<_>>())
    });
    if app.chat.stood == stands {
        return Task::none();
    }
    app.chat.stood = stands;
    let shown = app.chat.stood.iter().flat_map(|(_, shown)| shown.iter());
    Task::batch(shown.filter_map(|(session, _)| {
        let chat = app.chat.of(*session).filter(|chat| chat.shown)?;
        Some(super::chat_view::back_to_place(*session, &chat.view))
    }))
}

/// Moving to another pane takes the caret along, so nothing typed stays with the pane left behind.
fn keyboard_follows(app: &mut App, before: usize) -> Task<Msg> {
    let now = app.chat_shown().then(|| focused_session(app)).flatten();
    // A press on the thread's text keeps the keys with the thread.
    let held = now.and_then(|session| app.chat.of(session));
    let held = held.is_some_and(|chat| chat.view.select.focused);
    let moved = app.focused != before || app.chat.typing != now;
    app.chat.typing = now;
    match now {
        Some(session) if moved && !held => operation::focus(super::chat::composer_id(session)),
        _ => Task::none(),
    }
}

/// Turns a pane back to its terminal.
pub(super) fn show_terminal(app: &mut App, session: SessionId) {
    if let Some(chat) = app.chat.of_mut(session) {
        chat.shown = false;
        chat.view.select.clear();
        chat.compose.menu = None;
        chat.lightbox = None;
        // A message on its way to another model still goes there.
        if chat.next.is_none() {
            chat.switching = false;
            chat.switch_request = chat.switch_request.saturating_add(1);
        }
    }
}
