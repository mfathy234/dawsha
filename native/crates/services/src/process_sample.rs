//! Parsers and maths for the shared process sampler: the process table rows, CPU percentages, live readings and Docker stats.

use std::collections::HashMap;

use chrono::{Local, NaiveDateTime, TimeZone};
use serde_json::Value;

use crate::numeric::{span_to_f64, trunc_to_i64};
use crate::patterns::{
    CONTAINER_ID_LOOSE_RE, CSI_LETTER_RE, DOCKER_PERCENT_RE, DOCKER_USAGE_RE, ELAPSED_TIME_RE,
    LIVE_LINE_RE, PS_TABLE_ROW_RE,
};

/// Most rows read from one process table.
pub const MAX_TABLE_ROWS: usize = 4096;
/// Longest command line kept from a row.
pub const MAX_COMMAND: usize = 300;
const MAX_NAME: usize = 120;

/// One process as the table reads it. `cpu_ms` is total processor time so far; `None` when the platform did not say.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRow {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub command: String,
    pub started_at: Option<i64>,
    pub memory_bytes: f64,
    pub cpu_ms: Option<f64>,
}

/// One row of a live reading, in megabytes and percent of one core.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveContainer {
    pub id: String,
    pub memory_mb: f64,
    pub cpu: Option<f64>,
}

/// The fields of one line of the Windows live sampler.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveLine {
    pub pid: u32,
    pub memory_kb: f64,
    pub cpu_ms: f64,
}

