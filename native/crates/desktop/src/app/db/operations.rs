//! Worker orchestration for saved connections, queries and table edits.

use super::worker;
use super::{DbMsg, DbOp, DbPayload, DbResult, DbState};
use crate::app::{App, Msg};
use dawsha_db::{
    discovery::{
        merge_candidates, parse_container_databases, project_sqlite_files, Candidate, ContainerRow,
        Source,
    },
    query_history::HistoryEntry,
    types::Engine,
};
use iced::Task;
use std::path::{Path, PathBuf};

fn perform(op: DbOp, state: DbState) -> DbResult {
    let (data, mut roots) = worker::paths();
    if let Some(project) = state.project_root.as_ref() {
        roots.push(project.clone());
    }
    let store = worker::load_connection_store(&data);
    let result = (|| -> Result<DbPayload, String> {
        match op {
            DbOp::Load => Ok(DbPayload::Connections(store.list()?)),
            DbOp::Edit => store
                .get(&state.selected)?
                .map(DbPayload::Connection)
                .ok_or_else(|| "Choose a saved connection first.".to_owned()),
            DbOp::Save => {
                let connection = worker::write_test(&state, &roots)?;
                let _ = connection;
                store.save(&worker::saved_record(&state))?;
                Ok(DbPayload::Connections(store.list()?))
            }
            DbOp::Remove => {
                store.remove(&state.selected)?;
                worker::query_history(&data).forget(&state.selected)?;
                worker::query_history(&data).flush()?;
                worker::saved_queries(&data).forget(&state.selected)?;
                Ok(DbPayload::Connections(store.list()?))
            }
            DbOp::Test => {
                let connection = worker::write_test(&state, &roots)?;
                worker::test_connection(&connection)?;
                let engine = match connection.engine {
                    dawsha_db::types::Engine::Postgres => "PostgreSQL",
                    dawsha_db::types::Engine::Mysql => "MySQL",
                    dawsha_db::types::Engine::SqlServer => "SQL Server",
                    dawsha_db::types::Engine::Sqlite => "SQLite",
                    dawsha_db::types::Engine::MongoDb => "MongoDB",
                };
                Ok(DbPayload::Status(format!("Connection works · {engine}")))
            }
            DbOp::Explore => {
                let connection = worker::open_saved(&state, &roots)?;
                let (schemas, tables) = worker::explore(&connection, &state.schema, &state.filter)?;
                Ok(DbPayload::Explore(schemas, tables))
            }
            DbOp::Columns => {
                let connection = worker::open_saved(&state, &roots)?;
                Ok(DbPayload::Columns {
                    connection: state.selected.clone(),
                    schema: state.schema.clone(),
                    table: state.table.clone(),
                    columns: worker::edit_info(&connection, &state.schema, &state.table)?,
                })
            }
            DbOp::Preview => {
                let connection = worker::open_saved(&state, &roots)?;
                let (result, info) =
                    worker::table_result(&connection, &state.schema, &state.table)?;
                Ok(DbPayload::TableResult {
                    connection: state.selected.clone(),
                    schema: state.schema.clone(),
                    table: state.table.clone(),
                    result,
                    info,
                })
            }
            DbOp::SaveCell => {
                let connection = worker::open_saved(&state, &roots)?;
                let info = state.edit_info.as_ref().ok_or_else(|| {
                    "This result does not have editable table metadata.".to_owned()
                })?;
                let result = state
                    .result
                    .as_ref()
                    .ok_or_else(|| "The table result is no longer available.".to_owned())?;
                let row = state
                    .edit_row
                    .ok_or_else(|| "Select a cell to edit first.".to_owned())?;
                worker::apply_cell(
                    &connection,
                    info,
                    result,
                    row,
                    &state.edit_column,
                    &state.edit_value,
                )?;
                let (result, info) =
                    worker::table_result(&connection, &state.schema, &state.table)?;
                Ok(DbPayload::TableResult {
                    connection: state.selected.clone(),
                    schema: state.schema.clone(),
                    table: state.table.clone(),
                    result,
                    info,
                })
            }
            DbOp::Query | DbOp::Explain | DbOp::Cancel => {
                if op == DbOp::Cancel {
                    return if worker::cancel_active() {
                        Ok(DbPayload::Status("Cancellation requested.".into()))
                    } else {
                        Err("No database query is running.".into())
                    };
                }
                let connection = worker::open_saved(&state, &roots)?;
                let sql = state.editor.text();
                let result = if op == DbOp::Explain {
                    let result = worker::explain(&connection, &sql)?;
                    let plan = dawsha_db::export::plan_text(&result.columns, &result.rows);
                    return Ok(DbPayload::Plan(if plan.is_empty() {
                        "The database returned no plan.".into()
                    } else {
                        plan
                    }));
                } else {
                    match worker::run_query(&connection, &sql, state.write_confirmed) {
                        Ok(result) => result,
                        Err(error) => {
                            let mut entry = HistoryEntry::new(&state.selected, sql, now_ms(), 0, 0);
                            entry.error = Some(error.chars().take(300).collect());
                            let history = worker::query_history(&data);
                            history.add(entry)?;
                            history.flush()?;
                            return Err(error);
                        }
                    }
                };
                let history = worker::query_history(&data);
                history.add(HistoryEntry::new(
                    &state.selected,
                    sql,
                    now_ms(),
                    result.ms,
                    result.row_count,
                ))?;
                history.flush()?;
                Ok(DbPayload::Query(result))
            }
            DbOp::SaveQuery => {
                let saved = worker::saved_queries(&data);
                if let Some(id) = state.rename_saved.as_deref() {
                    saved.rename(&state.selected, id, &state.query_name, now_ms())?;
                } else {
                    saved.save(
                        &state.selected,
                        &state.query_name,
                        &state.editor.text(),
                        None,
                        now_ms(),
                    )?;
                }
                Ok(DbPayload::Saved(saved.list(&state.selected)?))
            }
            DbOp::LoadSaved => {
                let saved = worker::saved_queries(&data);
                Ok(DbPayload::Saved(saved.list(&state.selected)?))
            }
            DbOp::LoadHistory => Ok(DbPayload::History(
                worker::query_history(&data)
                    .list(&state.selected)?
                    .into_iter()
                    .take(30)
                    .map(|entry| entry.sql)
                    .collect(),
            )),
            DbOp::Discover => {
                let containers = running_database_containers();
                let docker = parse_container_databases(&containers);
                let mut candidates = merge_candidates(&listening_database_ports(), &docker);
                if let Some(project) = state.project_root.as_deref() {
                    candidates.extend(project_sqlite_files(project)?.into_iter().map(|file| {
                        Candidate {
                            engine: Engine::Sqlite,
                            host: String::new(),
                            port: 0,
                            name: file.file_name().map_or_else(
                                || "SQLite database".into(),
                                |name| name.to_string_lossy().into_owned(),
                            ),
                            source: Source::Project,
                            file: Some(file),
                        }
                    }));
                }
                Ok(DbPayload::Candidates(candidates))
            }
            DbOp::DeleteQuery => {
                let saved = worker::saved_queries(&data);
                if let Some((id, _)) = &state.saved_remove_pending {
                    saved.remove(&state.selected, id)?;
                }
                Ok(DbPayload::Saved(saved.list(&state.selected)?))
            }
            DbOp::ClearHistory => {
                let history = worker::query_history(&data);
                history.clear(Some(&state.selected))?;
                history.flush()?;
                Ok(DbPayload::History(Vec::new()))
            }
        }
    })();
    DbResult { result }
}

