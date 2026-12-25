//! Decides whether the rows of a query may be edited, and says why when they may not.

use super::Doc;
use dawsha_db::{
    edit_apply::{EditInfo, Engine},
    edit_model::EditModel,
    sql_policy,
};

const NO_ORIGIN: &str =
    "These rows do not come one for one from a single table. Open the table to edit it.";
const NO_ORIGIN_SQLSERVER: &str =
    "SQL Server does not say which table these rows came from. Open the table to edit it.";

/// The engine a connection record names, for the engines whose rows can be edited.
pub(super) fn engine(name: &str) -> Option<Engine> {
    match name {
        "postgres" => Some(Engine::Postgres),
        "mysql" => Some(Engine::Mysql),
        "sqlserver" => Some(Engine::SqlServer),
        "sqlite" => Some(Engine::Sqlite),
        _ => None,
    }
}

/// The result's columns by the table column behind each; a renamed or computed one is blank.
fn named(doc: &Doc) -> Option<Vec<String>> {
    let result = doc.result.as_deref()?;
    let origin = result.origin.as_ref()?;
    Some(
        result
            .columns
            .iter()
            .enumerate()
            .map(|(at, name)| match origin.columns.get(at) {
                Some(Some(column)) if column == name => name.clone(),
                _ => String::new(),
            })
            .collect(),
    )
}

/// Starts editing on a query's rows, or leaves the reason on the document.
pub(super) fn attach(doc: &mut Doc, engine: Engine, sql: &str, info: Option<EditInfo>) {
    let columns = named(doc);
    let Some(columns) = columns.filter(|_| sql_policy::is_single_table_select(sql)) else {
        let single = sql_policy::is_single_table_select(sql);
        let reason = if single && engine == Engine::SqlServer {
            NO_ORIGIN_SQLSERVER
        } else {
            NO_ORIGIN
        };
        doc.notice = Some(reason.to_owned());
        return;
    };
    let Some(info) = info else {
        let table = doc
            .result
            .as_deref()
            .and_then(|r| r.origin.as_ref())
            .map_or_else(String::new, |o| o.table.clone());
        doc.notice = Some(format!(
            "Dawsha could not read the structure of {table}, so it cannot edit its rows."
        ));
        return;
    };
    let rows = doc.rows().len();
    let key = info.key.join(", ");
    match EditModel::new(engine, info, &columns, rows) {
        Ok(model) => {
            doc.edits = Some(model);
            doc.fit_columns();
            doc.summary = format!("{} · Editing on, {key} identifies each row", doc.summary);
        }
        Err(reason) => doc.notice = Some(reason),
    }
}
