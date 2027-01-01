//! Keyboard handling: shortcuts, copy, paste, pane cycling and sending typed input to the focused session.

use super::palette::CommandMsg;
use super::panes::{remove_pane, resize_all};
use super::pointer::scroll_focused;
use super::review_nav::review_key;
use super::term_find::FindMsg;
use super::{Layout, Msg};
use crate::agent_control::approvals::Decision;
use crate::app::App;
use crate::commands;
use crate::input::{bytes_for, is_paste};
use crate::pane::Pane;
use crate::shortcuts::key_press;
use dawsha_core::message::Message;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;

pub(super) fn key(app: &mut App, event: &keyboard::Event, typed: &keyboard::Event) -> Task<Msg> {
    if app.chat.lightbox.is_some() {
        if let keyboard::Event::KeyPressed {
            key: Key::Named(named),
            ..
        } = event
        {
            match named {
                Named::Escape => return Task::done(Msg::ChatLightboxClose),
                Named::ArrowLeft => return Task::done(Msg::ChatLightboxStep(-1)),
                Named::ArrowRight => return Task::done(Msg::ChatLightboxStep(1)),
                _ => return Task::none(),
            }
        }
        return Task::none();
    }
    if app.panel.timeline.everywhere.dialog {
        return match event {
            keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            } => super::update(app, search_dialog(false)),
            _ => Task::none(),
        };
    }
    if app.show_new && enter_pressed(event) {
        if let Some(index) = app.new_other {
            return super::update(app, Msg::Start(index));
        }
    }
    if let Some(replay) = app.recording_replay.as_ref() {
        let (playing, position, total) = (replay.playing, replay.position_ms, replay.total_ms);
        if let keyboard::Event::KeyPressed {
            key: Key::Named(named),
            modifiers,
            ..
        } = event
        {
            if !modifiers.control() && !modifiers.alt() && !modifiers.command() {
                return match named {
                    Named::Space => Task::done(Msg::SetReplayPlaying(!playing)),
                    Named::ArrowLeft => Task::done(Msg::ReplaySeek((position - 5_000.0).max(0.0))),
                    Named::Escape => super::update(app, Msg::CloseRecordingReplay),
                    Named::ArrowRight => {
                        Task::done(Msg::ReplaySeek((position + 5_000.0).min(total)))
                    }
                    Named::PageUp => Task::done(Msg::ReplaySeek((position - 30_000.0).max(0.0))),
                    Named::PageDown => {
                        Task::done(Msg::ReplaySeek((position + 30_000.0).min(total)))
                    }
                    Named::Home => Task::done(Msg::ReplaySeek(0.0)),
                    Named::End => Task::done(Msg::ReplaySeek(total)),
                    _ => Task::none(),
                };
            }
        }
    }
    if let Some(task) = super::resume_picker::key(app, event) {
        return task;
    }
    if shell_history_shortcut(event)
        && app
            .panes
            .get(app.focused)
            .is_some_and(|pane| pane.kind == crate::pane::Kind::Shell)
    {
        return Task::done(Msg::ToggleShellHistory);
    }
    if let Some(session) = hovered_for_rename(app, event) {
        return super::care::update(app, super::care::CareMsg::Rename(session));
    }
    if super::drawer::is_toggle(event) && terminal_shown(app) {
        return super::drawer::update(app, super::drawer::DrawerMsg::Toggle(app.focused));
    }
    if let Some(task) = crate::app::files::shell::key(app, event) {
        return task;
    }
    if let Some(task) = super::pane_menu::key(app, event) {
        return task;
    }
    if let Some(task) = super::db::key(app, event) {
        return task;
    }
    if let Some(task) = super::term_keys::key(app, event) {
        return task;
    }
    if let Some(task) = shortcut(app, event) {
        return task;
    }
    if let Some(task) = crate::app::files::preview::key(app, event) {
        return task;
    }
    if let Some(task) = crate::app::files::editor::key(app, event) {
        crate::app::files::settle_preview(&mut app.files);
        return task;
    }
    if let Some(message) = review_key(app, event) {
        return super::update(app, message);
    }
    if let Some(task) = super::team_board_keys::key(app, event) {
        return task;
    }
    if let Some(task) = board_arrow(app, event) {
        return task;
    }
    if let Some(task) = super::pages::inbox_key(app, event) {
        return task;
    }
    if let Some(task) = super::focus_keys::last(app, event) {
        return task;
    }
    if let Some(request) = escape_request(app).filter(|_| is_escape(event)) {
        return super::update(
            app,
            Msg::Agent(super::AgentMsg::Decide(request, Decision::Deny)),
        );
    }
    if super::db::beside::has_keys(app) {
        return Task::none();
    }
    if app.chat_shown() {
        if let Some(task) = chat_key(app, event) {
            return task;
        }
        if is_paste(event) {
            return super::chat_box::update(app, super::ComposeMsg::Paste);
        }
        return Task::none();
    }
    if !terminal_shown(app) {
        return Task::none();
    }
    if let Some(task) = super::drawer::commands::key(app, event) {
        return task;
    }
    if let Some(step) = find_step(app, event) {
        return super::term_find::update(app, FindMsg::Step(step));
    }
    if let Some(step) = zoom_step(event) {
        return super::zoom::zoom(app, app.focused, step);
    }
    if is_copy(app, event) {
        return copy_selection(app);
    }
    if is_paste(event) {
        return iced::clipboard::read().map(Msg::Paste);
    }
    if let Some(lines) = page_scroll(event) {
        scroll_focused(app, lines);
        return Task::none();
    }
    if let Some(bytes) = bytes_for(typed) {
        if let Some(pane) = app.panes.get_mut(app.focused) {
            pane.selection = None;
        }
        return send_input(app, bytes);
    }
    Task::none()
}

