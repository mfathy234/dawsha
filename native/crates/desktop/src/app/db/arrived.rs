//! Puts rows, plans and save results on the document that asked for them.

use super::operations::HISTORY_UNSAVED;
use super::{source, DbOp, DbPayload, Doc};
use crate::app::{App, Msg};
use dawsha_db::{
    edit_apply::EditInfo, edit_model::EditModel, redis_edit::RedisKeyInfo, types::QueryResult,
};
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

fn redis_ttl(ttl_ms: Option<u64>) -> String {
    let Some(ms) = ttl_ms else {
        return "no expiry".into();
    };
    let seconds = ms / 1000;
    let hours = seconds / 3600;
    let minutes = seconds % 3600 / 60;
    if hours > 0 {
        format!("expires in {hours} h {minutes} min")
    } else if minutes > 0 {
        format!("expires in {minutes} min {} s", seconds % 60)
    } else if seconds > 0 {
        format!("expires in {seconds} s")
    } else {
        "expires in less than a second".into()
    }
}

fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut groups = Vec::new();
    let mut end = digits.len();
    while end > 3 {
        groups.push(digits[end - 3..end].to_owned());
        end -= 3;
    }
    groups.push(digits[..end].to_owned());
    groups.reverse();
    groups.join(",")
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
        Ok(DbPayload::KeyPreview(result, info, key)) => {
            redis_preview(doc, read_only, result, info, key)
        }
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

fn redis_preview(
    doc: &mut Doc,
    read_only: bool,
    result: QueryResult,
    info: Option<EditInfo>,
    key: RedisKeyInfo,
) {
    let ms = result.ms;
    doc.info = info.clone();
    doc.read_only = read_only;
    doc.set_result(result);
    doc.redis = Some(key.clone());
    let lifetime = redis_ttl(key.ttl_ms);
    let (unit, noun) = match &key.kind {
        dawsha_db::redis_edit::RedisKind::Hash => ("field", "fields"),
        dawsha_db::redis_edit::RedisKind::List => ("item", "items"),
        dawsha_db::redis_edit::RedisKind::Set | dawsha_db::redis_edit::RedisKind::SortedSet => {
            ("member", "members")
        }
        dawsha_db::redis_edit::RedisKind::Stream => ("entry", "entries"),
        dawsha_db::redis_edit::RedisKind::String => ("value", "values"),
        dawsha_db::redis_edit::RedisKind::Other(_) => ("row", "rows"),
    };
    let length = if matches!(&key.kind, dawsha_db::redis_edit::RedisKind::String) {
        1
    } else {
        key.length
    };
    let count = format!(
        "{} {}",
        grouped(length),
        if length == 1 { unit } else { noun }
    );
    let loaded = doc.rows().len();
    let count = if !matches!(&key.kind, dawsha_db::redis_edit::RedisKind::String)
        && loaded < usize::try_from(key.length).unwrap_or(usize::MAX)
    {
        format!("first {loaded} of {} {noun}", grouped(key.length))
    } else {
        count
    };
    doc.summary = format!("{count} \u{00b7} {lifetime} \u{00b7} {}", duration(ms));
    if let (Some(info), Some(result)) = (info, doc.result.as_deref()) {
        match EditModel::redis(info, &result.columns, result.rows.len()) {
            Ok(model) if !read_only => {
                doc.edits = Some(model);
                doc.summary.push_str(" \u{00b7} Editing on");
            }
            Ok(_) => {}
            Err(reason) => doc.notice = Some(reason),
        }
    }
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
    doc.read_only = read_only;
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
    let (Some(info), Some(result)) = (info, doc.result.as_deref()) else {
        return;
    };
    let key = info.key.join(", ");
    match EditModel::new(engine, info, &result.columns, result.rows.len()) {
        Ok(model) if !read_only => {
            doc.edits = Some(model);
            doc.summary = format!("{} · Editing on, {key} identifies each row", doc.summary);
        }
        Ok(_) => {}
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
