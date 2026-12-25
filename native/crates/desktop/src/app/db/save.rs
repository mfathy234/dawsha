//! Writing the pending changes, and reading the rows again afterwards.

use super::grid_update::commit;
use super::run::send;
use super::{DbOp, DocKind};
use crate::app::{App, Msg};
use iced::Task;

/// Asks before the pending changes of the shown document are written; a refused value or row is said first.
pub(super) fn ask_save(app: &mut App) {
    let Some(doc) = app.db.active_doc_mut() else {
        return;
    };
    if !commit(doc) || doc.saving || doc.running.is_some() || doc.pending() == 0 {
        return;
    }
    let id = doc.id;
    let rows = doc.result.clone();
    let (Some(edits), Some(rows)) = (doc.edits.as_mut(), rows) else {
        return;
    };
    if let Some(problem) = edits.problem(&rows.rows) {
        doc.save_error = Some(problem);
        return;
    }
    app.db.confirm = Some(super::Confirm::Save { doc: id });
}

pub(super) fn save(app: &mut App) -> Task<Msg> {
    let Some(doc) = app.db.active_doc_mut() else {
        return Task::none();
    };
    if !commit(doc) || doc.saving || doc.running.is_some() || doc.pending() == 0 {
        return Task::none();
    }
    let id = doc.id;
    let rows = doc.result.clone();
    let (Some(edits), Some(rows)) = (doc.edits.as_mut(), rows) else {
        return Task::none();
    };
    if let Some(problem) = edits.problem(&rows.rows) {
        doc.save_error = Some(problem);
        return Task::none();
    }
    let changes = edits
        .changes(&rows.rows)
        .into_iter()
        .map(|(_, change)| change)
        .collect();
    let info = Box::new(edits.info().clone());
    doc.saving = true;
    doc.save_error = None;
    let op = DbOp::Apply {
        schema: info.schema.clone(),
        table: info.table.clone(),
        info,
        changes,
    };
    send(app, op, Some(id))
}

/// Reads a saved table, or runs a saved query again, and says what was written.
pub(super) fn applied(app: &mut App, id: u64, count: usize) -> Task<Msg> {
    let engine = app.db.engine().to_owned();
    let Some(doc) = app.db.doc_mut(id) else {
        return Task::none();
    };
    let (op, name) = match &doc.kind {
        DocKind::Table { schema, table } => {
            let (schema, table) = (schema.clone(), table.clone());
            (DbOp::Preview { schema, table }, doc.title(&engine))
        }
        DocKind::Query { .. } => {
            let sql = doc.ran.clone();
            (DbOp::Query { sql, write: false }, doc.table_name())
        }
    };
    doc.saving = false;
    doc.edits = None;
    doc.previews.clear();
    let changes = if count == 1 { "change" } else { "changes" };
    let task = send(app, op, Some(id));
    if let Some(doc) = app.db.doc_mut(id) {
        doc.note = Some(format!("Saved {count} {changes} to {name}"));
    }
    task
}

pub(super) fn reload(app: &mut App, id: u64) -> Task<Msg> {
    let Some(doc) = app.db.doc_mut(id) else {
        return Task::none();
    };
    let DocKind::Table { schema, table } = doc.kind.clone() else {
        return Task::none();
    };
    doc.edits = None;
    doc.previews.clear();
    doc.saving = false;
    doc.save_error = None;
    doc.grid.editing = None;
    send(app, DbOp::Preview { schema, table }, Some(id))
}
