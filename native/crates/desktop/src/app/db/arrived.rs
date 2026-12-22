//! Puts rows, plans and save results on the document that asked for them.

use super::run::send;
use super::{DbOp, DbPayload, Doc, DocKind};
use crate::app::{App, Msg};
use dawsha_db::{
    edit_apply::{EditInfo, Engine},
    edit_model::EditModel,
    sql_policy,
    types::QueryResult,
};
use iced::Task;

const BROWSE_ROWS: usize = 500;
const NO_ORIGIN: &str = "This result is not the rows of one table, one for one: it joins tables, groups, repeats or computes rows, or it is not a plain SELECT. Open the table itself to edit it.";
const NO_ORIGIN_HERE: &str =
    "Rows are edited in a table's own tab. Open the table itself to edit them.";

/// "12 ms" or "1.25 s".
fn duration(ms: u64) -> String {
    if ms < 1000 {
        return format!("{} ms", ms.max(1));
    }
    let hundredths = ms / 10;
    format!("{}.{:02} s", hundredths / 100, hundredths % 100)
}

fn rows_word(count: usize) -> String {
    format!("{count} {}", if count == 1 { "row" } else { "rows" })
}

pub(super) fn document(
    app: &mut App,
    id: u64,
    op: DbOp,
    outcome: Result<DbPayload, String>,
    failed_change: Option<usize>,
) -> Task<Msg> {
    let engine = app.db.engine().to_owned();
    let read_only = app.db.read_only();
    let Some(doc) = app.db.doc_mut(id) else {
        return Task::none();
    };
    doc.running = None;
    match outcome {
        Ok(DbPayload::Preview(result, info)) => preview(doc, &engine, read_only, result, info),
        Ok(DbPayload::Query(result)) => query(doc, &op, &engine, read_only, result),
        Ok(DbPayload::Plan(plan)) => {
            doc.fail("", String::new());
            doc.error = None;
            doc.plan = Some(plan);
            doc.summary = "Plan only, the query was not run".into();
        }
        Ok(DbPayload::Applied(count)) => {
            let DocKind::Table { schema, table } = doc.kind.clone() else {
                return Task::none();
            };
            doc.saving = false;
            doc.edits = None;
            doc.previews.clear();
            let changes = if count == 1 { "change" } else { "changes" };
            let task = send(app, DbOp::Preview { schema, table }, Some(id));
            if let Some(doc) = app.db.doc_mut(id) {
                let name = doc.title(&engine);
                doc.note = Some(format!("Saved {count} {changes} to {name}"));
            }
            return task;
        }
        Err(error) => match op {
            DbOp::Apply { .. } => {
                doc.saving = false;
                let rows = doc.result.clone();
                if let (Some(edits), Some(rows), Some(index)) =
                    (doc.edits.as_mut(), rows, failed_change)
                {
                    edits.fail_change(&rows.rows, index);
                }
                doc.save_error = Some(error);
            }
            DbOp::Explain { .. } => {
                doc.fail("The plan could not be shown", error);
                doc.summary = "No plan".into();
            }
            DbOp::Preview { .. } => {
                doc.fail("The rows could not be loaded", error);
                doc.summary.clear();
            }
            _ => {
                doc.fail("The statement did not run", error);
                doc.summary = "Not run".into();
            }
        },
        Ok(_) => {}
    }
    Task::none()
}

fn preview(
    doc: &mut Doc,
    engine: &str,
    read_only: bool,
    result: QueryResult,
    info: Option<EditInfo>,
) {
    let count = result.row_count;
    let ms = result.ms;
    let clipped = result.truncated || count >= BROWSE_ROWS;
    doc.info = info.clone();
    doc.set_result(result);
    doc.summary = if count == 0 {
        "This table has no rows.".into()
    } else {
        let more = if clipped {
            " (the first ones; query the table to see others)"
        } else {
            ""
        };
        format!("{}{more} · {}", rows_word(count), duration(ms))
    };
    doc.notice = None;
    let engine = match engine {
        "postgres" => Engine::Postgres,
        "mysql" => Engine::Mysql,
        "sqlserver" => Engine::SqlServer,
        "sqlite" => Engine::Sqlite,
        _ => return,
    };
    let (Some(info), false, Some(result)) = (info, read_only, doc.result.as_deref()) else {
        return;
    };
    let key = info.key.join(", ");
    match EditModel::new(engine, info, &result.columns, result.rows.len()) {
        Ok(model) => {
            doc.edits = Some(model);
            doc.summary = format!("{} · Editing on, {key} identifies each row", doc.summary);
        }
        Err(reason) => doc.notice = Some(reason),
    }
}

fn query(doc: &mut Doc, op: &DbOp, engine: &str, read_only: bool, result: QueryResult) {
    let count = result.row_count;
    let ms = duration(result.ms);
    doc.summary = if result.columns.is_empty() {
        let affected = result.affected.unwrap_or(0);
        let rows = if affected == 1 { "row" } else { "rows" };
        format!("Statement ran · {affected} {rows} affected · {ms}")
    } else if result.truncated {
        format!(
            "{} · {ms} · showing the first 1,000 rows; add a WHERE or LIMIT to see others",
            rows_word(count)
        )
    } else {
        format!("{} · {ms}", rows_word(count))
    };
    let editable = !result.columns.is_empty() && !read_only && engine != "mongodb";
    let sql = match op {
        DbOp::Query { sql, .. } => sql.as_str(),
        _ => "",
    };
    doc.set_result(result);
    doc.notice = editable.then(|| {
        if sql_policy::is_single_table_select(sql) {
            NO_ORIGIN_HERE.to_owned()
        } else {
            NO_ORIGIN.to_owned()
        }
    });
}
