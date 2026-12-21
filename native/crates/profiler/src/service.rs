//! Owns the profiler's child processes and files: counters with a lease, recordings, traces and heap snapshots.

use crate::backend::{ProfilerBackend, RunningTool};
use crate::counters::{fold_samples, parse_counter_json, CounterSample};
use crate::gcdump::{diff_heaps, parse_gcdump_report, HeapDiff, HeapReport};
use crate::host::TraceParser;
use crate::model::{
    CounterRead, HeapInfo, OpenTrace, ProfilerProcess, ProfilerStatus, ProfilerToolName,
    RecordingInfo, TraceInfo, PROFILER_TOOLS,
};
use crate::speedscope::{FlameData, FRAME_KIND_LABELS};
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

const COUNTER_LEASE: Duration = Duration::from_secs(10);
const WATCH_STEP: Duration = Duration::from_millis(250);
const KEEP_TRACES: usize = 10;
const KEEP_HEAPS: usize = 10;
const MAX_TRACE_BYTES: u64 = 400 * 1024 * 1024;
const MAX_COUNTER_SAMPLES: usize = 300;
const TAIL_CHUNK: u64 = 1024 * 1024;
const SAFE_NAME: usize = 40;
const MEGABYTE: f64 = 1_048_576.0;

static TRACE_FILE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^trace-(\d+)-([A-Za-z0-9_.-]+)\.speedscope\.json$").ok());
static HEAP_FILE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^heap-(\d+)-(\d+)-([A-Za-z0-9_.-]+)\.report\.txt$").ok());
static TRACE_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^trace-\d+-[A-Za-z0-9_.-]+$").ok());
static HEAP_ID: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^heap-\d+-\d+-[A-Za-z0-9_.-]+$").ok());

/// How an export of a trace is written: the speedscope file as it is, or the hot spots as CSV.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Trace,
    Hot,
}

/// A counter run in progress.
struct CounterRun {
    tool: Box<dyn RunningTool>,
    file: PathBuf,
    offset: u64,
    seq: u64,
    samples: Vec<CounterSample>,
    lease_until: Instant,
    error: Option<String>,
    exited: bool,
    generation: u64,
}

/// A recording in progress.
struct Recording {
    tool: Box<dyn RunningTool>,
    file: PathBuf,
    pid: u32,
    name: String,
    started_at: i64,
}

#[derive(Default)]
struct State {
    counters: Option<CounterRun>,
    generation: u64,
    recording: Option<Recording>,
    reports: HashMap<String, HeapReport>,
    last_opened: Option<(String, FlameData)>,
}

struct Inner {
    backend: Arc<dyn ProfilerBackend>,
    dir: PathBuf,
    now: Arc<dyn Fn() -> i64 + Send + Sync>,
    parser: TraceParser,
    state: Mutex<State>,
}

/// Owns the profiler's child processes. Counters stop with their lease, and nothing is started until a view asks.
#[derive(Clone)]
pub struct ProfilerService {
    inner: Arc<Inner>,
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// A name cut to safe characters for a file name.
pub fn safe_name(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .take(SAFE_NAME)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "app".to_owned()
    } else {
        cleaned
    }
}

fn is_pid(pid: u32) -> bool {
    pid > 4
}

fn captures_of<'t>(
    pattern: &LazyLock<Option<Regex>>,
    text: &'t str,
) -> Option<regex::Captures<'t>> {
    pattern.as_ref()?.captures(text)
}

fn is_trace_id(id: &str) -> bool {
    TRACE_ID.as_ref().is_some_and(|re| re.is_match(id))
}

fn is_heap_id(id: &str) -> bool {
    HEAP_ID.as_ref().is_some_and(|re| re.is_match(id))
}

fn megabytes(bytes: u64) -> f64 {
    (bytes as f64 / MEGABYTE * 10.0).round() / 10.0
}

fn csv_quote(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

fn kind_label(kind: u8) -> &'static str {
    FRAME_KIND_LABELS
        .get(usize::from(kind))
        .copied()
        .unwrap_or("Runtime")
}

