//! Grid actions (sort, filter, pick, edit, save) and the answers to confirmations.

use super::save::{ask_save, reload};
use super::{CellEdit, Confirm, Doc, GridMsg, Resize};
use crate::app::{App, Msg};
use dawsha_db::grid::cell_text;
use iced::widget::{text_editor, Id};
use iced::Task;

const SAVING: &str = "Saving. Edits can start again when the save finishes.";
const RUNNING: &str = "Still running. Edits can start again when it finishes.";

/// Why nothing can be changed just now.
fn busy(doc: &Doc) -> Option<&'static str> {
    if doc.saving {
        Some(SAVING)
    } else {
        doc.running.map(|_| RUNNING)
    }
}

/// The id of the edited cell's input.
pub const CELL_ID: &str = "db-cell";

/// The id of a document's header row and row numbers, which follow the rows' scroll.
pub(crate) fn follow_ids(doc: u64) -> [Id; 4] {
    [
        Id::from(format!("db-head-{doc}")),
        Id::from(format!("db-gutter-{doc}")),
        Id::from(format!("db-actions-{doc}")),
        Id::from(format!("db-bar-{doc}")),
    ]
}

/// Puts a document's scrollables back where it was left; they are shared between tabs.
pub(super) fn restore_scroll(doc: Option<&Doc>) -> Task<Msg> {
    let Some(doc) = doc else {
        return Task::none();
    };
    let (x, y) = doc.grid.scroll;
    let [head, gutter, actions, bar] = follow_ids(doc.id);
    let at = |x, y| iced::widget::operation::AbsoluteOffset { x, y };
    let body = Id::from(format!("db-body-{}", doc.id));
    let editor = Id::from(format!("db-sql-scroll-{}", doc.id));
    Task::batch([
        iced::widget::operation::scroll_to(editor, at(0.0, doc.editor_scroll)),
        iced::widget::operation::scroll_to(body, at(x, y)),
        iced::widget::operation::scroll_to(head, at(x, 0.0)),
        iced::widget::operation::scroll_to(gutter, at(0.0, y)),
        iced::widget::operation::scroll_to(actions, at(0.0, y)),
        iced::widget::operation::scroll_to(bar, at(0.0, y)),
    ])
}

/// Brings a column that the keyboard moved to into the visible part of the grid.
fn reveal(doc: &mut Doc, column: usize) -> Task<Msg> {
    let left: f32 = doc.grid.widths.iter().take(column).sum();
    let shown = doc.grid.scroll.0;
    if left >= shown && left <= shown + 200.0 {
        return Task::none();
    }
    doc.grid.scroll.0 = (left - 80.0).max(0.0);
    restore_scroll(Some(doc))
}

fn edit_text(doc: &Doc, row: usize, column: usize) -> String {
    cell_text(&doc.value(row, column))
}

/// Keeps the typed text. False when it was refused and the cell stays open with the reason.
pub(super) fn commit(doc: &mut Doc) -> bool {
    let Some(cell) = doc.grid.editing.as_ref() else {
        return true;
    };
    let (row, column) = (cell.row, cell.column);
    let mut text = cell.content.text();
    if text.ends_with('\n') {
        text.pop();
    }
    if text == edit_text(doc, row, column) {
        doc.grid.editing = None;
        return true;
    }
    let rows = doc.result.clone();
    let (Some(edits), Some(rows)) = (doc.edits.as_mut(), rows) else {
        doc.grid.editing = None;
        return true;
    };
    match edits.commit(&rows.rows, row, column, &text) {
        Ok(()) => {
            doc.grid.editing = None;
            changed(doc);
            true
        }
        Err(error) => {
            doc.keep = true;
            if let Some(cell) = doc.grid.editing.as_mut() {
                cell.error = Some(error);
            }
            false
        }
    }
}

pub(super) fn changed(doc: &mut Doc) {
    doc.keep = true;
    doc.save_error = None;
    doc.note = None;
    doc.refresh_previews();
}

fn begin(doc: &mut Doc, row: usize, column: usize) -> Task<Msg> {
    doc.grid.picked = Some((row, column));
    if let Some(why) = busy(doc) {
        doc.note = Some(why.into());
        return Task::none();
    }
    let rows = doc.rows();
    let blocked = doc
        .edits
        .as_ref()
        .and_then(|edits| edits.blocked(rows, row, column));
    if let Some(reason) = blocked {
        doc.note = Some(reason);
        return Task::none();
    }
    if doc.edits.is_none() {
        return Task::none();
    }
    let mut content = text_editor::Content::with_text(&edit_text(doc, row, column));
    content.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
    doc.grid.editing = Some(CellEdit {
        row,
        column,
        content,
        error: None,
    });
    iced::widget::operation::focus(Id::new(CELL_ID))
}

