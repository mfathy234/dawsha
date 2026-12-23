//! Which keys move the keyboard between controls, and which stay with what already has it.

use super::keys::terminal_shown;
use super::{Layout, Msg};
use crate::app::App;
use crate::ui::focus::{layered, navigating};
use crate::ui::focus_nav::{go, leave, Move};
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::Task;

fn pressed(event: &keyboard::Event) -> Option<(Named, Modifiers)> {
    match event {
        keyboard::Event::KeyPressed {
            key: Key::Named(named),
            modifiers,
            ..
        } => Some((*named, *modifiers)),
        _ => None,
    }
}

/// Tab, Shift+Tab, and Up and Down in a list or menu.
pub(super) fn step(event: &keyboard::Event) -> Option<Move> {
    let (named, modifiers) = pressed(event)?;
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    match named {
        Named::Tab if modifiers.shift() => Some(Move::Previous),
        Named::Tab => Some(Move::Next),
        Named::ArrowDown if !modifiers.shift() => Some(Move::Down),
        Named::ArrowUp if !modifiers.shift() => Some(Move::Up),
        _ => None,
    }
}

/// The keys that come before every screen's own: Ctrl+F6 leaves the terminal or the editor for
/// the controls, and while the keyboard is among them Tab, the arrows and Escape are theirs.
pub(super) fn first(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let (named, modifiers) = pressed(event)?;
    if named == Named::F6 && modifiers.control() {
        app.files.editor_focus = false;
        return Some(go(if modifiers.shift() {
            Move::Previous
        } else {
            Move::Next
        }));
    }
    let editing = app.layout == Layout::Files && app.files.editor_focus;
    if !navigating() || editing || app.dialog_open() {
        return None;
    }
    // An open menu closes first; the control that opened it then has the keyboard again.
    if named == Named::Escape && layered() {
        return None;
    }
    if named == Named::Escape {
        return Some(leave());
    }
    step(event).map(go)
}

/// Tab where nothing else uses it: anywhere but in a terminal, which keeps it.
pub(super) fn last(app: &App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let to = step(event).filter(|to| matches!(to, Move::Next | Move::Previous))?;
    (app.chat_shown() || !terminal_shown(app)).then(|| go(to))
}

impl App {
    /// Where pane `i` draws its cursor, from its terminal's corner, while keys go to it.
    pub(crate) fn terminal_caret(&self, i: usize) -> Option<iced::Rectangle> {
        if i != self.focused || self.dialog_open() || navigating() || !terminal_shown(self) {
            return None;
        }
        let pane = self.panes.get(i)?;
        if pane.ended() {
            return None;
        }
        let (width, height) = super::pointer::cell_of(self, i);
        let cursor = pane.snapshot.cursor;
        Some(iced::Rectangle {
            x: f32::from(cursor.col) * width,
            y: f32::from(cursor.row) * height,
            width,
            height,
        })
    }
}