fn is_escape(event: &keyboard::Event) -> bool {
    matches!(
        event,
        keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            ..
        }
    )
}

fn search_dialog(open: bool) -> Msg {
    Msg::Timeline(super::session_timeline::TimelineMsg::Dialog(open))
}

fn enter_pressed(event: &keyboard::Event) -> bool {
    matches!(
        event,
        keyboard::Event::KeyPressed {
            key: Key::Named(Named::Enter),
            ..
        }
    )
}

/// The agent's request Escape denies: the one on the focused pane's card, else on another card on
/// screen. None while a menu, a dialog or the chat's find has the key.
pub(crate) fn escape_request(app: &App) -> Option<u64> {
    let elsewhere = app.notes.open
        || app.clips.open
        || app.show_new
        || app.show_folders
        || app.show_resume
        || app.show_more
        || app.show_settings
        || app.shell_history.open
        || app.pr_watch.menu.is_some()
        || app.font_menu.is_some()
        || app.sidebar.menu.is_some()
        || app.dialog_open()
        || app.keyboard.wants_all_keys()
        || app.term.find.is_some()
        || app.term.open.is_some()
        || (app.chat_shown() && app.chat.view.find.is_some())
        || (app.chat_shown() && super::chat_select::holds_escape(app));
    if elsewhere {
        return None;
    }
    let pending = app.control.broker.pending();
    if pending.is_empty() {
        return None;
    }
    let visible = if terminal_shown(app) {
        app.visible()
    } else {
        Vec::new()
    };
    let mut order: Vec<usize> = (0..app.panes.len()).collect();
    order.sort_by_key(|at| {
        let shown = visible.iter().any(|(i, _)| i == at);
        (!shown, *at != app.focused)
    });
    order.into_iter().find_map(|at| {
        let session = app.panes[at].snapshot.session.0.to_string();
        pending
            .iter()
            .find(|(_, ask)| ask.caller == session)
            .map(|(request, _)| *request)
    })
}

/// F3 and Shift+F3 while the find bar is over the focused terminal.
fn find_step(app: &App, event: &keyboard::Event) -> Option<i8> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(Named::F3),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    let session = app.panes.get(app.focused)?.snapshot.session;
    let open = app.term.find.as_ref().is_some_and(|(s, _)| *s == session);
    open.then_some(if modifiers.shift() { -1 } else { 1 })
}

