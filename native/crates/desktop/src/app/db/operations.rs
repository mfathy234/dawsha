//! The blocking work of each database request.

use super::discover::discover;
use super::worker;
use super::{DbOp, DbPayload, DbResult, Tag};
use dawsha_db::{connection::ResolvedConnection, query_history::HistoryEntry, types::Engine};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Most statements the history menu lists.
const HISTORY_SHOWN: usize = 30;
/// One read and write of the history file at a time, so two queries never drop each other's line.
static HISTORY: Mutex<()> = Mutex::new(());

/// Everything a worker needs for one request.
pub(super) struct Job {
    pub op: DbOp,
    pub tag: Tag,
    pub catalog: String,
    pub project_root: Option<PathBuf>,
}

/// Does one request's work.
pub(super) fn perform(job: Job) -> DbResult {
    let failed = Arc::new(AtomicUsize::new(0));
    let outcome = work(&job, &failed);
    DbResult {
        op: job.op,
        tag: job.tag,
        outcome,
        failed_change: failed.load(Ordering::SeqCst).checked_sub(1),
    }
}

fn record_history(data: &Path, entry: HistoryEntry) -> Result<(), String> {
    let _one = HISTORY
        .lock()
        .map_err(|_| "Query history is unavailable.".to_owned())?;
    let history = worker::query_history(data);
    history.add(entry)?;
    history.flush()
}

fn work(job: &Job, failed: &Arc<AtomicUsize>) -> Result<DbPayload, String> {
    let (data, mut roots) = worker::paths();
    if let Some(project) = job.project_root.as_ref() {
        roots.push(project.clone());
    }
    let store = worker::store(&data);
    let id = job.tag.connection.as_str();
    let request = job.tag.request;
    let open = || worker::open_saved(id, &job.catalog, &roots);
    match &job.op {
        DbOp::Load => Ok(DbPayload::Connections(store.list()?)),
        DbOp::Edit => store
            .get(id)?
            .map(DbPayload::Connection)
            .ok_or_else(|| "Choose a saved connection first.".to_owned()),
        DbOp::Save(form) => {
            worker::check_form(form, &roots)?;
            let record = worker::saved_record(form);
            let old = record["id"].as_str().filter(|id| !id.is_empty());
            let before = old.map(|id| store.get(id));
            let saved = store.save(&record)?;
            // A record that cannot be opened counts as moved.
            let moved = before.is_some_and(|before| {
                let after = store.get(&saved).ok().flatten().map(|r| place(&r));
                before.ok().flatten().map(|r| place(&r)) != after
            });
            Ok(DbPayload::ConnectionSaved(store.list()?, saved, moved))
        }
        DbOp::Remove => {
            store.remove(id)?;
            // The connection is gone either way; leftovers are only reported.
            let cleanup = forget(&data, id);
            let left = store.list()?;
            match cleanup {
                Ok(()) => Ok(DbPayload::Connections(left)),
                Err(error) => Err(format!(
                    "The connection was removed, but its saved queries or history were not: {error}"
                )),
            }
        }
        DbOp::ReadOnly { on } => {
            let mut record = store
                .get(id)?
                .ok_or_else(|| "Choose a saved connection first.".to_owned())?;
            record["readOnly"] = serde_json::Value::Bool(*on);
            store.save(&record)?;
            Ok(DbPayload::Connections(store.list()?))
        }
        DbOp::Test(form) => {
            let connection = worker::check_form(form, &roots)?;
            worker::test_connection(&connection, request)?;
            let engine = match connection.engine {
                Engine::Postgres => "PostgreSQL",
                Engine::Mysql => "MySQL",
                Engine::SqlServer => "SQL Server",
                Engine::Sqlite => "SQLite",
                Engine::MongoDb => "MongoDB",
                Engine::Redis => "Redis",
            };
            Ok(DbPayload::Status(format!("Connection works · {engine}")))
        }
        DbOp::Catalogs | DbOp::Listing { .. } => {
            let (names, saved) = worker::databases(id, &roots)?;
            Ok(DbPayload::Catalogs(names, saved))
        }
        DbOp::Explore { schema, filter } => {
            let (schemas, schema, tables, more) = worker::explore(&open()?, schema, filter)?;
            Ok(DbPayload::Explore(schemas, schema, tables, more))
        }
        DbOp::Columns { schema, table } => Ok(DbPayload::Columns(worker::edit_info(
            &open()?,
            schema,
            table,
        )?)),
        DbOp::Preview { schema, table } => {
            let connection = open()?;
            if connection.engine == Engine::Redis {
                let (result, info, key_info) = worker::redis_preview(&connection, table)?;
                Ok(DbPayload::KeyPreview(result, info, key_info))
            } else {
                let (result, info) = worker::table_result(&connection, schema, table, request)?;
                Ok(DbPayload::Preview(result, info))
            }
        }
        DbOp::Cancel { request } => {
            if worker::cancel(*request) {
                Ok(DbPayload::Done)
            } else {
                Err("This statement cannot be stopped.".into())
            }
        }
        DbOp::Explain { sql } => {
            let result = worker::explain(&open()?, sql, request)?;
            let plan = dawsha_db::export::plan_text(&result.columns, &result.rows);
            Ok(DbPayload::Plan(if plan.is_empty() {
                "The database returned no plan.".into()
            } else {
                plan
            }))
        }
        DbOp::Query { sql, write } => {
            let connection = open()?;
            statement(&data, job, &connection, &connection, sql, *write, failed)
        }
        DbOp::AgentRead { sql } => {
            let connection = open()?;
            let mut strict = connection.clone();
            strict.read_only = true;
            statement(&data, job, &strict, &connection, sql, false, failed)
        }
        DbOp::Apply {
            schema: _,
            table: _,
            info,
            changes,
        } => Ok(DbPayload::Applied(worker::apply(
            &open()?,
            info,
            changes,
            failed,
        )?)),
        DbOp::SaveQuery { name, sql, update } => {
            let saved = worker::saved_queries(&data);
            saved.save(id, name, sql, update.as_deref(), now_ms())?;
            Ok(DbPayload::Saved(saved.list(id)?))
        }
        DbOp::LoadSaved => Ok(DbPayload::Saved(worker::saved_queries(&data).list(id)?)),
        DbOp::LoadHistory => Ok(DbPayload::History(
            worker::query_history(&data)
                .list(id)?
                .into_iter()
                .take(HISTORY_SHOWN)
                .collect(),
        )),
        DbOp::DeleteSaved(query) => {
            let saved = worker::saved_queries(&data);
            saved.remove(id, query)?;
            Ok(DbPayload::Saved(saved.list(id)?))
        }
        DbOp::ClearHistory => {
            let _one = HISTORY
                .lock()
                .map_err(|_| "Query history is unavailable.".to_owned())?;
            let history = worker::query_history(&data);
            history.clear(Some(id))?;
            history.flush()?;
            Ok(DbPayload::History(Vec::new()))
        }
        DbOp::Discover => discover(job.project_root.as_deref()),
    }
}