fn listening_database_ports() -> Vec<u16> {
    #[cfg(windows)]
    {
        let Ok(output) = std::process::Command::new("netstat")
            .args(["-an", "-p", "tcp"])
            .output()
        else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&output.stdout);
        [1433_u16, 5432, 3306, 27017]
            .into_iter()
            .filter(|port| {
                text.lines().any(|line| {
                    line.to_ascii_uppercase().contains("LISTENING")
                        && netstat_port(line) == Some(*port)
                })
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        let Ok(text) = std::fs::read_to_string("/proc/net/tcp") else {
            return Vec::new();
        };
        [1433_u16, 5432, 3306, 27017]
            .into_iter()
            .filter(|port| {
                text.lines().skip(1).any(|line| {
                    line.split_whitespace()
                        .nth(1)
                        .and_then(|local| local.rsplit(':').next())
                        .and_then(|hex| u16::from_str_radix(hex, 16).ok())
                        == Some(*port)
                        && line.split_whitespace().nth(3) == Some("0A")
                })
            })
            .collect()
    }
}

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(windows)]
fn netstat_port(line: &str) -> Option<u16> {
    line.split_whitespace()
        .nth(1)?
        .rsplit(':')
        .next()?
        .parse()
        .ok()
}

fn running_database_containers() -> Vec<ContainerRow> {
    let Ok(output) = std::process::Command::new("docker")
        .args(["ps", "--format", "{{.Names}}|{{.Image}}|{{.Ports}}"])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '|');
            Some(ContainerRow {
                name: fields.next()?.trim().into(),
                image: fields.next()?.trim().into(),
                ports: fields.next()?.trim().into(),
            })
        })
        .collect()
}

