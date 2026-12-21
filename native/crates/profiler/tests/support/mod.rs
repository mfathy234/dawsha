//! Test support: temp folders and a stub backend that answers from fixture files, so no test starts a real dotnet tool.

#![allow(dead_code)]

use dawsha_profiler::backend::{ProcessRow, ProfilerBackend, ProfilerDetect, RunningTool};
use dawsha_profiler::host::{threaded_parser, TraceParser};
use dawsha_profiler::model::{ProfilerProcess, ProfilerToolName, PROFILER_TOOLS};
use dawsha_profiler::service::ProfilerService;
use regex::Regex;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A temporary folder tree removed when dropped. Its path is canonical.
pub struct TempTree {
    root: PathBuf,
}

impl TempTree {
    /// Creates an empty folder named after this process and a counter.
    pub fn new(label: &str) -> Self {
        let index = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "dawsha-profiler-{label}-{}-{index}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp root");
        Self {
            root: fs::canonicalize(&root).unwrap_or(root),
        }
    }

    /// The canonical path of the tree's root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The path of a file or folder inside the tree.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Writes a file inside the tree.
    pub fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        let mut file = fs::File::create(&path).expect("create file");
        file.write_all(text.as_bytes()).expect("write file");
    }

    /// Copies every file of a fixture folder into the tree at `rel`.
    pub fn copy_fixtures(&self, from: &Path, rel: &str) {
        let target = self.root.join(rel);
        fs::create_dir_all(&target).expect("create fixture target");
        for entry in fs::read_dir(from).expect("read fixtures").flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                fs::copy(entry.path(), target.join(entry.file_name())).expect("copy fixture");
            }
        }
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The folder of the shared profiler fixtures.
pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("profiler")
}

fn read_or_empty(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap_or_default()
}

