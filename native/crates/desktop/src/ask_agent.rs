//! Pure message formatting and live-session choice for Ask an agent actions.

use regex::Regex;
use std::sync::OnceLock;

static ANSI_COLOR: OnceLock<Option<Regex>> = OnceLock::new();
static MASK_RULES: OnceLock<Option<Vec<(Regex, String)>>> = OnceLock::new();
static BASE64_RUN: OnceLock<Option<Regex>> = OnceLock::new();
static HTTP_ROW: OnceLock<Option<Regex>> = OnceLock::new();

/// The number of selected code characters to include.
pub const MAX_SELECTION: usize = 1200;
/// The number of code references to include.
pub const MAX_REFERENCES: usize = 8;
/// The number of service log lines to include.
pub const MAX_LOG_LINES: usize = 40;
/// The maximum service log line length.
pub const MAX_LOG_CHARS: usize = 400;
/// The number of database columns to include.
pub const MAX_COLUMNS: usize = 80;
/// The number of profiler rows to include.
pub const MAX_PROFILER_ROWS: usize = 12;

/// Builds the database error prompt with the query and the error text.
pub fn format_query_error_message(query: &str, error: &str) -> String {
    format!(
        "Help me understand this database query error.\n\nError: {error}\n\nQuery:\n```sql\n{query}\n```\n"
    )
}

/// A CPU hotspot from a profiler trace.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CpuHotspot<'a> {
    /// Method or frame name.
    pub name: &'a str,
    /// Percent of self time.
    pub self_percent: f64,
    /// Percent of inclusive time.
    pub total_percent: f64,
    /// Optional source location.
    pub source: Option<&'a str>,
}

/// A type that grew between heap snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeapGrowth<'a> {
    /// Type name.
    pub kind: &'a str,
    /// Byte change.
    pub size_delta: i64,
    /// Object count change.
    pub count_delta: i64,
}

/// Parts parsed from an ASP.NET HTTP request log row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpLogRequest {
    /// HTTP method.
    pub method: String,
    /// Request path.
    pub path: String,
    /// HTTP response status.
    pub status: u16,
}

/// Parses the same timestamped HTTP request rows as Electron Services.
pub fn parse_http_log_row(message: &str) -> Option<HttpLogRequest> {
    let regex = HTTP_ROW.get_or_init(|| {
        Regex::new(r"^\d{2}:\d{2}:\d{2}\.\d{3}\s+(?:INFO|WARN|ERROR)\s+([A-Z-]+)\s+(\/\S*)\s+([1-5]\d\d)\s*$").ok()
    });
    let captures = regex.as_ref()?.captures(message)?;
    Some(HttpLogRequest {
        method: captures.get(1)?.as_str().to_string(),
        path: captures.get(2)?.as_str().to_string(),
        status: captures.get(3)?.as_str().parse().ok()?,
    })
}

/// Whether a service log row is an error, warning, or parsed HTTP request.
pub fn service_row_can_ask(level: &str, message: &str) -> bool {
    level == "error" || level == "warn" || parse_http_log_row(message).is_some()
}

/// Whether a database query error action should be visible for the current result state.
pub fn query_error_action_visible(query_failed: bool, has_result: bool, busy: bool) -> bool {
    query_failed && !has_result && !busy
}

/// Whether database metadata still belongs to the selected connection and table.
pub fn database_selection_matches(current: (&str, &str, &str), result: (&str, &str, &str)) -> bool {
    current == result
}

/// A terminal session eligible for Ask an agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionOption<'a> {
    /// Stable native session id.
    pub id: u64,
    /// User-visible session name.
    pub title: &'a str,
    /// Whether the pane runs a supported coding agent.
    pub agent: bool,
    /// Whether the pane is still running.
    pub live: bool,
}

/// How the UI should offer the live agent sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionChoice {
    /// No live agent sessions exist.
    None,
    /// One session can be selected immediately.
    Single(u64),
    /// Multiple sessions should be shown in a menu.
    Menu(Vec<u64>),
}

