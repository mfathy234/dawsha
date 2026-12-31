//! Carries out what the person confirmed.

use super::grid_update::changed;
use super::run::send;
use super::save::reload;
use super::{Confirm, DbOp};
use crate::app::{App, Msg};
use iced::Task;

/// Carries out the confirmation the person agreed to.
pub(super) fn answer(app: &mut App, yes: bool) -> Task<Msg> {
    let Some(confirm) = app.db.confirm.take() else {
        return Task::none();
    };
    if !yes {
        return Task::none();
    }
    match confirm {
        Confirm::RemoveConnection { id, .. } => {
            let shown = std::mem::replace(&mut app.db.selected, id);
            let task = send(app, DbOp::Remove, None);
            app.db.selected = shown;
            return task;
        }
        Confirm::Write { doc, sql } => {
            if app
                .db
                .docs
                .iter()
                .any(|d| d.id == doc && d.running.is_none())
            {
                return send(app, DbOp::Query { sql, write: true }, Some(doc));
            }
        }
        Confirm::AllowChanges { id, .. } => {
            if id == app.db.selected && app.db.pending_changes() == 0 {
                return send(app, DbOp::ReadOnly { on: false }, None);
            }
        }
        Confirm::Rerun { doc, sql } => return super::messages::start(app, doc, sql),
        Confirm::DeleteSaved { id, .. } => return send(app, DbOp::DeleteSaved(id), None),
        Confirm::ReplaceSaved { id, name, sql } => {
            let op = DbOp::SaveQuery {
                name,
                sql,
                update: Some(id),
            };
            return send(app, op, None);
        }
        Confirm::ClearHistory => return send(app, DbOp::ClearHistory, None),
        Confirm::DeleteRow { doc, row } => {
            if let Some(doc) = app.db.doc_mut(doc) {
                if let Some(edits) = doc.edits.as_mut() {
                    edits.delete(row);
                    doc.grid.editing = None;
                    changed(doc);
                    doc.arrange();
                }
            }
        }
        Confirm::Discard { doc } => {
            if let Some(doc) = app.db.doc_mut(doc) {
                if let Some(edits) = doc.edits.as_mut() {
                    edits.discard();
                    changed(doc);
                    doc.arrange();
                }
            }
        }
        Confirm::CloseDoc { doc } => app.db.close_doc(doc),
        Confirm::Reload { doc } => return reload(app, doc),
        Confirm::Switch { id, database } => return super::pick::switch(app, id, database),
        Confirm::Save { doc } => {
            if app.db.active == Some(doc) {
                return super::save::save(app);
            }
        }
        Confirm::PaneSwitch { doc, to } => return super::beside::switch_discarding(app, doc, to),
        Confirm::ClosePane => return super::beside::close_discarding(app),
        Confirm::Clipped { save } => {
            return super::export::export(app, dawsha_db::export::ExportFormat::Sql, save, true)
        }
    }
    Task::none()
}
