//! Keys of the Databases workspace: closing menus and dialogs, and moving in a grid.

use super::{DbMsg, DocKind, GridMsg, Mode};
use crate::app::{App, Layout, Msg};
use crate::services_ui::Page;
use iced::keyboard::{self, key::Named, Key, Modifiers};
use iced::Task;

/// Whether the Databases page is what the person is looking at.
fn page(app: &App) -> bool {
    app.layout == Layout::Databases
        || (app.layout == Layout::Services && app.services.page == Page::Databases)
}

/// Whether the workspace has the keyboard: its page is shown, or its pane beside the terminals was last pressed.
pub(crate) fn visible(app: &App) -> bool {
    page(app) || super::beside::has_keys(app)
}

/// Handles a key the widgets did not take; `None` leaves it to the window's shortcuts.
pub(crate) fn key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
        return None;
    };
    // Settings covers the grid, so nothing behind it may change.
    if !visible(app) || app.show_settings {
        return None;
    }
    if app.db.context.is_some() {
        let message = match key {
            Key::Named(Named::ArrowDown) => DbMsg::ContextStep(true),
            Key::Named(Named::ArrowUp) => DbMsg::ContextStep(false),
            Key::Named(Named::Enter) => DbMsg::ContextEnter,
            _ => DbMsg::ContextClose,
        };
        return Some(super::update(app, message));
    }
    let menu_key = matches!(key, Key::Named(Named::ContextMenu))
        || (modifiers.shift() && matches!(key, Key::Named(Named::F10)));
    if menu_key {
        return Some(super::update(app, DbMsg::ContextKey));
    }
    if matches!(key, Key::Named(Named::Escape)) {
        let message = if app.db.menu.is_some() {
            DbMsg::Menu(None)
        } else {
            DbMsg::Grid(GridMsg::Cancel)
        };
        return Some(super::update(app, message));
    }
    match grid_key(app, key, *modifiers) {
        Some(message) => Some(super::update(app, message)),
        // In the pane an arrow or Enter with no cell picked still must not reach the terminal's own keys.
        None if !page(app) && !modifiers.control() && !modifiers.alt() => plain(key),
        None => None,
    }
}

/// Swallows the keys a grid would use, and leaves Tab and the window's shortcuts to their own handlers.
fn plain(key: &Key) -> Option<Task<Msg>> {
    matches!(
        key,
        Key::Named(
            Named::ArrowDown
                | Named::ArrowUp
                | Named::ArrowLeft
                | Named::ArrowRight
                | Named::Enter
                | Named::Delete
                | Named::F2
        )
    )
    .then(Task::none)
}

/// What Escape sends while a dialog of the workspace is open.
pub(crate) fn dismiss(app: &App) -> Option<Msg> {
    if !page(app) && !super::beside::shown(app) {
        return None;
    }
    let db = &app.db;
    let message = if db.confirm.is_some() {
        DbMsg::Answer(false)
    } else if db.save_dialog.is_some() {
        DbMsg::CloseSave
    } else if db.inspect.is_some() {
        DbMsg::CloseInspect
    } else if db.discovery_open {
        DbMsg::CloseDiscovery
    } else if db.connection_dialog_open {
        DbMsg::CloseForm
    } else {
        return None;
    };
    Some(Msg::Databases(message))
}

fn grid_key(app: &App, key: &Key, modifiers: Modifiers) -> Option<DbMsg> {
    let doc = app.db.active_doc()?;
    let nulls = crate::input::command_delete(key, modifiers);
    if modifiers.control() && !nulls {
        return match key {
            Key::Character(c) if c.eq_ignore_ascii_case("s") => Some(DbMsg::Grid(GridMsg::Save)),
            Key::Named(Named::Enter) if matches!(doc.kind, DocKind::Query { .. }) => {
                Some(DbMsg::Run)
            }
            Key::Character(c) if c.eq_ignore_ascii_case("c") => {
                let (row, column) = doc.grid.picked?;
                Some(DbMsg::CopyText(dawsha_db::grid::cell_text(
                    &doc.value(row, column),
                )))
            }
            _ => None,
        };
    }
    if doc.mode != Mode::Data {
        return None;
    }
    let (row, column) = doc.grid.picked?;
    let at = doc.grid.order.iter().position(|r| *r == row)?;
    let columns = doc.result.as_ref()?.columns.len();
    let pick = |at: usize, column: usize| {
        let row = *doc.grid.order.get(at)?;
        Some(DbMsg::Grid(GridMsg::Pick(row, column)))
    };
    match key {
        Key::Named(Named::ArrowDown) => pick((at + 1).min(doc.grid.order.len() - 1), column),
        Key::Named(Named::ArrowUp) => pick(at.saturating_sub(1), column),
        Key::Named(Named::ArrowRight) => pick(at, (column + 1).min(columns.saturating_sub(1))),
        Key::Named(Named::ArrowLeft) => pick(at, column.saturating_sub(1)),
        Key::Named(Named::Enter) if modifiers.shift() => {
            Some(DbMsg::Grid(GridMsg::Inspect(row, column)))
        }
        Key::Named(Named::Enter | Named::F2) => Some(DbMsg::Grid(
            if doc.edits.is_some()
                || (doc.read_only && doc.info.as_ref().is_some_and(|info| !info.key.is_empty()))
            {
                GridMsg::Edit(row, column)
            } else {
                GridMsg::Inspect(row, column)
            },
        )),
        Key::Named(Named::Delete | Named::Backspace)
            if doc.edits.is_some()
                && app.db.engine() != "redis"
                && (nulls || *key == Key::Named(Named::Delete)) =>
        {
            Some(DbMsg::Grid(GridMsg::SetNull))
        }
        _ => None,
    }
}