/// Ctrl+= and Ctrl+- change the focused pane's text size, Ctrl+0 resets it.
fn zoom_step(event: &keyboard::Event) -> Option<i8> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let Key::Character(c) = key else {
        return None;
    };
    if !modifiers.control() || modifiers.alt() {
        return None;
    }
    match c.as_str() {
        "=" | "+" => Some(1),
        "-" | "_" => Some(-1),
        "0" => Some(0),
        _ => None,
    }
}

/// Ctrl+F finds in the chat; Esc closes find, and otherwise stops a working agent.
fn chat_key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    use super::chat_view::{self, ChatViewMsg};
    if let Some(task) = super::chat_select::key(app, event) {
        return Some(task);
    }
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    let message = match key {
        Key::Character(c)
            if c.eq_ignore_ascii_case("f") && modifiers.control() && !modifiers.shift() =>
        {
            ChatViewMsg::FindOpen
        }
        Key::Named(Named::F3) if app.chat.view.find.is_some() => {
            ChatViewMsg::FindStep(if modifiers.shift() { -1 } else { 1 })
        }
        Key::Named(Named::Enter) if app.chat.view.find.is_some() && modifiers.shift() => {
            ChatViewMsg::FindStep(-1)
        }
        Key::Named(Named::Escape) if app.chat.view.find.is_some() => ChatViewMsg::FindClose,
        Key::Named(Named::Escape) => return Some(chat_view::interrupt(app)),
        _ => return None,
    };
    Some(chat_view::update(app, message))
}

/// Whether a terminal is on the screen; only then may a key no field used go to it. Anywhere else
/// Enter could answer an agent's question the user does not see.
pub(super) fn terminal_shown(app: &App) -> bool {
    let page = matches!(app.layout, Layout::Grid | Layout::Focus | Layout::Panel);
    (page || super::workshop::types(app))
        && !app.show_settings
        && app.recording_replay.is_none()
        && !super::db::beside::has_keys(app)
}

/// With a card peeked on the board, the arrows move to the next card or column.
fn board_arrow(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(named),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if app.layout != Layout::Board || !modifiers.is_empty() || app.show_settings {
        return None;
    }
    let peeked = app.sessions.peek?;
    let next = neighbour(&crate::view::board_columns(app), peeked, *named)?;
    let click = super::sessions::SessionsMsg::Click(next);
    Some(super::update(app, Msg::Sessions(click)))
}

/// Dawsha 1's rule: up and down stay in the column; left and right take the same row, or the
/// last card, of the next column that has any.
fn neighbour(columns: &[Vec<u64>], from: u64, key: Named) -> Option<u64> {
    let (column, row) = columns
        .iter()
        .enumerate()
        .find_map(|(at, cards)| cards.iter().position(|id| *id == from).map(|row| (at, row)))?;
    let step: isize = match key {
        Named::ArrowDown => return columns[column].get(row + 1).copied(),
        Named::ArrowUp => return columns[column].get(row.checked_sub(1)?).copied(),
        Named::ArrowRight => 1,
        Named::ArrowLeft => -1,
        _ => return None,
    };
    std::iter::successors(column.checked_add_signed(step), |at| {
        at.checked_add_signed(step)
    })
    .take_while(|at| *at < columns.len())
    .find_map(|at| {
        let cards = &columns[at];
        cards.get(row).or(cards.last()).copied()
    })
}

/// F2 with the pointer on a session's row renames it; anywhere else F2 goes where it did.
fn hovered_for_rename(app: &App, event: &keyboard::Event) -> Option<u64> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(Named::F2),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if !modifiers.is_empty() || app.show_settings || app.sidebar_folded() {
        return None;
    }
    match app.sidebar.hover {
        Some(super::sidebar::Hover::Session(session)) if app.sidebar.care.renaming.is_none() => {
            Some(session)
        }
        _ => None,
    }
}

