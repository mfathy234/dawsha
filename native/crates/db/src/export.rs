//! Formats bounded database result grids for CSV, JSON, Markdown, and SQL files.
use crate::types::{DbCell, Engine};
use serde_json::Value;

/// Supported database export formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    /// Comma-separated values with RFC 4180 quoting.
    Csv,
    /// Pretty JSON objects.
    Json,
    /// Markdown table.
    Markdown,
    /// SQL insert statements.
    Sql,
}

/// Maximum export text size accepted by the Dawsha 1 service.
pub const MAX_EXPORT_CHARS: usize = 32 * 1024 * 1024;

/// A result grid and optional source table information for SQL inserts.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportSource {
    /// Database engine used for identifier and literal syntax.
    pub engine: Engine,
    /// Schema for non-SQLite SQL inserts.
    pub schema: String,
    /// Source table name when known.
    pub table: Option<String>,
    /// Ordered result column names.
    pub columns: Vec<String>,
    /// Ordered result rows.
    pub rows: Vec<Vec<DbCell>>,
}

/// Formats result rows as text without writing any file.
pub fn format_rows(format: ExportFormat, source: &ExportSource) -> String {
    match format {
        ExportFormat::Csv => csv(&source.columns, &source.rows),
        ExportFormat::Json => json(&source.columns, &source.rows),
        ExportFormat::Markdown => markdown(&source.columns, &source.rows),
        ExportFormat::Sql => sql(source),
    }
}

/// Creates a filesystem-safe suggested name for one export format.
pub fn export_file_name(base: &str, format: ExportFormat) -> String {
    let extension = match format {
        ExportFormat::Csv => "csv",
        ExportFormat::Json => "json",
        ExportFormat::Markdown => "md",
        ExportFormat::Sql => "sql",
    };
    let mut stem = base
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect::<String>();
    while stem.ends_with(['.', ' ']) {
        stem.pop();
    }
    stem = stem
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
        .chars()
        .take(60)
        .collect();
    if stem.is_empty() {
        stem = "results".into();
    }
    format!("{stem}.{extension}")
}

/// Summarizes rows or cells omitted from the displayed result during export.
pub fn clipping_note(rows: &[Vec<DbCell>], rows_cut: bool, row_count: usize) -> String {
    let cells = rows
        .iter()
        .flatten()
        .filter(|value| {
            value
                .as_str()
                .is_some_and(|text| text.chars().count() > crate::types::MAX_CELL_CHARS)
        })
        .count();
    let mut parts = Vec::new();
    if rows_cut {
        parts.push(format!(
            "only the first {row_count} rows of a larger result"
        ));
    }
    if cells > 0 {
        parts.push(format!(
            "{cells} long {} cut short",
            if cells == 1 { "value is" } else { "values are" }
        ));
    }
    parts.join(" and ")
}

/// Lays out an execution plan as readable text, matching the Dawsha 1 plan pane.
pub fn plan_text(columns: &[String], rows: &[Vec<DbCell>]) -> String {
    let cell = |value: Option<&DbCell>| value.map(text).unwrap_or_default();
    if columns.len() == 1 {
        return rows
            .iter()
            .map(|row| cell(row.first()))
            .collect::<Vec<_>>()
            .join("\n");
    }
    if columns.is_empty() {
        return String::new();
    }
    let widths = columns
        .iter()
        .enumerate()
        .map(|(index, name)| {
            rows.iter()
                .map(|row| {
                    cell(row.get(index))
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ")
                        .chars()
                        .count()
                })
                .fold(name.chars().count(), usize::max)
                .min(60)
        })
        .collect::<Vec<_>>();
    let line = |values: Vec<String>| {
        values
            .into_iter()
            .zip(widths.iter())
            .map(|(value, width)| {
                let normalized = value
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(60)
                    .collect::<String>();
                format!("{normalized:<width$}")
            })
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_owned()
    };
    let mut lines = vec![
        line(columns.to_vec()),
        line(widths.iter().map(|width| "-".repeat(*width)).collect()),
    ];
    lines.extend(rows.iter().map(|row| {
        line(
            (0..columns.len())
                .map(|index| cell(row.get(index)))
                .collect(),
        )
    }));
    lines.join("\n")
}

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        _ => value.to_string(),
    }
}
fn quote_csv(value: &str) -> String {
    if value.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}
