//! Live CPU and memory for the processes and containers a view is showing. Sampling follows the view's requests: each request renews a short lease, and a lease that lapses clears everything.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::ServiceResult;
use crate::local_command::{LocalCommands, SystemCommands, DOCKER_HOST};
use crate::patterns::{matches, CONTAINER_ID_LOOSE_RE};
use crate::process_sample::{
    cpu_percent, cpu_time_ms, parse_docker_stats, parse_live_line, LiveContainer, LiveLine,
};

/// How often a watched process is read again.
pub const SAMPLE_MS: i64 = 2000;
/// How long a request keeps sampling going after the last one.
pub const LEASE_MS: i64 = 6000;
/// Most processes or containers a view may watch at once.
pub const MAX_WATCHED: usize = 32;

/// One watched process: memory in megabytes and percent of one core, or `None` before a second reading.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveProcess {
    pub pid: u32,
    pub memory_mb: f64,
    pub cpu: Option<f64>,
}

/// The latest reading of everything watched.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveSnapshot {
    pub at: i64,
    pub processes: Vec<LiveProcess>,
    pub containers: Vec<LiveContainer>,
}

#[derive(Default)]
struct State {
    pids: Vec<u32>,
    containers: Vec<String>,
    snapshot: LiveSnapshot,
    sampled_at: Option<i64>,
    lease_until: Option<i64>,
    totals: HashMap<u32, (f64, i64)>,
}

/// The live sampler with its readers and clock passed in, so tests need no real processes.
pub struct LiveSampler<P, D, C>
where
    P: Fn(&[u32]) -> ServiceResult<Vec<LiveLine>>,
    D: Fn(&[String]) -> ServiceResult<Vec<LiveContainer>>,
    C: Fn() -> i64,
{
    processes: P,
    containers: D,
    now: C,
    state: Mutex<State>,
}