fn next_cell(doc: &Doc, from: (usize, usize), backwards: bool) -> Option<(usize, usize)> {
    let columns = doc.result.as_ref()?.columns.len();
    let edits = doc.edits.as_ref()?;
    let at = doc.grid.order.iter().position(|row| *row == from.0)?;
    let mut flat = at.saturating_mul(columns).saturating_add(from.1);
    let total = doc.grid.order.len().saturating_mul(columns);
    loop {
        flat = if backwards {
            flat.checked_sub(1)?
        } else {
            flat.checked_add(1).filter(|n| *n < total)?
        };
        let row = *doc.grid.order.get(flat.checked_div(columns)?)?;
        let column = flat.checked_rem(columns)?;
        if edits.blocked(doc.rows(), row, column).is_none() {
            return Some((row, column));
        }
    }
}

/// Applies one grid action to the document on screen.
pub(super) fn grid(app: &mut App, message: GridMsg) -> Task<Msg> {
    match message {
        GridMsg::Save => {
            ask_save(app);
            return Task::none();
        }
        GridMsg::ShowSql(on) => {
            app.db.show_sql = on;
            return Task::none();
        }
        _ => {}
    }
    let connection_name = app.db.connection_text("name").to_owned();
    let Some(doc) = app.db.active_doc_mut() else {
        return Task::none();
    };
    let id = doc.id;
    match message {
        GridMsg::Mode(mode) => {
            commit(doc);
            doc.mode = mode;
        }
        GridMsg::Filter(filter) => {
            commit(doc);
            doc.grid.filter = filter;
            doc.grid.picked = None;
            doc.arrange();
        }
        GridMsg::Reload => {
            commit(doc);
            if doc.saving || doc.running.is_some() {
                return Task::none();
            }
            if doc.unsaved() > 0 {
                app.db.confirm = Some(Confirm::Reload { doc: id });
            } else {
                return reload(app, id);
            }
        }
        GridMsg::Sort(column) => {
            if !commit(doc) {
                return Task::none();
            }
            doc.keep = true;
            doc.grid.sort = match doc.grid.sort {
                Some((c, true)) if c == column => Some((column, false)),
                Some((c, false)) if c == column => None,
                _ => Some((column, true)),
            };
            doc.grid.picked = None;
            doc.arrange();
        }
        GridMsg::ResizeStart(column) => {
            let columns = doc.grid.widths.len();
            if let Some(width) = doc.grid.widths.get_mut(column) {
                if column + 1 == columns {
                    *width += doc.grid.stretched.take();
                    doc.grid.last_wants = 0.0;
                }
                let width = *width;
                doc.grid.resizing = Some(Resize {
                    column,
                    from: None,
                    width,
                });
            }
        }
        GridMsg::PointerMoved(x) => {
            if let Some(mut resize) = doc.grid.resizing {
                let from = *resize.from.get_or_insert(x);
                if let Some(width) = doc.grid.widths.get_mut(resize.column) {
                    *width = (resize.width + x - from).clamp(48.0, 1200.0);
                }
                doc.grid.resizing = Some(resize);
            }
        }
        GridMsg::PointerReleased => doc.grid.resizing = None,
        GridMsg::Scrolled(x, y) => {
            // The far-right bar and the cells report each other's moves; an unchanged one ends it.
            if doc.grid.scroll == (x, y) {
                return Task::none();
            }
            doc.grid.scroll = (x, y);
            let [head, gutter, actions, bar] = follow_ids(id);
            let body = Id::from(format!("db-body-{id}"));
            let at = |x, y| iced::widget::operation::AbsoluteOffset { x, y };
            return Task::batch([
                iced::widget::operation::scroll_to(head, at(x, 0.0)),
                iced::widget::operation::scroll_to(gutter, at(0.0, y)),
                iced::widget::operation::scroll_to(actions, at(0.0, y)),
                iced::widget::operation::scroll_to(bar, at(0.0, y)),
                iced::widget::operation::scroll_to(body, at(x, y)),
            ]);
        }
        GridMsg::Pick(row, column) => {
            if doc
                .grid
                .editing
                .as_ref()
                .is_some_and(|c| (c.row, c.column) != (row, column))
                && !commit(doc)
            {
                return Task::none();
            }
            doc.grid.picked = Some((row, column));
        }
        GridMsg::Edit(row, column) => {
            if doc.read_only
                && doc.edits.is_none()
                && doc.info.as_ref().is_some_and(|info| !info.key.is_empty())
            {
                doc.note = Some(format!(
                    "{connection_name} is read only. Press Read only above to allow changes."
                ));
                return Task::none();
            }
            if commit(doc) {
                return begin(doc, row, column);
            }
        }
        GridMsg::Inspect(row, column) => {
            let name = doc
                .result
                .as_ref()
                .and_then(|r| r.columns.get(column))
                .cloned()
                .unwrap_or_default();
            let value = doc.value(row, column);
            let shown = if value.is_null() {
                "NULL".into()
            } else {
                cell_text(&value)
            };
            app.db.inspect = Some((name, shown));
        }
        GridMsg::CellText(action) => {
            if let Some(cell) = doc.grid.editing.as_mut() {
                let edits_text = action.is_edit();
                cell.content.perform(action);
                if edits_text {
                    cell.error = None;
                }
            }
        }
        GridMsg::Commit => {
            commit(doc);
        }
        GridMsg::Cancel => doc.grid.editing = None,
        GridMsg::Tab(backwards) => {
            let from = doc.grid.editing.as_ref().map(|c| (c.row, c.column));
            if commit(doc) {
                if let Some((row, column)) = from.and_then(|f| next_cell(doc, f, backwards)) {
                    let shown = reveal(doc, column);
                    return Task::batch([shown, begin(doc, row, column)]);
                }
            }
        }
        GridMsg::SetNull => set_null(doc),
        GridMsg::AddRow => {
            if let Some(why) = busy(doc) {
                doc.note = Some(why.into());
                return Task::none();
            }
            if !commit(doc) {
                return Task::none();
            }
            return add_row(doc);
        }
        GridMsg::AskDelete(row) => {
            if busy(doc).is_none() && doc.edits.as_ref().is_some_and(|edits| edits.deletes_rows()) {
                app.db.confirm = Some(Confirm::DeleteRow { doc: id, row });
            }
        }
        GridMsg::Undo(row) => {
            if let Some(why) = busy(doc) {
                doc.note = Some(why.into());
            } else if let Some(edits) = doc.edits.as_mut() {
                edits.undo_delete(row);
                changed(doc);
            }
        }
        GridMsg::Hover(row) => doc.grid.hover = Some(row),
        GridMsg::Unhover(row) => {
            if doc.grid.hover == Some(row) {
                doc.grid.hover = None;
            }
        }
        GridMsg::Discard => {
            doc.grid.editing = None;
            if busy(doc).is_none() && doc.pending() > 0 {
                app.db.confirm = Some(Confirm::Discard { doc: id });
            }
        }
        GridMsg::SelectRow(row) => {
            let range = app.modifiers.shift();
            if let Some(doc) = app.db.active_doc_mut() {
                super::beside_rows::select(doc, row, range);
            }
        }
        GridMsg::ClearRows => {
            doc.grid.selected.clear();
            doc.grid.anchor = None;
        }
        GridMsg::Save | GridMsg::ShowSql(_) => {}
    }
    Task::none()
}