fn csv(columns: &[String], rows: &[Vec<DbCell>]) -> String {
    std::iter::once(
        columns
            .iter()
            .map(|v| quote_csv(v))
            .collect::<Vec<_>>()
            .join(","),
    )
    .chain(rows.iter().map(|row| {
        columns
            .iter()
            .enumerate()
            .map(|(i, _)| quote_csv(&row.get(i).map(text).unwrap_or_default()))
            .collect::<Vec<_>>()
            .join(",")
    }))
    .collect::<Vec<_>>()
    .join("\r\n")
}
fn json(columns: &[String], rows: &[Vec<DbCell>]) -> String {
    let values: Vec<_> = rows
        .iter()
        .map(|row| {
            let mut object = serde_json::Map::new();
            for (index, column) in columns.iter().enumerate() {
                object.insert(
                    column.clone(),
                    row.get(index).cloned().unwrap_or(Value::Null),
                );
            }
            Value::Object(object)
        })
        .collect();
    serde_json::to_string_pretty(&values).unwrap_or_else(|_| "[]".into())
}
fn markdown(columns: &[String], rows: &[Vec<DbCell>]) -> String {
    if columns.is_empty() {
        return String::new();
    }
    let cell = |value: &str| {
        value
            .replace('\\', "\\\\")
            .replace('|', "\\|")
            .replace("\r\n", "<br>")
            .replace(['\r', '\n'], "<br>")
    };
    let line = |values: Vec<String>| format!("| {} |", values.join(" | "));
    let mut lines = vec![
        line(columns.iter().map(|v| cell(v)).collect()),
        line(columns.iter().map(|_| "---".into()).collect()),
    ];
    lines.extend(rows.iter().map(|row| {
        line(
            columns
                .iter()
                .enumerate()
                .map(|(i, _)| cell(&row.get(i).map(text).unwrap_or_default()))
                .collect(),
        )
    }));
    lines.join("\n")
}
fn identifier(engine: Engine, value: &str) -> String {
    match engine {
        Engine::Mysql => format!("`{}`", value.replace('`', "``")),
        Engine::SqlServer => format!("[{}]", value.replace(']', "]]")),
        _ => format!("\"{}\"", value.replace('"', "\"\"")),
    }
}
fn literal(engine: Engine, value: &Value) -> String {
    match value {
        Value::Null => "NULL".into(),
        Value::Bool(value) => {
            if engine == Engine::SqlServer {
                if *value { "1" } else { "0" }.into()
            } else if *value {
                "TRUE".into()
            } else {
                "FALSE".into()
            }
        }
        Value::Number(value) => value.to_string(),
        Value::String(value) => format!(
            "{}'{}'",
            if engine == Engine::SqlServer && !value.is_ascii() {
                "N"
            } else {
                ""
            },
            value
                .replace('\0', "")
                .replace(
                    '\\',
                    if engine == Engine::Mysql {
                        "\\\\"
                    } else {
                        "\\"
                    }
                )
                .replace('\'', "''")
        ),
        _ => format!("'{}'", value.to_string().replace('\'', "''")),
    }
}
fn sql(source: &ExportSource) -> String {
    if source.columns.is_empty() || source.rows.is_empty() {
        return String::new();
    }
    let table = source.table.as_deref().unwrap_or("table_name");
    let target = if !source.schema.is_empty() && source.engine != Engine::Sqlite {
        format!(
            "{}.{}",
            identifier(source.engine, &source.schema),
            identifier(source.engine, table)
        )
    } else {
        identifier(source.engine, table)
    };
    let columns = source
        .columns
        .iter()
        .map(|value| identifier(source.engine, value))
        .collect::<Vec<_>>()
        .join(", ");
    source
        .rows
        .chunks(if source.engine == Engine::SqlServer {
            1000
        } else {
            10_000
        })
        .map(|batch| {
            let rows = batch
                .iter()
                .map(|row| {
                    format!(
                        "  ({})",
                        source
                            .columns
                            .iter()
                            .enumerate()
                            .map(|(i, _)| literal(
                                source.engine,
                                row.get(i).unwrap_or(&Value::Null)
                            ))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })
                .collect::<Vec<_>>()
                .join(",\n");
            format!("INSERT INTO {target} ({columns}) VALUES\n{rows};")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