fn distinct<T: PartialEq + Clone>(values: impl Iterator<Item = T>) -> Vec<T> {
    let mut out: Vec<T> = Vec::new();
    for value in values {
        if out.len() >= MAX_WATCHED {
            break;
        }
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

impl<P, D, C> LiveSampler<P, D, C>
where
    P: Fn(&[u32]) -> ServiceResult<Vec<LiveLine>>,
    D: Fn(&[String]) -> ServiceResult<Vec<LiveContainer>>,
    C: Fn() -> i64,
{
    /// Creates a sampler over the given readers and clock.
    pub fn new(processes: P, containers: D, now: C) -> Self {
        Self {
            processes,
            containers,
            now,
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Watches these processes and containers, renews the lease and returns the latest reading. Invalid pids and container ids are dropped.
    pub fn touch(&self, pids: &[u32], containers: &[String]) -> LiveSnapshot {
        let now = (self.now)();
        let mut state = self.lock();
        if state.lease_until.is_some_and(|until| now >= until) {
            clear(&mut state);
        }
        let next_pids = distinct(pids.iter().copied().filter(|pid| *pid > 0));
        let next_containers = distinct(
            containers
                .iter()
                .filter(|id| matches(&CONTAINER_ID_LOOSE_RE, id))
                .cloned(),
        );
        let changed = next_pids != state.pids || next_containers != state.containers;
        state.pids = next_pids;
        state.containers = next_containers;
        state.lease_until = Some(now + LEASE_MS);
        if changed || state.sampled_at.is_none_or(|at| now - at >= SAMPLE_MS) {
            self.sample(&mut state, now);
        }
        state.snapshot.clone()
    }

    fn sample(&self, state: &mut State, now: i64) {
        state.snapshot.at = now;
        state.sampled_at = Some(now);
        if state.pids.is_empty() {
            state.snapshot.processes.clear();
        } else {
            state.snapshot.processes = match (self.processes)(&state.pids) {
                Ok(lines) => lines
                    .iter()
                    .map(|line| self.reading(state, line, now))
                    .collect(),
                Err(_) => Vec::new(),
            };
        }
        state.snapshot.containers = if state.containers.is_empty() {
            Vec::new()
        } else {
            (self.containers)(&state.containers).unwrap_or_default()
        };
    }

    fn reading(&self, state: &mut State, line: &LiveLine, now: i64) -> LiveProcess {
        let before = state.totals.get(&line.pid).copied();
        let cpu = cpu_percent(before, Some(line.cpu_ms), now);
        state.totals.insert(line.pid, (line.cpu_ms, now));
        LiveProcess {
            pid: line.pid,
            memory_mb: (line.memory_kb / 1024.0).round(),
            cpu,
        }
    }

    /// Ends all sampling and forgets the last reading.
    pub fn stop(&self) {
        clear(&mut self.lock());
    }
}

fn clear(state: &mut State) {
    *state = State::default();
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Reads the CPU time and working set of these processes with PowerShell (`pid workingSetKB cpuMs` lines).
pub fn windows_process_reader(pids: &[u32]) -> ServiceResult<Vec<LiveLine>> {
    let ids: Vec<String> = pids.iter().map(u32::to_string).collect();
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue'; Get-Process -Id {} | ForEach-Object {{ \"$($_.Id) $([long]($_.WorkingSet64 / 1KB)) $([long]$_.TotalProcessorTime.TotalMilliseconds)\" }}",
        ids.join(",")
    );
    let args = [
        "-NoProfile".to_string(),
        "-NonInteractive".into(),
        "-Command".into(),
        script,
    ];
    let output = SystemCommands.run("powershell.exe", &args)?;
    Ok(output.lines().filter_map(parse_live_line).collect())
}

/// Reads the CPU time and resident memory of these processes with `ps`.
pub fn posix_process_reader(pids: &[u32]) -> ServiceResult<Vec<LiveLine>> {
    let ids: Vec<String> = pids.iter().map(u32::to_string).collect();
    let args = ["-o", "pid=,rss=,time=", "-p", &ids.join(",")].map(String::from);
    let output = SystemCommands.run("/bin/ps", &args)?;
    Ok(output.lines().filter_map(parse_ps_line).collect())
}

fn parse_ps_line(line: &str) -> Option<LiveLine> {
    let mut fields = line.split_whitespace();
    Some(LiveLine {
        pid: fields.next()?.parse().ok()?,
        memory_kb: fields.next()?.parse().ok()?,
        cpu_ms: cpu_time_ms(fields.next()?)?,
    })
}

/// Reads the memory and CPU of these containers with one `docker stats --no-stream` call.
pub fn docker_container_reader(ids: &[String]) -> ServiceResult<Vec<LiveContainer>> {
    let mut args = vec![
        "--host".to_string(),
        DOCKER_HOST.to_string(),
        "stats".into(),
        "--no-stream".into(),
        "--format".into(),
        "{{.ID}}\t{{.CPUPerc}}\t{{.MemUsage}}".into(),
    ];
    args.extend(ids.iter().cloned());
    let output = SystemCommands.run("docker", &args)?;
    Ok(parse_docker_stats(&output))
}

/// The sampler the app shares: PowerShell or `ps` for processes, Docker for containers, and the system clock.
pub type SystemLiveSampler = LiveSampler<
    fn(&[u32]) -> ServiceResult<Vec<LiveLine>>,
    fn(&[String]) -> ServiceResult<Vec<LiveContainer>>,
    fn() -> i64,
>;

/// The sampler the app shares, reading the real processes and containers.
pub fn system_live_sampler() -> SystemLiveSampler {
    let processes = if cfg!(windows) {
        windows_process_reader
    } else {
        posix_process_reader
    };
    LiveSampler::new(
        processes as fn(&[u32]) -> ServiceResult<Vec<LiveLine>>,
        docker_container_reader as fn(&[String]) -> ServiceResult<Vec<LiveContainer>>,
        now_millis as fn() -> i64,
    )
}