impl ProfilerService {
    /// A service that drives `backend`, keeps its files in `dir`, reads the clock through `now` (epoch milliseconds) and parses traces with `parser`.
    pub fn new(
        backend: Arc<dyn ProfilerBackend>,
        dir: PathBuf,
        now: Arc<dyn Fn() -> i64 + Send + Sync>,
        parser: TraceParser,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                backend,
                dir,
                now,
                parser,
                state: Mutex::new(State::default()),
            }),
        }
    }

    fn ensure_dir(&self) -> Result<(), String> {
        fs::create_dir_all(&self.inner.dir).map_err(|error| error.to_string())
    }

    fn now(&self) -> i64 {
        (self.inner.now)()
    }

    /// Which tools are installed, and whether a recording is running.
    pub fn status(&self) -> ProfilerStatus {
        let found = self.inner.backend.detect();
        let mut state = lock(&self.inner.state);
        let recording = self.live_recording(&mut state);
        ProfilerStatus {
            dotnet: found.dotnet,
            tools: PROFILER_TOOLS
                .into_iter()
                .map(|tool| {
                    (
                        tool,
                        found
                            .tools
                            .iter()
                            .any(|(name, works)| *name == tool && *works),
                    )
                })
                .collect(),
            recording,
        }
    }

    /// Drops a recording whose tool has already exited, and describes the one still running.
    fn live_recording(&self, state: &mut State) -> Option<RecordingInfo> {
        if let Some(recording) = state.recording.as_mut() {
            if recording.tool.exit_state().is_some() {
                state.recording = None;
            }
        }
        state.recording.as_ref().map(|recording| RecordingInfo {
            pid: recording.pid,
            started_at: recording.started_at,
            name: recording.name.clone(),
        })
    }

    /// Installs one tool at the pinned version.
    pub fn install(&self, tool: ProfilerToolName) -> Result<(), String> {
        self.inner.backend.install(tool).map_err(|error| {
            if error.is_empty() {
                format!("Could not install {}.", tool.as_str())
            } else {
                error
            }
        })
    }

    /// The .NET processes that can be profiled.
    pub fn processes(&self) -> Result<Vec<ProfilerProcess>, String> {
        self.inner.backend.processes()
    }

    /// Starts the counters of a process. Any counters already running are stopped first.
    pub fn counters_start(&self, pid: u32) -> Result<(), String> {
        if !is_pid(pid) {
            return Err("Pick a running .NET process first.".to_owned());
        }
        self.counters_stop();
        self.ensure_dir()?;
        let file = self.inner.dir.join(format!("counters-{}.json", self.now()));
        let tool = self.inner.backend.start_counters(pid, &file)?;
        let generation = {
            let mut state = lock(&self.inner.state);
            state.generation += 1;
            let generation = state.generation;
            state.counters = Some(CounterRun {
                tool,
                file,
                offset: 0,
                seq: 0,
                samples: Vec::new(),
                lease_until: Instant::now() + COUNTER_LEASE,
                error: None,
                exited: false,
                generation,
            });
            generation
        };
        self.watch_lease(generation);
        Ok(())
    }

    /// Ends counters that nobody has read for a lease period.
    fn watch_lease(&self, generation: u64) {
        let inner = Arc::clone(&self.inner);
        thread::spawn(move || loop {
            thread::sleep(WATCH_STEP);
            let expired = {
                let mut state = lock(&inner.state);
                match state.counters.as_ref() {
                    Some(run) if run.generation == generation => {
                        if Instant::now() >= run.lease_until {
                            state.counters.take()
                        } else {
                            None
                        }
                    }
                    _ => return,
                }
            };
            if let Some(mut run) = expired {
                end_counter_run(&mut run);
                return;
            }
        });
    }

    /// The counter samples after a sequence number the view already has. Reading renews the lease.
    pub fn counters_read(&self, after_seq: u64) -> CounterRead {
        let mut state = lock(&self.inner.state);
        let Some(run) = state.counters.as_mut() else {
            return CounterRead {
                running: false,
                samples: Vec::new(),
                error: None,
            };
        };
        run.lease_until = Instant::now() + COUNTER_LEASE;
        tail(run);
        if !run.exited {
            if let Some(end) = run.tool.exit_state() {
                run.exited = true;
                run.error = end;
            }
        }
        CounterRead {
            running: !run.exited,
            samples: run
                .samples
                .iter()
                .filter(|sample| sample.seq > after_seq)
                .cloned()
                .collect(),
            error: run.error.clone(),
        }
    }

    /// Stops the counters, if they run, and removes their file.
    pub fn counters_stop(&self) {
        let run = lock(&self.inner.state).counters.take();
        if let Some(mut run) = run {
            end_counter_run(&mut run);
        }
    }

    /// Starts a trace recording of a process. Refused while another recording runs.
    pub fn record_start(&self, pid: u32, name: &str) -> Result<(), String> {
        if self.recording_alive() {
            return Err("A recording is already running.".to_owned());
        }
        if !is_pid(pid) {
            return Err("Pick a running .NET process first.".to_owned());
        }
        self.ensure_dir()?;
        let started_at = self.now();
        let file = self.inner.dir.join(format!(
            "trace-{started_at}-{}.speedscope.json",
            safe_name(name)
        ));
        let tool = self.inner.backend.start_record(pid, &file)?;
        lock(&self.inner.state).recording = Some(Recording {
            tool,
            file,
            pid,
            name: name.to_owned(),
            started_at,
        });
        Ok(())
    }

    fn recording_alive(&self) -> bool {
        let mut state = lock(&self.inner.state);
        self.live_recording(&mut state).is_some()
    }

    /// Ends the recording, parses its trace and returns it open.
    pub fn record_stop(&self) -> Result<OpenTrace, String> {
        let recording = lock(&self.inner.state).recording.take();
        let Some(mut recording) = recording else {
            return Err("Nothing is recording.".to_owned());
        };
        recording.tool.stop().map_err(|error| {
            if error.is_empty() {
                "The recording failed.".to_owned()
            } else {
                error
            }
        })?;
        self.prune();
        let id = format!(
            "trace-{}-{}",
            recording.started_at,
            safe_name(&recording.name)
        );
        self.open_trace(&id)
    }

    /// Ends the recording and removes what it wrote.
    pub fn record_cancel(&self) {
        let recording = lock(&self.inner.state).recording.take();
        if let Some(mut recording) = recording {
            recording.tool.kill();
            let _ = fs::remove_file(&recording.file);
        }
    }

    /// The saved traces, newest first, at most the last few.
    pub fn traces(&self) -> Vec<TraceInfo> {
        let _ = self.ensure_dir();
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.inner.dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(found) = captures_of(&TRACE_FILE, &name) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let id = name.trim_end_matches(".speedscope.json").to_owned();
            let stored = self.read_meta(&id);
            out.push(TraceInfo {
                id,
                label: found[2].to_owned(),
                at: found[1].parse::<i64>().unwrap_or(0),
                bytes: meta.len(),
                duration_ms: stored
                    .as_ref()
                    .and_then(|value| value.get("durationMs"))
                    .and_then(|value| value.as_f64()),
                samples: stored
                    .as_ref()
                    .and_then(|value| value.get("samples"))
                    .and_then(|value| value.as_u64()),
            });
        }
        out.sort_by_key(|trace| std::cmp::Reverse(trace.at));
        out.truncate(KEEP_TRACES);
        out
    }

    fn read_meta(&self, id: &str) -> Option<serde_json::Value> {
        let text = fs::read_to_string(self.inner.dir.join(format!("{id}.meta.json"))).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Reads a saved trace and returns it open with its call tree.
    pub fn open_trace(&self, id: &str) -> Result<OpenTrace, String> {
        if !is_trace_id(id) {
            return Err("Unknown trace.".to_owned());
        }
        let file = self.inner.dir.join(format!("{id}.speedscope.json"));
        let meta =
            fs::metadata(&file).map_err(|_| "That trace is no longer on disk.".to_owned())?;
        if meta.len() > MAX_TRACE_BYTES {
            return Err("That trace is larger than 400 MB, too big to open here.".to_owned());
        }
        let flame = (self.inner.parser)(&file)
            .map_err(|error| format!("Could not read the trace: {error}"))?;
        let stored = serde_json::json!({ "durationMs": flame.total_ms, "samples": flame.samples });
        let _ = fs::write(
            self.inner.dir.join(format!("{id}.meta.json")),
            stored.to_string(),
        );
        let trace = TraceInfo {
            id: id.to_owned(),
            label: captures_of(&TRACE_FILE, &format!("{id}.speedscope.json"))
                .map_or_else(|| id.to_owned(), |found| found[2].to_owned()),
            at: captures_of(&TRACE_FILE, &format!("{id}.speedscope.json"))
                .and_then(|found| found[1].parse::<i64>().ok())
                .unwrap_or(0),
            bytes: meta.len(),
            duration_ms: Some(flame.total_ms),
            samples: Some(flame.samples as u64),
        };
        lock(&self.inner.state).last_opened = Some((id.to_owned(), flame.clone()));
        Ok(OpenTrace { trace, flame })
    }

    /// Writes a trace's file, or its hot spots as CSV, to a path the person chose.
    pub fn export_to(&self, id: &str, kind: ExportKind, target: &Path) -> Result<(), String> {
        if !is_trace_id(id) {
            return Err("Unknown trace.".to_owned());
        }
        let file = self.inner.dir.join(format!("{id}.speedscope.json"));
        let wrap = |error: String| format!("Could not export: {error}");
        if kind == ExportKind::Trace {
            fs::copy(&file, target).map_err(|error| wrap(error.to_string()))?;
            return Ok(());
        }
        let cached = lock(&self.inner.state)
            .last_opened
            .as_ref()
            .filter(|(known, _)| known == id)
            .map(|(_, flame)| flame.clone());
        let flame = match cached {
            Some(flame) => flame,
            None => (self.inner.parser)(&file).map_err(wrap)?,
        };
        let mut lines = vec!["Method,Self ms,Total ms,Kind".to_owned()];
        for spot in &flame.hot {
            lines.push(format!(
                "{},{},{},{}",
                csv_quote(&spot.name),
                spot.self_ms,
                spot.total_ms,
                kind_label(spot.kind)
            ));
        }
        fs::write(target, format!("{}\n", lines.join("\n")))
            .map_err(|error| wrap(error.to_string()))
    }

    /// Takes a heap snapshot of a process and keeps its report.
    pub fn heap_take(&self, pid: u32, name: &str) -> Result<HeapInfo, String> {
        if !is_pid(pid) {
            return Err("Pick a running .NET process first.".to_owned());
        }
        self.ensure_dir()?;
        let at = self.now();
        let id = format!("heap-{at}-{pid}-{}", safe_name(name));
        let dump = self.inner.dir.join(format!("{id}.gcdump"));
        self.inner.backend.gcdump(pid, &dump).map_err(|error| {
            if error.is_empty() {
                "dotnet-gcdump could not take a snapshot.".to_owned()
            } else {
                error
            }
        })?;
        let text = self
            .inner
            .backend
            .report(&dump)
            .map_err(|error| format!("Could not read the snapshot: {error}"))?;
        fs::write(self.inner.dir.join(format!("{id}.report.txt")), &text)
            .map_err(|error| format!("Could not read the snapshot: {error}"))?;
        let report = parse_gcdump_report(&text);
        let megabytes = megabytes(report.total_bytes);
        lock(&self.inner.state).reports.insert(id.clone(), report);
        let _ = fs::remove_file(&dump);
        self.prune();
        Ok(HeapInfo {
            id,
            label: name.to_owned(),
            at,
            pid,
            megabytes,
        })
    }

    /// The saved heap snapshots, oldest first, at most the last few.
    pub fn heap_list(&self) -> Vec<HeapInfo> {
        let _ = self.ensure_dir();
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&self.inner.dir) else {
            return out;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(found) = captures_of(&HEAP_FILE, &name) else {
                continue;
            };
            let id = name.trim_end_matches(".report.txt").to_owned();
            let Some(report) = self.report(&id) else {
                continue;
            };
            out.push(HeapInfo {
                id,
                label: found[3].to_owned(),
                at: found[1].parse::<i64>().unwrap_or(0),
                pid: found[2].parse::<u32>().unwrap_or(0),
                megabytes: megabytes(report.total_bytes),
            });
        }
        out.sort_by_key(|heap| heap.at);
        let start = out.len().saturating_sub(KEEP_HEAPS);
        out.split_off(start)
    }

    fn report(&self, id: &str) -> Option<HeapReport> {
        if let Some(cached) = lock(&self.inner.state).reports.get(id) {
            return Some(cached.clone());
        }
        if !is_heap_id(id) {
            return None;
        }
        let text = fs::read_to_string(self.inner.dir.join(format!("{id}.report.txt"))).ok()?;
        let report = parse_gcdump_report(&text);
        lock(&self.inner.state)
            .reports
            .insert(id.to_owned(), report.clone());
        Some(report)
    }

    /// The change between two snapshots.
    pub fn heap_diff(&self, before: &str, after: &str) -> Result<HeapDiff, String> {
        match (self.report(before), self.report(after)) {
            (Some(a), Some(b)) => Ok(diff_heaps(&a, &b)),
            _ => Err("One of the snapshots is no longer on disk.".to_owned()),
        }
    }

    /// Keeps the newest traces and heap snapshots and removes the rest.
    fn prune(&self) {
        let Ok(entries) = fs::read_dir(&self.inner.dir) else {
            return;
        };
        let names: Vec<String> = entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        self.drop_oldest(&names, &TRACE_FILE, KEEP_TRACES, |name| {
            let meta = name.replace(".speedscope.json", ".meta.json");
            let _ = fs::remove_file(self.inner.dir.join(meta));
        });
        self.drop_oldest(&names, &HEAP_FILE, KEEP_HEAPS, |_| {});
    }

    fn drop_oldest(
        &self,
        names: &[String],
        pattern: &LazyLock<Option<Regex>>,
        keep: usize,
        extra: impl Fn(&str),
    ) {
        let mut mine: Vec<(i64, &String)> = names
            .iter()
            .filter_map(|name| {
                captures_of(pattern, name).map(|found| (found[1].parse::<i64>().unwrap_or(0), name))
            })
            .collect();
        mine.sort_by_key(|item| std::cmp::Reverse(item.0));
        for (_, name) in mine.into_iter().skip(keep) {
            let _ = fs::remove_file(self.inner.dir.join(name));
            extra(name);
        }
    }

    /// Stops everything still running: used on quit.
    pub fn close_all(&self) {
        self.counters_stop();
        self.record_cancel();
    }
}