fn shell_history_shortcut(event: &keyboard::Event) -> bool {
    matches!(event, keyboard::Event::KeyPressed {
        key: Key::Character(value), modifiers, ..
    } if modifiers.control() && modifiers.alt() && !modifiers.shift() && value.eq_ignore_ascii_case("r"))
}

/// Every shortcut of the window: the palette's keys, then the commands'. The focused Files editor
/// keeps its Ctrl+K chords and its comment toggle.
fn shortcut(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        text,
        ..
    } = event
    else {
        return None;
    };
    let press = key_press(key, *physical_key, *modifiers)?;
    let editing = app.layout == Layout::Files && app.files.editor_focus;
    let alt_gr = modifiers.control()
        && modifiers.alt()
        && crate::app::files::editor::typed_text(text.as_deref(), *modifiers)
            .is_some_and(|typed| !typed.chars().all(|c| c.is_ascii_alphabetic()));
    if editing && alt_gr {
        return None;
    }
    let chord = press.ctrl && !press.alt && !press.shift;
    if editing && crate::app::files::editor::keeps_on_mac(key, *modifiers) {
        return None;
    }
    if editing && (app.files.nav_ctrl_k || chord && matches!(press.key.as_str(), "k" | "/")) {
        return None;
    }
    if commands::is_palette_press(app, &press) {
        return Some(super::update(app, Msg::Commands(CommandMsg::Open)));
    }
    let command = commands::for_press(app, &press)?;
    Some(commands::run(app, command))
}

/// Ctrl+Shift+C always copies; Ctrl+C copies only while there is a selection (otherwise it is
/// the interrupt key for the program).
fn is_copy(app: &App, event: &keyboard::Event) -> bool {
    let keyboard::Event::KeyPressed {
        key: Key::Character(c),
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    if !modifiers.control() || !c.eq_ignore_ascii_case("c") {
        return false;
    }
    modifiers.shift()
        || app
            .panes
            .get(app.focused)
            .is_some_and(|p| p.selection.is_some_and(|s| !s.is_empty()))
}

pub(super) fn cycle(app: &mut App, forward: bool) {
    let n = app.panes.len();
    if n < 2 {
        return;
    }
    let step = if forward { 1 } else { n - 1 };
    let next = (1..=n)
        .map(|turn| (app.focused + turn * step) % n)
        .find(|&i| app.panes[i].mine.snooze.is_none() && !app.panes[i].behind);
    app.focused = next.unwrap_or(app.focused);
    if super::sessions::single(app.layout) {
        resize_all(app);
    }
}

/// Shift+PageUp / Shift+PageDown scroll the focused pane by a screen.
fn page_scroll(event: &keyboard::Event) -> Option<i32> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(n),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    match n {
        Named::PageUp if modifiers.shift() => Some(i32::MAX),
        Named::PageDown if modifiers.shift() => Some(i32::MIN),
        _ => None,
    }
}

fn copy_selection(app: &mut App) -> Task<Msg> {
    let Some(pane) = app.panes.get_mut(app.focused) else {
        return Task::none();
    };
    let Some(selection) = pane.selection.take() else {
        return Task::none();
    };
    let text = pane.selected_text(selection);
    if text.is_empty() {
        return Task::none();
    }
    super::clips::copied(app, text)
}

pub(super) fn send_input(app: &mut App, bytes: Vec<u8>) -> Task<Msg> {
    // An ended pane takes no input: Enter or Escape dismisses it, other keys do nothing.
    if app.panes.get(app.focused).is_some_and(Pane::ended) {
        // A pane waiting for its folder closes only by its Close button.
        let waiting = app.panes[app.focused].missing.is_some();
        if !waiting && (bytes == b"\r" || bytes == b"\x1b") {
            remove_pane(app, app.focused);
        }
        return Task::none();
    }
    if let Some(session) = super::drawer::input_target(app) {
        app.send(Message::Input { session, bytes });
        return Task::none();
    }
    if let Some(session) = app.panes.get(app.focused).map(|p| p.snapshot.session) {
        super::when_done::typed(app, session, &bytes);
        app.send(Message::Input { session, bytes });
    }
    Task::none()
}
