//! Which processes belong to a terminal: a root process and its descendants that started after it (main/processActivity.ts).

use std::collections::{HashMap, VecDeque};

use crate::error::ServiceResult;
use crate::local_command::{LocalCommands, SystemCommands};
use crate::numeric::trunc_to_i64;
use crate::patterns::{ELAPSED_TIME_RE, PS_ELAPSED_ROW_RE};
use crate::process_sample::TableRow;

const MAX_RECORDS: usize = 4096;
const MAX_PER_ROOT: usize = 128;
const ROOT_START_TOLERANCE_MS: i64 = 60_000;
const MAX_NAME: usize = 120;

/// One process as the activity badge sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessRecord {
    pub pid: u32,
    pub parent_pid: Option<u32>,
    pub name: String,
    pub started_at: Option<i64>,
    pub memory_bytes: f64,
}

/// A terminal's root process and the start time it had when it was recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessRoot {
    pub tab_id: String,
    pub pid: u32,
    pub started_at: i64,
}

/// A process that belongs to a terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessActivity {
    pub tab_id: String,
    pub pid: u32,
    pub name: String,
    pub parent_pid: Option<u32>,
    pub started_at: Option<i64>,
    pub alive: bool,
    pub memory_bytes: f64,
}

/// Converts shared table rows into activity records, keeping the first `MAX_RECORDS` and trimming names.
pub fn records_from_table(rows: &[TableRow]) -> Vec<ProcessRecord> {
    rows.iter()
        .take(MAX_RECORDS)
        .map(|row| ProcessRecord {
            pid: row.pid,
            parent_pid: Some(row.ppid),
            name: row.name.chars().take(MAX_NAME).collect(),
            started_at: row.started_at,
            memory_bytes: row.memory_bytes,
        })
        .collect()
}

/// Milliseconds between the Windows epoch (1601) and the Unix one.
const EPOCH_GAP_MS: i64 = 11_644_473_600_000;

/// The machine's processes for the memory reading. No command line and no environment is read.
pub fn read_memory_records() -> ServiceResult<Vec<ProcessRecord>> {
    if cfg!(windows) {
        let entries = dawsha_winsafe::process_tree::process_snapshot().unwrap_or_default();
        return Ok(entries
            .into_iter()
            .map(|entry| ProcessRecord {
                pid: entry.pid,
                parent_pid: Some(entry.parent_pid),
                name: entry.image,
                started_at: entry
                    .created
                    .and_then(|ticks| i64::try_from(ticks / 10_000).ok())
                    .map(|ms| ms - EPOCH_GAP_MS),
                memory_bytes: dawsha_winsafe::process_tree::working_set(entry.pid)
                    .map_or(0.0, |bytes| bytes as f64),
            })
            .collect());
    }
    let args = ["-axo", "pid=,ppid=,etime=,rss=,comm="].map(String::from);
    let output = SystemCommands.run("ps", &args)?;
    Ok(parse_posix_processes(
        &output,
        crate::process_table::now_millis(),
    ))
}

/// `[[dd-]hh:]mm:ss[.fraction]` as milliseconds, or `None` when minutes or seconds are out of range.
fn elapsed_ms(value: &str) -> Option<f64> {
    let captures = ELAPSED_TIME_RE.as_ref()?.captures(value)?;
    let field = |index: usize| {
        captures
            .get(index)
            .and_then(|m| m.as_str().parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    let (days, hours, minutes, seconds) = (field(1), field(2), field(3), field(4));
    if minutes > 59.0 || seconds >= 60.0 {
        return None;
    }
    Some((((days * 24.0 + hours) * 60.0 + minutes) * 60.0 + seconds) * 1000.0)
}

/// Reads `ps -axo pid=,ppid=,etime=,rss=,comm=` output, turning elapsed time into start times relative to `now`.
pub fn parse_posix_processes(output: &str, now: i64) -> Vec<ProcessRecord> {
    let Some(pattern) = PS_ELAPSED_ROW_RE.as_ref() else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for line in output.lines() {
        let Some(captures) = pattern.captures(line) else {
            continue;
        };
        let Some(elapsed) = elapsed_ms(&captures[3]) else {
            continue;
        };
        records.push(ProcessRecord {
            pid: captures[1].parse().unwrap_or(0),
            parent_pid: captures[2].parse().ok(),
            name: captures[5].chars().take(MAX_NAME).collect(),
            started_at: Some(now - trunc_to_i64(elapsed).unwrap_or(0)),
            memory_bytes: captures[4].parse::<f64>().unwrap_or(0.0) * 1024.0,
        });
        if records.len() >= MAX_RECORDS {
            break;
        }
    }
    records
}

/// The processes under each root, breadth first, limited per root. A root must still be the process it was when recorded.
pub fn select_process_activity(
    roots: &[ProcessRoot],
    records: &[ProcessRecord],
) -> Vec<ProcessActivity> {
    let mut by_pid: HashMap<u32, &ProcessRecord> = HashMap::new();
    let mut order: Vec<&ProcessRecord> = Vec::new();
    for record in records.iter().take(MAX_RECORDS) {
        if by_pid.insert(record.pid, record).is_none() {
            order.push(record);
        }
    }
    let mut children: HashMap<u32, Vec<&ProcessRecord>> = HashMap::new();
    for record in &order {
        if let Some(parent) = record.parent_pid {
            children.entry(parent).or_default().push(record);
        }
    }
    let mut found = Vec::new();
    for root in roots {
        let Some(process) = by_pid.get(&root.pid).copied() else {
            continue;
        };
        let Some(started) = process.started_at else {
            continue;
        };
        if (started - root.started_at).abs() > ROOT_START_TOLERANCE_MS {
            continue;
        }
        collect_descendants(root, process, &children, &mut found);
    }
    found
}

fn collect_descendants(
    root: &ProcessRoot,
    start: &ProcessRecord,
    children: &HashMap<u32, Vec<&ProcessRecord>>,
    found: &mut Vec<ProcessActivity>,
) {
    let mut pending: VecDeque<&ProcessRecord> = VecDeque::from([start]);
    let mut seen: Vec<u32> = Vec::new();
    while let Some(current) = pending.pop_front() {
        if seen.len() >= MAX_PER_ROOT {
            break;
        }
        if seen.contains(&current.pid) {
            continue;
        }
        seen.push(current.pid);
        found.push(ProcessActivity {
            tab_id: root.tab_id.clone(),
            pid: current.pid,
            name: current.name.clone(),
            parent_pid: current.parent_pid,
            started_at: current.started_at,
            alive: true,
            memory_bytes: current.memory_bytes,
        });
        for child in children.get(&current.pid).into_iter().flatten() {
            if let (Some(child_start), Some(parent_start)) = (child.started_at, current.started_at)
            {
                if child_start >= parent_start {
                    pending.push_back(child);
                }
            }
        }
    }
}

/// Activity for the roots, or nothing when the process list cannot be read.
pub fn collect_process_activity<F>(roots: &[ProcessRoot], reader: F) -> Vec<ProcessActivity>
where
    F: FnOnce() -> ServiceResult<Vec<ProcessRecord>>,
{
    if roots.is_empty() {
        return Vec::new();
    }
    match reader() {
        Ok(records) => select_process_activity(roots, &records),
        Err(_) => Vec::new(),
    }
}