/// Chooses the only live agent session or returns the sessions for a picker.
pub fn choose_session(sessions: &[SessionOption<'_>]) -> SessionChoice {
    let ids: Vec<u64> = sessions
        .iter()
        .filter(|session| session.live && session.agent)
        .map(|session| session.id)
        .collect();
    match ids.as_slice() {
        [] => SessionChoice::None,
        [id] => SessionChoice::Single(*id),
        _ => SessionChoice::Menu(ids),
    }
}

/// Builds the Files code-selection prompt, including references when available.
pub fn ask_code_message(
    path: &str,
    start_line: usize,
    end_line: usize,
    symbol: Option<&str>,
    selection: &str,
    references: &[(&str, usize, &str)],
    references_by_name: bool,
) -> String {
    let range = if end_line > start_line {
        format!("#L{start_line}-{end_line}")
    } else {
        format!("#L{start_line}")
    };
    let symbol = symbol.map_or_else(String::new, |name| format!(" ({name})"));
    let mut lines = vec![format!("About @{path}{range}{symbol}:")];
    let code = if selection.trim().is_empty() {
        String::new()
    } else if selection.encode_utf16().count() > MAX_SELECTION {
        format!("{}\n…", take_utf16(selection, MAX_SELECTION))
    } else {
        selection.to_string()
    };
    if !code.is_empty() {
        lines.extend([
            String::new(),
            "```".into(),
            code.trim_end().into(),
            "```".into(),
        ]);
    }
    let shown = references.len().min(MAX_REFERENCES);
    if shown > 0 {
        lines.extend([
            String::new(),
            if references_by_name {
                "Used here, best guesses found by name:".into()
            } else {
                "Used here:".into()
            },
        ]);
        for (reference_path, line, preview) in references.iter().take(shown) {
            lines.push(format!("- {reference_path}:{line}  {}", one_line(preview)));
        }
        if references.len() > shown {
            lines.push(format!("- and {} more", references.len() - shown));
        }
    }
    lines.extend([String::new(), String::new()]);
    lines.join("\n")
}

/// Formats a database schema using the Electron column cap and wording.
pub fn format_database_message(
    engine: &str,
    database: Option<&str>,
    schema: Option<&str>,
    table: &str,
    columns: &[(&str, &str, bool, bool)],
) -> String {
    let where_part = [database, schema]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(".");
    let qualified = if where_part.is_empty() {
        table.to_string()
    } else {
        format!("{where_part}.{table}")
    };
    let mut out = vec![
        format!("Help me with the {engine} table {qualified}."),
        String::new(),
        format!("Columns ({}):", columns.len()),
    ];
    for (name, kind, nullable, primary) in columns.iter().take(MAX_COLUMNS) {
        out.push(format!(
            "- {name}: {kind}{}{}",
            if *primary { ", primary key" } else { "" },
            if *nullable {
                ", nullable"
            } else {
                ", not null"
            }
        ));
    }
    if columns.len() > MAX_COLUMNS {
        out.push(format!("- … and {} more", columns.len() - MAX_COLUMNS));
    }
    out.extend([
        String::new(),
        "Review this schema against the code in this project: which entities, queries or migrations use it, and what should change or be indexed?".into(),
    ]);
    format!("{}\n", out.join("\n"))
}

/// Builds the service prompt from error or warning rows, or all rows when none are problems.
pub fn format_service_logs(rows: &[(&str, &str)]) -> Vec<String> {
    let problems: Vec<&str> = rows
        .iter()
        .filter(|(level, _)| *level == "error" || *level == "warn")
        .map(|(_, message)| *message)
        .collect();
    let chosen: Vec<&str> = if problems.is_empty() {
        rows.iter().map(|(_, message)| *message).collect()
    } else {
        problems
    };
    chosen
        .iter()
        .map(|line| safe_log_line(line))
        .filter(|line| !line.trim().is_empty())
        .rev()
        .take(MAX_LOG_LINES)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// Formats a service prompt with the same optional request and log wording as Electron.
pub fn format_service_message(
    service: &str,
    port: Option<u16>,
    container: Option<&str>,
    project: Option<&str>,
    request: Option<(&str, &str, u16, Option<f64>)>,
    logs: &[String],
) -> String {
    let target = container.map_or_else(
        || match port {
            Some(port) => format!("the service {service} on port {port}"),
            None => format!("the service {service}"),
        },
        |name| format!("the container {name}"),
    );
    let mut out = vec![format!(
        "Help me debug {target}{}.",
        project.map_or_else(String::new, |name| format!(" in {name}"))
    )];
    if let Some((method, path, status, ms)) = request {
        out.extend([
            String::new(),
            format!(
                "Request: {method} {} returned {status}{}.",
                clip(&one_line(path), 300),
                ms.map_or_else(String::new, |time| format!(" in {} ms", time.round()))
            ),
        ]);
    }
    if !logs.is_empty() {
        out.extend([
            String::new(),
            format!(
                "Last {} log {} (secrets masked):",
                logs.len(),
                if logs.len() == 1 { "line" } else { "lines" }
            ),
            "```".into(),
        ]);
        out.extend(logs.iter().cloned());
        out.push("```".into());
    }
    out.extend([
        String::new(),
        "Find the likely cause in this project, point to the code involved, and suggest a fix."
            .into(),
    ]);
    format!("{}\n", out.join("\n"))
}

/// Formats the profiler's CPU trace summary using Electron's row cap and wording.
pub fn format_cpu_profile(target: &str, hotspots: &[CpuHotspot<'_>]) -> String {
    let mut out = vec![
        format!(
            "Help me speed up {target}. These are the top CPU hot spots from a profiler trace:"
        ),
        String::new(),
    ];
    for (index, spot) in hotspots.iter().take(MAX_PROFILER_ROWS).enumerate() {
        out.push(format!(
            "{}. {}: self {:.1}%, total {:.1}%{}",
            index + 1,
            clip(spot.name, 200),
            spot.self_percent,
            spot.total_percent,
            spot.source
                .map_or_else(String::new, |source| format!(" ({source})"))
        ));
    }
    out.extend([
        String::new(),
        "Find these methods in the project, explain why they are slow, and suggest the changes with the biggest effect.".into(),
    ]);
    format!("{}\n", out.join("\n"))
}

/// Formats a heap comparison using Electron's row cap and wording.
pub fn format_heap_profile(
    target: &str,
    total_delta: Option<i64>,
    growth: &[HeapGrowth<'_>],
) -> String {
    let total = total_delta.map_or_else(String::new, |bytes| {
        format!(
            " The heap changed by {} overall.",
            format_bytes_delta(bytes)
        )
    });
    let mut out = vec![format!(
        "Help me find a memory leak in {target}. Two heap snapshots were compared.{total} The types that grew most:",
    ), String::new()];
    for (index, row) in growth.iter().take(MAX_PROFILER_ROWS).enumerate() {
        out.push(format!(
            "{}. {}: {}, {} objects",
            index + 1,
            clip(row.kind, 200),
            format_bytes_delta(row.size_delta),
            signed_number(row.count_delta)
        ));
    }
    out.extend([
        String::new(),
        "Find where these objects are created and kept alive in this project, and suggest a fix."
            .into(),
    ]);
    format!("{}\n", out.join("\n"))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clip(text: &str, max: usize) -> String {
    let count = text.encode_utf16().count();
    if count <= max {
        text.to_string()
    } else {
        format!("{}…", take_utf16(text, max.saturating_sub(1)))
    }
}

fn safe_log_line(text: &str) -> String {
    let color = ANSI_COLOR.get_or_init(|| Regex::new(r"\x1b\[[0-9;]*m").ok());
    let Some(color) = color else {
        return "[log line omitted because secret masking failed]".to_string();
    };
    let clean = color.replace_all(text.trim_end(), "");
    let clipped = clip(&clean, MAX_LOG_CHARS);
    let Some(masked) = mask_secrets(&clipped) else {
        return "[log line omitted because secret masking failed]".to_string();
    };
    clip(&masked, MAX_LOG_CHARS)
}

fn mask_secrets(text: &str) -> Option<String> {
    let rules = MASK_RULES.get_or_init(|| {
        let forms = [
            (r"\bhttps?://[^\s/@]+:[^\s/@]+@", "https://[masked]@"),
            (r"(?i)\bBearer\s+\S+", "Bearer [masked]"),
            (r"\bBasic\s+[A-Za-z0-9+/=._~-]{8,}", "Basic [masked]"),
            (r#"(?i)\b((?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret)["']?)(\s*[:=]\s*)(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|[^\s"'&,}]+)"#, "$1$2[masked]"),
            (r#"(?i)(--(?:[A-Za-z0-9]+[_-])*(?:token|key|password|passwd|secret))\s+(?:"(?:[^"\\]|\\.)*(?:"|$)|'(?:[^'\\]|\\.)*(?:'|$)|\S+)"#, "$1 [masked]"),
            (r"\bsk-[A-Za-z0-9_-]{16,}", "sk-[masked]"),
            (r"\b[0-9a-fA-F]{24,}\b", "[masked]"),
        ];
        forms
            .into_iter()
            .map(|(pattern, replacement)| {
                Regex::new(pattern).ok().map(|regex| (regex, replacement.to_string()))
            })
            .collect::<Option<Vec<_>>>()
    });
    let mut output = text.to_string();
    for (regex, replacement) in rules.as_ref()? {
        output = regex
            .replace_all(&output, replacement.as_str())
            .into_owned();
    }
    let base64 = BASE64_RUN.get_or_init(|| Regex::new(r"\b[A-Za-z0-9+/]{24,}={0,2}").ok());
    let base64 = base64.as_ref()?;
    output = base64
        .replace_all(&output, |captures: &regex::Captures<'_>| -> String {
            let value = captures.get(0).map_or("", |matched| matched.as_str());
            let has_letter = value.bytes().any(|byte| byte.is_ascii_alphabetic());
            let has_digit = value.bytes().any(|byte| byte.is_ascii_digit());
            if has_letter && has_digit {
                "[masked]".to_string()
            } else {
                value.to_string()
            }
        })
        .into_owned();
    Some(output)
}

fn take_utf16(text: &str, max: usize) -> String {
    let mut output = String::new();
    let mut used = 0;
    for character in text.chars() {
        let width = character.len_utf16();
        if used + width > max {
            break;
        }
        used += width;
        output.push(character);
    }
    output
}

fn format_bytes_delta(bytes: i64) -> String {
    let abs = bytes.unsigned_abs();
    let text = if abs >= 1_048_576 {
        format!(
            "{}.{:01} MB",
            abs / 1_048_576,
            abs % 1_048_576 * 10 / 1_048_576
        )
    } else if abs >= 1024 {
        format!("{}.{:01} KB", abs / 1024, abs % 1024 * 10 / 1024)
    } else {
        format!("{abs} B")
    };
    format!(
        "{}{}",
        if bytes > 0 {
            "+"
        } else if bytes < 0 {
            "-"
        } else {
            ""
        },
        text
    )
}

fn signed_number(value: i64) -> String {
    format!(
        "{}{}",
        if value > 0 {
            "+"
        } else if value < 0 {
            "-"
        } else {
            ""
        },
        value.unsigned_abs()
    )
}