fn append(path: &Path, text: &str) {
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// A counters run that writes the fixture's counter events a few at a time, the way the real tool grows its file.
struct StubCounters {
    stop: Arc<AtomicBool>,
}

impl RunningTool for StubCounters {
    fn stop(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn kill(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    fn exit_state(&mut self) -> Option<Option<String>> {
        None
    }
}

/// A recording that copies the fixture trace to its file when it stops.
struct StubRecord {
    dir: PathBuf,
    file: PathBuf,
    done: bool,
}

impl RunningTool for StubRecord {
    fn stop(&mut self) -> Result<(), String> {
        if !self.done {
            self.done = true;
            fs::copy(self.dir.join("trace.speedscope.json"), &self.file)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn kill(&mut self) {
        self.done = true;
    }

    fn exit_state(&mut self) -> Option<Option<String>> {
        None
    }
}

/// Answers the machine questions from the files of a stub folder, and logs what it was asked to do.
pub struct StubBackend {
    dir: PathBuf,
    dumps: Mutex<usize>,
}

impl StubBackend {
    /// A stub whose answers and log live in `dir`.
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            dumps: Mutex::new(0),
        }
    }

    fn missing(&self) -> Vec<String> {
        read_or_empty(&self.dir, "missing.txt")
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    }
}

fn counter_event(line: &str) -> String {
    let cells: Vec<&str> = line.split(',').collect();
    let time = cells.first().copied().unwrap_or("");
    let stamp = format!(
        "{}-{}-{}T{}",
        &time[6..10],
        &time[0..2],
        &time[3..5],
        &time[11..]
    );
    let name = cells.get(2).copied().unwrap_or("");
    let value = cells.get(4).copied().unwrap_or("0");
    format!("{{ \"timestamp\": \"{stamp}\", \"provider\": \"System.Runtime\", \"name\": \"{name}\", \"tags\": \"\", \"counterType\": \"Metric\", \"value\": {value} }}")
}

impl ProfilerBackend for StubBackend {
    fn detect(&self) -> ProfilerDetect {
        let missing = self.missing();
        ProfilerDetect {
            dotnet: true,
            tools: PROFILER_TOOLS
                .into_iter()
                .map(|tool| (tool, !missing.iter().any(|name| name == tool.as_str())))
                .collect(),
        }
    }

    fn install(&self, tool: ProfilerToolName) -> Result<(), String> {
        append(
            &self.dir.join("installs.log"),
            &format!("dotnet tool install -g {}\n", tool.as_str()),
        );
        let remaining: Vec<String> = self
            .missing()
            .into_iter()
            .filter(|name| name != tool.as_str())
            .collect();
        fs::write(self.dir.join("missing.txt"), remaining.join("\n"))
            .map_err(|error| error.to_string())
    }

    fn processes(&self) -> Result<Vec<ProfilerProcess>, String> {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(&read_or_empty(&self.dir, "processes.json")).unwrap_or_default();
        Ok(rows
            .iter()
            .filter_map(|row| {
                Some(ProfilerProcess {
                    pid: u32::try_from(row.get("pid")?.as_u64()?).ok()?,
                    name: row.get("name")?.as_str()?.to_owned(),
                    command: row.get("command")?.as_str()?.to_owned(),
                    run: row
                        .get("run")
                        .and_then(|value| value.as_str())
                        .map(str::to_owned),
                    port: row
                        .get("port")
                        .and_then(|value| value.as_u64())
                        .and_then(|port| u16::try_from(port).ok()),
                })
            })
            .collect())
    }

    fn start_counters(&self, _pid: u32, file: &Path) -> Result<Box<dyn RunningTool>, String> {
        append(&self.dir.join("spawned.log"), "counters\n");
        let events: Vec<String> = read_or_empty(&self.dir, "counters.csv")
            .lines()
            .filter(|line| !line.is_empty())
            .skip(1)
            .map(counter_event)
            .collect();
        fs::write(file, "{ \"TargetProcess\": \"stub\", \"Events\": [")
            .map_err(|error| error.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let writer_stop = Arc::clone(&stop);
        let target = file.to_path_buf();
        thread::spawn(move || {
            for chunk in events.chunks(6) {
                if writer_stop.load(Ordering::SeqCst) {
                    return;
                }
                append(&target, &format!("{},", chunk.join(",")));
                thread::sleep(Duration::from_millis(250));
            }
        });
        Ok(Box::new(StubCounters { stop }))
    }

    fn start_record(&self, _pid: u32, file: &Path) -> Result<Box<dyn RunningTool>, String> {
        append(&self.dir.join("spawned.log"), "record\n");
        Ok(Box::new(StubRecord {
            dir: self.dir.clone(),
            file: file.to_path_buf(),
            done: false,
        }))
    }

    fn gcdump(&self, _pid: u32, file: &Path) -> Result<(), String> {
        let mut dumps = self.dumps.lock().map_err(|error| error.to_string())?;
        *dumps += 1;
        fs::write(file, format!("stub gcdump {}", *dumps)).map_err(|error| error.to_string())
    }

    fn report(&self, file: &Path) -> Result<String, String> {
        let text = fs::read_to_string(file).map_err(|error| error.to_string())?;
        let number = Regex::new(r"(\d+)")
            .ok()
            .and_then(|re| re.captures(&text).map(|c| c[1].to_owned()))
            .unwrap_or_else(|| "1".to_owned());
        Ok(read_or_empty(&self.dir, &format!("gcdump-{number}.txt")))
    }
}

/// The parser the service uses in tests: the same threaded reader the app uses.
pub fn parser() -> TraceParser {
    threaded_parser()
}

/// A service over a stub folder and a data folder, with a clock that moves one millisecond per call.
pub fn service_over(stub: &Path, data: &Path) -> ProfilerService {
    let clock = Arc::new(AtomicUsize::new(1_000_000));
    let now: Arc<dyn Fn() -> i64 + Send + Sync> =
        Arc::new(move || i64::try_from(clock.fetch_add(1, Ordering::SeqCst)).unwrap_or(0));
    ProfilerService::new(
        Arc::new(StubBackend::new(stub)),
        data.to_path_buf(),
        now,
        parser(),
    )
}

/// A small process table for the filter tests.
pub fn rows() -> Vec<ProcessRow> {
    vec![
        ProcessRow {
            pid: 18420,
            name: "Shop.Api.exe".to_owned(),
            command: "dotnet Shop.Api.dll".to_owned(),
            run: Some("Shop.Api".to_owned()),
            port: Some(5000),
        },
        ProcessRow {
            pid: 20311,
            name: "dotnet.exe".to_owned(),
            command: "dotnet watch run".to_owned(),
            run: None,
            port: None,
        },
        ProcessRow {
            pid: 500,
            name: "chrome.exe".to_owned(),
            command: "chrome --type=renderer".to_owned(),
            run: None,
            port: None,
        },
    ]
}

/// Waits until a predicate holds or the timeout passes; returns whether it held.
pub fn wait_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    done()
}
