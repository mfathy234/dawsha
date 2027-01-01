//! One shared process table: a single read serves the port scanner, the activity badge and the services overview.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::ServiceResult;
use crate::local_command::LocalCommands;
use crate::local_command::SystemCommands;
use crate::process_sample::{
    cpu_percent, parse_posix_table, parse_windows_table, with_program_names, TableRow,
};

/// How long a table read is reused.
pub const TABLE_TTL_MS: i64 = 2000;

/// A table read and the CPU percent of each process since its previous reading.
#[derive(Debug, Clone, PartialEq)]
pub struct TableSnapshot {
    pub at: i64,
    pub rows: Vec<TableRow>,
    pub cpu: HashMap<u32, Option<f64>>,
}

#[derive(Debug, Clone, Copy)]
struct Totals {
    cpu_ms: f64,
    at: i64,
    started_at: Option<i64>,
}

#[derive(Default)]
struct State {
    last: Option<TableSnapshot>,
    previous: HashMap<u32, Totals>,
}

pub(crate) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// The process table with an injectable reader and clock. Reads never overlap, and a repeat inside the time to live reuses the answer.
pub struct ProcessTable<R, C>
where
    R: Fn() -> ServiceResult<Vec<TableRow>>,
    C: Fn() -> i64,
{
    read: R,
    now: C,
    ttl_ms: i64,
    state: Mutex<State>,
}

impl<R, C> ProcessTable<R, C>
where
    R: Fn() -> ServiceResult<Vec<TableRow>>,
    C: Fn() -> i64,
{
    /// Creates a table over `read`, timed by `now`, reusing answers for `ttl_ms`.
    pub fn new(read: R, now: C, ttl_ms: i64) -> Self {
        Self {
            read,
            now,
            ttl_ms,
            state: Mutex::new(State::default()),
        }
    }

    /// The current table. `force` skips the reuse window.
    pub fn get(&self, force: bool) -> ServiceResult<TableSnapshot> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !force {
            if let Some(last) = state
                .last
                .as_ref()
                .filter(|last| (self.now)() - last.at < self.ttl_ms)
            {
                return Ok(last.clone());
            }
        }
        self.scan(&mut state)
    }

    fn scan(&self, state: &mut MutexGuard<'_, State>) -> ServiceResult<TableSnapshot> {
        let rows = (self.read)()?;
        let at = (self.now)();
        let mut cpu = HashMap::new();
        let mut totals = HashMap::new();
        for row in &rows {
            let before = state.previous.get(&row.pid).copied();
            let value = before
                .filter(|b| b.started_at == row.started_at)
                .and_then(|b| cpu_percent(Some((b.cpu_ms, b.at)), row.cpu_ms, at));
            cpu.insert(row.pid, value);
            if let Some(cpu_ms) = row.cpu_ms {
                totals.insert(
                    row.pid,
                    Totals {
                        cpu_ms,
                        at,
                        started_at: row.started_at,
                    },
                );
            }
        }
        state.previous = totals;
        let snapshot = TableSnapshot { at, rows, cpu };
        state.last = Some(snapshot.clone());
        Ok(snapshot)
    }
}

/// A table timed by the system clock with the standard time to live.
pub fn system_process_table<R>(read: R) -> ProcessTable<R, fn() -> i64>
where
    R: Fn() -> ServiceResult<Vec<TableRow>>,
{
    ProcessTable::new(read, now_millis as fn() -> i64, TABLE_TTL_MS)
}

const TABLE_SCRIPT: &str = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; @(Get-CimInstance Win32_Process | ForEach-Object { $c=[string]$_.CommandLine; if($c.Length -gt 300){$c=$c.Substring(0,300)}; [pscustomobject]@{ pid=[int]$_.ProcessId; ppid=[int]$_.ParentProcessId; name=[string]$_.Name; cmd=$c; started=$(if($_.CreationDate){([DateTimeOffset]$_.CreationDate).ToUnixTimeMilliseconds()}else{0}); mem=[double]$_.WorkingSetSize; cpu=[double](([uint64]$_.KernelModeTime + [uint64]$_.UserModeTime) / 10000) } }) | ConvertTo-Json -Compress";

/// Reads the machine's processes with PowerShell on Windows and `ps` elsewhere, through the local command runner.
pub fn read_native_table() -> ServiceResult<Vec<TableRow>> {
    let commands = SystemCommands;
    if cfg!(windows) {
        let args = [
            "-NoProfile".to_string(),
            "-NonInteractive".into(),
            "-Command".into(),
            TABLE_SCRIPT.into(),
        ];
        let output = commands.run("powershell.exe", &args)?;
        return Ok(parse_windows_table(&output));
    }
    let args = [
        "-axo".to_string(),
        "pid=,ppid=,lstart=,rss=,time=,command=".into(),
    ];
    let output = commands.run("/bin/ps", &args)?;
    // A command line does not say where a program path with spaces ends, so the names are read apart.
    let programs = commands.run("/bin/ps", &["-axo".to_string(), "pid=,comm=".into()])?;
    Ok(with_program_names(parse_posix_table(&output), &programs))
}

/// The table type the app shares: platform reader and system clock.
pub type NativeTable = ProcessTable<fn() -> ServiceResult<Vec<TableRow>>, fn() -> i64>;

/// The process table the app shares, read from the platform with the standard time to live.
pub fn native_process_table() -> NativeTable {
    ProcessTable::new(
        read_native_table as fn() -> ServiceResult<Vec<TableRow>>,
        now_millis as fn() -> i64,
        TABLE_TTL_MS,
    )
}
