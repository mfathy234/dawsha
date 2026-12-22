//! The saved queries and the history of the shown connection.

use super::run::send;
use super::{Confirm, DbMsg, DbOp, SaveDialog};
use crate::app::{App, Msg};
use iced::widget::text_editor;
use iced::Task;

fn set_sql(app: &mut App, sql: &str) {
    if let Some(doc) = app.db.active_doc_mut() {
        doc.editor = text_editor::Content::with_text(sql);
    }
}

pub(super) fn queries(app: &mut App, message: DbMsg) -> Task<Msg> {
    match message {
        DbMsg::AskSave => {
            app.db.menu = None;
            let Some(doc) = app.db.active_doc_mut() else {
                return Task::none();
            };
            let sql = doc
                .editor
                .selection()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| doc.editor.text())
                .trim()
                .to_owned();
            if sql.is_empty() {
                doc.note = Some("Write a query to save first.".into());
                return Task::none();
            }
            let line = sql.split_whitespace().collect::<Vec<_>>().join(" ");
            app.db.save_dialog = Some(SaveDialog {
                name: line.chars().take(40).collect(),
                sql,
            });
            return iced::widget::operation::focus(iced::widget::Id::new("db-save-name"));
        }
        DbMsg::SaveName(name) => {
            if let Some(dialog) = app.db.save_dialog.as_mut() {
                dialog.name = name;
            }
        }
        DbMsg::ConfirmSave => {
            let Some(dialog) = app.db.save_dialog.as_ref() else {
                return Task::none();
            };
            let name = dialog.name.trim().to_owned();
            if name.is_empty() || name.chars().count() > 80 {
                return Task::none();
            }
            let sql = dialog.sql.clone();
            app.db.save_dialog = None;
            let same = app
                .db
                .saved
                .iter()
                .find(|q| q.name.to_lowercase() == name.to_lowercase());
            if let Some(same) = same {
                app.db.confirm = Some(Confirm::ReplaceSaved {
                    id: same.id.clone(),
                    name: same.name.clone(),
                    sql,
                });
            } else {
                let op = DbOp::SaveQuery {
                    name,
                    sql,
                    update: None,
                };
                return send(app, op, None);
            }
        }
        DbMsg::CloseSave => app.db.save_dialog = None,
        DbMsg::UseSaved(id) => {
            app.db.menu = None;
            if let Some(sql) = app
                .db
                .saved
                .iter()
                .find(|q| q.id == id)
                .map(|q| q.sql.clone())
            {
                set_sql(app, &sql);
            }
        }
        DbMsg::AskDeleteSaved(id) => {
            app.db.menu = None;
            if let Some(query) = app.db.saved.iter().find(|q| q.id == id) {
                let name = query.name.clone();
                app.db.confirm = Some(Confirm::DeleteSaved { id, name });
            }
        }
        DbMsg::UseHistory(index) => {
            app.db.menu = None;
            if let Some(sql) = app.db.history.get(index).map(|h| h.sql.clone()) {
                set_sql(app, &sql);
            }
        }
        DbMsg::AskClearHistory => {
            app.db.menu = None;
            app.db.confirm = Some(Confirm::ClearHistory);
        }
        _ => {}
    }
    Task::none()
}