fn set_null(doc: &mut Doc) {
    let cell = doc
        .grid
        .editing
        .as_ref()
        .map(|c| (c.row, c.column))
        .or(doc.grid.picked);
    let rows = doc.result.clone();
    let (Some((row, column)), Some(rows)) = (cell, rows) else {
        return;
    };
    if let Some(why) = busy(doc) {
        doc.note = Some(why.into());
        return;
    }
    let Some(edits) = doc.edits.as_mut() else {
        return;
    };
    match edits.set_null(&rows.rows, row, column) {
        Ok(()) => {
            doc.grid.editing = None;
            changed(doc);
        }
        Err(error) => doc.note = Some(error),
    }
}

fn add_row(doc: &mut Doc) -> Task<Msg> {
    let Some(edits) = doc.edits.as_mut() else {
        return Task::none();
    };
    let row = edits.add_row();
    changed(doc);
    doc.arrange();
    let columns = doc.result.as_ref().map_or(0, |r| r.columns.len());
    let first = doc.edits.as_ref().and_then(|edits| {
        (0..columns).find(|column| {
            edits.blocked(doc.rows(), row, *column).is_none()
                && !edits.column(*column).is_some_and(|c| c.auto)
        })
    });
    let end = iced::widget::operation::snap_to(
        Id::from(format!("db-body-{}", doc.id)),
        iced::widget::operation::RelativeOffset {
            x: None,
            y: Some(1.0),
        },
    );
    match first {
        Some(column) => {
            let shown = reveal(doc, column);
            Task::batch([shown, end, begin(doc, row, column)])
        }
        None => end,
    }
}