/// Said beside a statement's own outcome.
pub(super) const HISTORY_UNSAVED: &str = "The query history could not be saved";

/// Runs one statement on `run_on` and records it; `saved` says whether its rows may be edited. `failed` is set when
/// the database itself refused the statement.
fn statement(
    data: &Path,
    job: &Job,
    run_on: &ResolvedConnection,
    saved: &ResolvedConnection,
    sql: &str,
    write: bool,
    failed: &AtomicUsize,
) -> Result<DbPayload, String> {
    let (id, request) = (job.tag.connection.as_str(), job.tag.request);
    match worker::run_query(run_on, sql, write, request, failed) {
        Ok(result) => {
            // The statement ran, so a history that cannot be saved must not read as a failure.
            let recorded = record_history(
                data,
                HistoryEntry::new(id, sql, now_ms(), result.ms, result.row_count),
            )
            .is_ok();
            let info = worker::source_info(saved, sql, &result);
            Ok(DbPayload::Query(result, info, recorded))
        }
        Err(error) => {
            let mut entry = HistoryEntry::new(id, sql, now_ms(), 0, 0);
            entry.error = Some(error.chars().take(300).collect());
            match record_history(data, entry) {
                Ok(()) => Err(error),
                Err(_) => Err(format!("{error}\n{HISTORY_UNSAVED}.")),
            }
        }
    }
}

fn forget(data: &Path, id: &str) -> Result<(), String> {
    {
        let _one = HISTORY
            .lock()
            .map_err(|_| "Query history is unavailable.".to_owned())?;
        let history = worker::query_history(data);
        history.forget(id)?;
        history.flush()?;
    }
    worker::saved_queries(data).forget(id)
}

/// Where a saved connection leads and as whom.
fn place(record: &serde_json::Value) -> Vec<String> {
    [
        "engine",
        "host",
        "port",
        "database",
        "file",
        "user",
        "authWindows",
        "connectionString",
    ]
    .iter()
    .map(|key| match &record[*key] {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Null => String::new(),
        // Older records hold 0 where there is no port.
        value if *key == "port" && value.as_u64() == Some(0) => String::new(),
        other => other.to_string(),
    })
    .collect()
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