/// Starts a database request on Iced's worker executor.
pub(crate) fn run(app: &mut App, op: DbOp) -> Task<Msg> {
    if app.db.busy && op != DbOp::Cancel {
        return Task::none();
    }
    app.db.active_op = Some(op.clone());
    app.db.query_failed = false;
    if op == DbOp::Query {
        app.db.result = None;
        app.db.plan = None;
    }
    app.db.busy = true;
    let mut state = app.db.clone();
    state.project_root = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| std::path::PathBuf::from(&launch.cwd))
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| app.settings.folder.as_deref().map(std::path::PathBuf::from));
    Task::perform(
        async move {
            match tokio::task::spawn_blocking(move || perform(op, state)).await {
                Ok(result) => result,
                Err(_) => DbResult {
                    result: Err("The database worker stopped before the request finished.".into()),
                },
            }
        },
        |result| Msg::Databases(DbMsg::Finished(Box::new(result))),
    )
}

/// Opens a save dialog and writes one formatted result grid inside an allowed folder.
pub(crate) fn export(app: &mut App, format: dawsha_db::export::ExportFormat) -> Task<Msg> {
    let Some((source, rows_cut, row_count)) = export_source(app) else {
        app.db.status = "Run a query before exporting its rows.".into();
        return Task::none();
    };
    let roots = export_roots(app);
    Task::perform(
        async move {
            let label = export_label(format);
            let Some(target) = rfd::AsyncFileDialog::new()
                .set_title(format!("Export {label}"))
                .set_file_name(dawsha_db::export::export_file_name("results", format))
                .save_file()
                .await
            else {
                return Ok("Export cancelled.".to_owned());
            };
            write_export(target.path(), &roots, format, &source, rows_cut, row_count)
        },
        |result| {
            Msg::Databases(DbMsg::Finished(Box::new(DbResult {
                result: result.map(DbPayload::Status),
            })))
        },
    )
}

fn export_source(app: &App) -> Option<(dawsha_db::export::ExportSource, bool, usize)> {
    let result = app.db.result.as_ref()?;
    let engine = match app.db.engine.as_str() {
        "postgres" => Engine::Postgres,
        "mysql" => Engine::Mysql,
        "sqlserver" => Engine::SqlServer,
        "mongodb" => Engine::MongoDb,
        _ => Engine::Sqlite,
    };
    Some((
        dawsha_db::export::ExportSource {
            engine,
            schema: app.db.schema.clone(),
            table: (!app.db.table.is_empty()).then(|| app.db.table.clone()),
            columns: result.columns.clone(),
            rows: result.rows.clone(),
        },
        result.truncated,
        result.row_count,
    ))
}

fn export_roots(app: &App) -> Vec<PathBuf> {
    let (_, mut roots) = worker::paths();
    if let Some(project) = app
        .panes
        .get(app.focused)
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| PathBuf::from(&launch.cwd))
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| app.settings.folder.as_deref().map(PathBuf::from))
    {
        roots.push(project);
    }
    roots
}

fn export_label(format: dawsha_db::export::ExportFormat) -> &'static str {
    match format {
        dawsha_db::export::ExportFormat::Csv => "CSV",
        dawsha_db::export::ExportFormat::Json => "JSON",
        dawsha_db::export::ExportFormat::Markdown => "Markdown table",
        dawsha_db::export::ExportFormat::Sql => "SQL INSERT statements",
    }
}

fn write_export(
    path: &Path,
    roots: &[PathBuf],
    format: dawsha_db::export::ExportFormat,
    source: &dawsha_db::export::ExportSource,
    rows_cut: bool,
    row_count: usize,
) -> Result<String, String> {
    let selected = path.to_path_buf();
    let parent = selected
        .parent()
        .ok_or_else(|| "Choose a file inside an allowed folder.".to_owned())?
        .canonicalize()
        .map_err(|_| "The export folder could not be opened.".to_owned())?;
    let allowed: Vec<_> = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    if !allowed.iter().any(|root| parent.starts_with(root)) {
        return Err("The export file must be inside an allowed folder.".into());
    }
    let target = if selected.exists() {
        let canonical = selected
            .canonicalize()
            .map_err(|_| "The export target could not be opened.".to_owned())?;
        if !allowed.iter().any(|root| canonical.starts_with(root)) {
            return Err("The export file must be inside an allowed folder.".into());
        }
        canonical
    } else {
        let name = selected
            .file_name()
            .ok_or_else(|| "Choose a file inside an allowed folder.".to_owned())?;
        parent.join(name)
    };
    let text = dawsha_db::export::format_rows(format, source);
    if text.len() > dawsha_db::export::MAX_EXPORT_CHARS {
        return Err("The export is too large to save.".into());
    }
    std::fs::write(target, text).map_err(|_| "The export file could not be saved.".to_owned())?;
    let note = dawsha_db::export::clipping_note(&source.rows, rows_cut, row_count);
    Ok(if note.is_empty() {
        format!("{} export saved.", export_label(format))
    } else {
        format!("{} export saved; {note}.", export_label(format))
    })
}
