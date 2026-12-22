//! Keyboard handling: shortcuts, copy, paste, pane cycling and sending typed input to the focused session.

use super::panes::{remove_pane, resize_all};
use super::pointer::scroll_focused;
use super::{Layout, Msg};
use crate::app::App;
use crate::input::{bytes_for, is_paste};
use crate::pane::Pane;
use dawsha_core::message::Message;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;

pub(super) fn key(app: &mut App, event: &keyboard::Event) -> Task<Msg> {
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
                    _ => Task::none(),
                };
            }
        }
    }
    if shell_history_shortcut(event)
        && app
            .panes
            .get(app.focused)
            .is_some_and(|pane| pane.kind == crate::pane::Kind::Shell)
    {
        return Task::done(Msg::ToggleShellHistory);
    }
    if mini_shortcut(event) {
        return super::update(app, Msg::ToggleMini);
    }
    if shortcut(event, "e") {
        return Task::done(Msg::SetLayout(Layout::Files));
    }
    if let Some(task) = crate::app::files::editor::key(app, event) {
        crate::app::files::settle_preview(&mut app.files);
        return task;
    }
    if app.layout == Layout::Files && shortcut(event, "f") {
        app.files.mode = crate::files_ui::FilesMode::Search;
        return Task::none();
    }
    if find_shortcut(event) {
        return super::update(app, Msg::Sidebar(super::sidebar::SidebarMsg::Find));
    }
    if app.layout == Layout::Chat {
        if is_paste(event) {
            return super::chat::paste_image();
        }
        return Task::none();
    }
    if !terminal_shown(app) {
        return Task::none();
    }
    if is_copy(app, event) {
        return copy_selection(app);
    }
    if is_paste(event) {
        return iced::clipboard::read().map(Msg::Paste);
    }
    if let Some(forward) = cycle_key(event) {
        cycle(app, forward);
        return Task::none();
    }
    if let Some(lines) = page_scroll(event) {
        scroll_focused(app, lines);
        return Task::none();
    }
    if let Some(bytes) = bytes_for(event) {
        if let Some(pane) = app.panes.get_mut(app.focused) {
            pane.selection = None;
        }
        return send_input(app, bytes);
    }
    Task::none()
}

/// Whether a terminal is on the screen; only then may a key no field used go to it. Anywhere else
/// Enter could answer an agent's question the user does not see.
fn terminal_shown(app: &App) -> bool {
    matches!(app.layout, Layout::Grid | Layout::Focus)
        && !app.show_settings
        && app.recording_replay.is_none()
}

fn shell_history_shortcut(event: &keyboard::Event) -> bool {
    matches!(event, keyboard::Event::KeyPressed {
        key: Key::Character(value), modifiers, ..
    } if modifiers.control() && modifiers.alt() && !modifiers.shift() && value.eq_ignore_ascii_case("r"))
}

fn mini_shortcut(event: &keyboard::Event) -> bool {
    matches!(event, keyboard::Event::KeyPressed { key: Key::Character(value), modifiers, .. }
        if modifiers.control() && modifiers.alt() && value.eq_ignore_ascii_case("m"))
}

/// Ctrl+K types in the sidebar's "Find a session".
fn find_shortcut(event: &keyboard::Event) -> bool {
    matches!(event, keyboard::Event::KeyPressed { key: Key::Character(value), modifiers, .. }
        if modifiers.control() && !modifiers.shift() && !modifiers.alt() && value.eq_ignore_ascii_case("k"))
}

fn shortcut(event: &keyboard::Event, character: &str) -> bool {
    matches!(event, keyboard::Event::KeyPressed { key: Key::Character(value), modifiers, .. }
        if modifiers.control() && modifiers.shift() && value.eq_ignore_ascii_case(character))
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

/// Ctrl+Tab focuses the next pane, Ctrl+Shift+Tab the previous one.
fn cycle_key(event: &keyboard::Event) -> Option<bool> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(Named::Tab),
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    modifiers.control().then_some(!modifiers.shift())
}

pub(super) fn cycle(app: &mut App, forward: bool) {
    let n = app.panes.len();
    if n < 2 {
        return;
    }
    app.focused = if forward {
        (app.focused + 1) % n
    } else {
        (app.focused + n - 1) % n
    };
    if app.layout == Layout::Focus {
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
    let text = selection.text(&pane.reading_lines());
    if text.is_empty() {
        return Task::none();
    }
    super::clips::copied(app, text)
}

pub(super) fn send_input(app: &mut App, bytes: Vec<u8>) -> Task<Msg> {
    // An ended pane takes no input: Enter or Escape dismisses it, other keys do nothing.
    if app.panes.get(app.focused).is_some_and(Pane::ended) {
        if bytes == b"\r" || bytes == b"\x1b" {
            remove_pane(app, app.focused);
        }
        return Task::none();
    }
    if let Some(pane) = app.panes.get(app.focused) {
        app.send(Message::Input {
            session: pane.snapshot.session,
            bytes,
        });
    }
    Task::none()
}