fn leading(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

fn non_negative(value: Option<&Value>) -> Option<f64> {
    value
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn process_id(value: Option<&Value>) -> Option<u32> {
    value
        .and_then(Value::as_u64)
        .and_then(|id| u32::try_from(id).ok())
        .filter(|id| *id > 0)
}

/// Reads the Windows process table JSON (one object per process, cpu in milliseconds). Malformed rows are skipped.
pub fn parse_windows_table(json: &str) -> Vec<TableRow> {
    let Ok(raw) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    let items: Vec<Value> = match raw {
        Value::Array(items) => items,
        other => vec![other],
    };
    let mut rows = Vec::new();
    for item in items {
        let Some(pid) = process_id(item.get("pid")) else {
            continue;
        };
        let Some(ppid) = item
            .get("ppid")
            .and_then(Value::as_u64)
            .and_then(|id| u32::try_from(id).ok())
        else {
            continue;
        };
        let started = non_negative(item.get("started"))
            .filter(|value| *value != 0.0)
            .and_then(trunc_to_i64);
        rows.push(TableRow {
            pid,
            ppid,
            name: item
                .get("name")
                .and_then(Value::as_str)
                .map(|s| leading(s, MAX_NAME))
                .unwrap_or_default(),
            command: item
                .get("cmd")
                .and_then(Value::as_str)
                .map(|s| leading(s, MAX_COMMAND))
                .unwrap_or_default(),
            started_at: started,
            memory_bytes: non_negative(item.get("mem")).unwrap_or(0.0),
            cpu_ms: non_negative(item.get("cpu")),
        });
        if rows.len() >= MAX_TABLE_ROWS {
            break;
        }
    }
    rows
}

/// `ps` CPU time as `[[dd-]hh:]mm:ss` (fractions allowed), in milliseconds.
pub fn cpu_time_ms(text: &str) -> Option<f64> {
    let captures = ELAPSED_TIME_RE.as_ref()?.captures(text)?;
    let field = |index: usize| {
        captures
            .get(index)
            .and_then(|m| m.as_str().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let days = field(1);
    let hours = field(2);
    let minutes = field(3);
    let seconds = field(4);
    Some((((days * 24.0 + hours) * 60.0 + minutes) * 60.0 + seconds) * 1000.0)
}

/// Parses a `ps -axo pid=,ppid=,lstart=,rss=,time=,command=` date such as `Mon Jan  2 15:04:05 2006`, as local time, in milliseconds.
pub fn parse_lstart(text: &str) -> Option<i64> {
    let collapsed: Vec<&str> = text.split_whitespace().collect();
    let naive = NaiveDateTime::parse_from_str(&collapsed.join(" "), "%a %b %d %H:%M:%S %Y").ok()?;
    Local
        .from_local_datetime(&naive)
        .single()
        .map(|local| local.timestamp_millis())
}

/// Reads `ps` rows. Lines that do not match are ignored.
pub fn parse_posix_table(text: &str) -> Vec<TableRow> {
    let Some(pattern) = PS_TABLE_ROW_RE.as_ref() else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for line in text.lines() {
        let Some(captures) = pattern.captures(line) else {
            continue;
        };
        let command = captures[6].trim();
        let command = leading(command, MAX_COMMAND);
        let first = command.split_whitespace().next().unwrap_or_default();
        let Ok(pid) = captures[1].parse::<u32>() else {
            continue;
        };
        rows.push(TableRow {
            pid,
            ppid: captures[2].parse().unwrap_or(0),
            name: first.rsplit('/').next().unwrap_or_default().to_string(),
            command,
            started_at: parse_lstart(&captures[3]),
            memory_bytes: captures[4].parse::<f64>().unwrap_or(0.0) * 1024.0,
            cpu_ms: cpu_time_ms(&captures[5]),
        });
        if rows.len() >= MAX_TABLE_ROWS {
            break;
        }
    }
    rows
}

/// Names the rows after their programs in `ps -axo pid=,comm=` lines. A row without one keeps its name.
pub fn with_program_names(rows: Vec<TableRow>, programs: &str) -> Vec<TableRow> {
    let names: HashMap<u32, &str> = programs
        .lines()
        .filter_map(|line| {
            let (pid, program) = line.trim_start().split_once(' ')?;
            Some((pid.parse().ok()?, program.trim().rsplit('/').next()?))
        })
        .collect();
    rows.into_iter()
        .map(|row| match names.get(&row.pid) {
            Some(name) => TableRow {
                name: leading(name, MAX_NAME),
                ..row
            },
            None => row,
        })
        .collect()
}

/// Percent of one core used between two readings of total processor time. Unknown after a restart or without elapsed time.
pub fn cpu_percent(previous: Option<(f64, i64)>, cpu_ms: Option<f64>, at: i64) -> Option<f64> {
    let (previous_ms, previous_at) = previous?;
    let current = cpu_ms?;
    if at <= previous_at || current < previous_ms {
        return None;
    }
    let elapsed = span_to_f64(at - previous_at)?;
    Some(((current - previous_ms) / elapsed * 1000.0).round() / 10.0)
}

/// Reads one `pid workingSetKB cpuMs` line from the Windows live sampler.
pub fn parse_live_line(line: &str) -> Option<LiveLine> {
    let captures = LIVE_LINE_RE.as_ref()?.captures(line.trim())?;
    Some(LiveLine {
        pid: captures[1].parse().ok()?,
        memory_kb: captures[2].parse().ok()?,
        cpu_ms: captures[3].parse().ok()?,
    })
}

fn unit_megabytes(unit: &str) -> Option<f64> {
    match unit.to_ascii_lowercase().as_str() {
        "b" => Some(1.0 / 1_048_576.0),
        "kb" | "kib" => Some(1.0 / 1024.0),
        "mb" | "mib" => Some(1.0),
        "gb" | "gib" => Some(1024.0),
        "tb" | "tib" => Some(1_048_576.0),
        _ => None,
    }
}

fn docker_memory(usage: &str) -> Option<f64> {
    let captures = DOCKER_USAGE_RE.as_ref()?.captures(usage)?;
    let amount: f64 = captures[1].parse().ok()?;
    Some((amount * unit_megabytes(&captures[2])?).round())
}

fn docker_cpu(cpu: &str) -> Option<f64> {
    DOCKER_PERCENT_RE
        .as_ref()?
        .captures(cpu)
        .and_then(|c| c[1].parse::<f64>().ok())
}

/// Reads `docker stats --format "{{.ID}}\t{{.CPUPerc}}\t{{.MemUsage}}"` lines, dropping terminal escapes first.
pub fn parse_docker_stats(text: &str) -> Vec<LiveContainer> {
    let (Some(escape), Some(id_pattern)) = (CSI_LETTER_RE.as_ref(), CONTAINER_ID_LOOSE_RE.as_ref())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let clean = escape.replace_all(line, "");
        let mut fields = clean.split('\t');
        let id = fields.next().unwrap_or_default();
        if !id_pattern.is_match(id) {
            continue;
        }
        let cpu = fields.next().unwrap_or_default().trim();
        let usage = fields.next().unwrap_or_default();
        out.push(LiveContainer {
            id: id.to_string(),
            memory_mb: docker_memory(usage).unwrap_or(0.0),
            cpu: docker_cpu(cpu),
        });
    }
    out
}