/// Reads the complete events added to the counters file since the last read.
fn tail(run: &mut CounterRun) {
    let Ok(mut handle) = fs::File::open(&run.file) else {
        return;
    };
    let Ok(size) = handle.metadata().map(|meta| meta.len()) else {
        return;
    };
    if size <= run.offset {
        return;
    }
    let wanted = (size - run.offset).min(TAIL_CHUNK);
    let mut buffer = vec![0u8; usize::try_from(wanted).unwrap_or(0)];
    if handle.seek(SeekFrom::Start(run.offset)).is_err() || handle.read_exact(&mut buffer).is_err()
    {
        return;
    }
    let valid = match std::str::from_utf8(&buffer) {
        Ok(text) => text,
        Err(error) => std::str::from_utf8(&buffer[..error.valid_up_to()]).unwrap_or(""),
    };
    let (rows, consumed) = parse_counter_json(valid);
    if consumed == 0 {
        return;
    }
    run.offset += consumed as u64;
    let fresh = fold_samples(&rows, run.seq + 1);
    run.seq += fresh.len() as u64;
    run.samples.extend(fresh);
    let excess = run.samples.len().saturating_sub(MAX_COUNTER_SAMPLES);
    run.samples.drain(..excess);
}

fn end_counter_run(run: &mut CounterRun) {
    run.tool.kill();
    let _ = fs::remove_file(&run.file);
}
