//! Puts rows, plans and save results on the document that asked for them.

use super::operations::HISTORY_UNSAVED;
use super::{source, DbOp, DbPayload, Doc};
use crate::app::{App, Msg};
use dawsha_db::{edit_apply::EditInfo, edit_model::EditModel, types::QueryResult};
use iced::Task;

const BROWSE_ROWS: usize = 500;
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
        Ok(DbPayload::Query(result, info, recorded)) => {
            query(doc, &op, &engine, read_only, (result, info));
            if !recorded {
                doc.summary = format!("{} · {HISTORY_UNSAVED}", doc.summary);
            }
        }
        Ok(DbPayload::Plan(plan)) => {
            if doc.unsaved() == 0 {
                doc.fail("", String::new());
            }
            doc.error = None;
            doc.plan = Some(plan);
            doc.summary = "Plan only, the query was not run".into();
        }
        Ok(DbPayload::Applied(count)) => return super::save::applied(app, id, count),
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
    let Some(engine) = source::engine(engine) else {
        return;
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

fn query(
    doc: &mut Doc,
    op: &DbOp,
    engine: &str,
    read_only: bool,
    (result, info): (QueryResult, Option<EditInfo>),
) {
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
    let shows_rows = !result.columns.is_empty();
    let sql = match op {
        DbOp::Query { sql, .. } | DbOp::AgentRead { sql } => sql.clone(),
        _ => String::new(),
    };
    doc.info = None;
    doc.set_result(result);
    doc.ran = sql.clone();
    if let Some(engine) = source::engine(engine).filter(|_| shows_rows && !read_only) {
        source::attach(doc, engine, &sql, info);
    }
}
