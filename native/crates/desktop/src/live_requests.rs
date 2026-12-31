//! Captures bounded ASP.NET request rows from the verified owner of a local development port.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::thread;
use std::time::{Duration, Instant};

use dawsha_services::dev_ports::DevPort;

const LEASE: Duration = Duration::from_secs(15);
const STOP_GRACE: Duration = Duration::from_secs(2);
const MAX_ROWS: usize = 400;
const EVENT_CAPACITY: usize = 256;
/// The folder name `packaging/build.ps1` and `packaging/installer.nsi` use.
const HELPER_FOLDER: &str = "request-feed";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Returns whether the packaged live request helper is installed with the running program.
pub fn helper_available() -> bool {
    helper_directory().is_some_and(|directory| directory.join("RequestFeed.dll").is_file())
}

/// The bounded rows and connection status for one request feed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// Whether the helper has reported that EventPipe is ready.
    pub active: bool,
    /// Whether the helper has exited or the lease expired.
    pub closed: bool,
    /// The newest request rows, oldest first.
    pub output: String,
    /// Why diagnostics could not start or stop, if an error occurred.
    pub error: Option<String>,
}

/// Returns one validated request row, or `None` for malformed or unrelated input.
pub fn request_line(line: &str, port: u16) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let row_port = value
        .get("port")?
        .as_u64()
        .or_else(|| value.get("port")?.as_str()?.parse::<u64>().ok())?;
    if row_port != u64::from(port) {
        return None;
    }
    let time = value.get("time")?.as_str()?;
    if !valid_time(time) {
        return None;
    }
    let request = value.get("request")?.as_str()?;
    if !valid_request(request) {
        return None;
    }
    let status = value
        .get("status")?
        .as_u64()
        .or_else(|| value.get("status")?.as_str()?.parse::<u64>().ok())?;
    if !(100..=599).contains(&status) {
        return None;
    }
    let severity = if status >= 500 {
        "ERROR"
    } else if status >= 400 {
        "WARN"
    } else {
        "INFO"
    };
    let path = request.split('?').next()?;
    let path = path.chars().take(1050).collect::<String>();
    Some(format!("{time} {severity} {path}  {status}"))
}

/// Whether a command line identifies a .NET runtime or a built .NET application.
pub fn is_dotnet_command(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    let path = lower.contains("\\bin\\debug\\net")
        || lower.contains("/bin/debug/net")
        || lower.contains("\\bin\\release\\net")
        || lower.contains("/bin/release/net");
    let executable = lower
        .strip_prefix('"')
        .and_then(|value| value.split_once('"').map(|(name, _)| name))
        .or_else(|| lower.split_whitespace().next());
    path || executable.is_some_and(|name| {
        let Some(base) = name.rsplit(['\\', '/']).next() else {
            return path;
        };
        base == "dotnet" || base == "dotnet.exe"
    })
}

/// Whether a request-feed lease has passed its last-read deadline.
pub fn lease_expired(lease_until: Instant, now: Instant) -> bool {
    now >= lease_until
}

/// Stops and reaps a child process after its request-feed lease expires.
pub fn stop_child(child: &mut Child) -> Result<(), String> {
    match child.try_wait() {
        Ok(Some(_)) => return Ok(()),
        Ok(None) => {}
        Err(error) => return Err(format!("Could not check the live request helper: {error}")),
    }
    if let Err(kill_error) = child.kill() {
        return match child.try_wait() {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(format!(
                "Could not stop the live request helper: {kill_error}"
            )),
            Err(error) => Err(format!("Could not check the live request helper: {error}")),
        };
    }
    child
        .wait()
        .map(|_| ())
        .map_err(|error| format!("Could not reap the live request helper: {error}"))
}

/// A process-safe manager for one leased live request reader.
pub struct LiveRequests {
    state: Arc<Mutex<State>>,
    generation: AtomicU64,
}

struct State {
    reader: Option<Reader>,
}

struct Reader {
    pid: u32,
    port: u16,
    started_at: i64,
    process: Child,
    stdin: Option<ChildStdin>,
    events: Receiver<String>,
    active: bool,
    closed: bool,
    lines: Vec<String>,
    lease_until: Instant,
}

impl LiveRequests {
    /// Creates a reader manager without starting a process.
    pub fn new() -> Self {
        let state = Arc::new(Mutex::new(State { reader: None }));
        spawn_lease_reaper(Arc::downgrade(&state));
        Self {
            state,
            generation: AtomicU64::new(0),
        }
    }

    /// Starts a new caller generation, invalidating any work from an earlier selection.
    pub fn begin(&self) -> Option<u64> {
        self.generation
            .try_update(Ordering::AcqRel, Ordering::Acquire, |value| {
                value.checked_add(1)
            })
            .ok()
            .and_then(|previous| previous.checked_add(1))
    }

    /// Invalidates pending work before the background stop task runs.
    pub fn cancel(&self) -> Option<u64> {
        self.generation
            .try_update(Ordering::AcqRel, Ordering::Acquire, |value| {
                value.checked_add(1)
            })
            .ok()
            .and_then(|previous| previous.checked_add(1))
    }

    /// The current generation, used to reject work that started before a stop.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    /// Whether this exact process identity already owns the reader.
    pub fn has_reader(&self, ticket: u64, pid: u32, port: u16, started_at: i64) -> bool {
        if self.generation() != ticket {
            return false;
        }
        lock(&self.state).reader.as_ref().is_some_and(|reader| {
            reader.pid == pid && reader.port == port && reader.started_at == started_at
        })
    }

    /// Reads the exact .NET port owner and starts or refreshes its leased request feed.
    pub fn read(
        &self,
        ticket: u64,
        ports: &[DevPort],
        pid: u32,
        port: u16,
        started_at: i64,
    ) -> Snapshot {
        if self.generation.load(Ordering::Acquire) != ticket {
            return unavailable();
        }
        if let Some(snapshot) = self.read_existing(ticket, pid, port, started_at) {
            return snapshot;
        }
        let Some(owner) = verified_owner(ports, pid, port, started_at) else {
            return match self.stop() {
                Ok(()) => unavailable(),
                Err(error) => unavailable_with(error),
            };
        };
        let mut state = lock(&self.state);
        if state.reader.as_ref().is_some_and(|reader| {
            reader.pid != pid || reader.port != port || reader.started_at != started_at
        }) {
            if let Err(error) = stop_reader(&mut state.reader) {
                return unavailable_with(error);
            }
        }
        if state.reader.is_none() {
            match start_reader(owner) {
                Ok(reader) if self.generation.load(Ordering::Acquire) == ticket => {
                    state.reader = Some(reader)
                }
                Ok(reader) => {
                    let mut stale = Some(reader);
                    return match stop_reader(&mut stale) {
                        Ok(()) => unavailable(),
                        Err(error) => unavailable_with(error),
                    };
                }
                Err(error) => return unavailable_with(error),
            }
        }
        let Some(reader) = state.reader.as_mut() else {
            return unavailable();
        };
        reader.lease_until = Instant::now() + LEASE;
        receive_rows(reader);
        match reader.process.try_wait() {
            Ok(Some(_)) => reader.closed = true,
            Err(_) => reader.closed = true,
            Ok(None) => {}
        }
        let mut snapshot = Snapshot {
            active: reader.active && !reader.closed,
            closed: reader.closed,
            output: reader.lines.join("\n"),
            error: None,
        };
        if snapshot.closed {
            snapshot.error = stop_reader(&mut state.reader).err();
        }
        snapshot
    }

    /// Releases the helper process and its pipes.
    pub fn stop(&self) -> Result<(), String> {
        if let Some(ticket) = self.cancel() {
            self.stop_if(ticket)
        } else {
            Err("Could not cancel live HTTP diagnostics.".to_string())
        }
    }

    /// Stops the reader only while it still belongs to the cancelled generation.
    pub fn stop_if(&self, ticket: u64) -> Result<(), String> {
        if self.generation.load(Ordering::Acquire) == ticket {
            stop_reader(&mut lock(&self.state).reader)
        } else {
            Ok(())
        }
    }

    fn read_existing(&self, ticket: u64, pid: u32, port: u16, started_at: i64) -> Option<Snapshot> {
        let mut state = lock(&self.state);
        let reader = state.reader.as_mut()?;
        if reader.pid != pid || reader.port != port || reader.started_at != started_at {
            return None;
        }
        if self.generation.load(Ordering::Acquire) != ticket {
            return Some(unavailable());
        }
        reader.lease_until = Instant::now() + LEASE;
        receive_rows(reader);
        match reader.process.try_wait() {
            Ok(Some(_)) => reader.closed = true,
            Err(_) => reader.closed = true,
            Ok(None) => {}
        }
        let mut snapshot = Snapshot {
            active: reader.active && !reader.closed,
            closed: reader.closed,
            output: reader.lines.join("\n"),
            error: None,
        };
        if snapshot.closed {
            snapshot.error = stop_reader(&mut state.reader).err();
        }
        Some(snapshot)
    }
}

impl Default for LiveRequests {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for LiveRequests {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            eprintln!("Could not stop live HTTP diagnostics: {error}");
        }
    }
}

fn verified_owner(ports: &[DevPort], pid: u32, port: u16, started_at: i64) -> Option<&DevPort> {
    if pid <= 4 || port == 0 || started_at <= 0 {
        return None;
    }
    ports.iter().find(|item| {
        item.pid == pid
            && item.port == port
            && item.started_at == Some(started_at)
            && item.noise.is_none()
            && item.run.is_none()
            && item.tab_id.is_none()
            && is_dotnet_command(&item.command)
    })
}

fn start_reader(owner: &DevPort) -> Result<Reader, String> {
    let directory = helper_directory()
        .ok_or_else(|| "Live requests are not available in this build.".to_string())?;
    let dotnet = resolve_dotnet().ok_or_else(|| "The .NET runtime was not found.".to_string())?;
    let started_at = owner
        .started_at
        .ok_or_else(|| "The service start time is unavailable.".to_string())?;
    let dll = directory.join("RequestFeed.dll");
    let mut command = Command::new(dotnet);
    command
        .arg(dll)
        .arg(owner.pid.to_string())
        .arg(started_at.to_string())
        .current_dir(&directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut process = command
        .spawn()
        .map_err(|_| "Could not start live HTTP diagnostics.".to_string())?;
    let stdin = match process.stdin.take() {
        Some(stdin) => stdin,
        None => {
            return match stop_spawned(process, "Live HTTP diagnostics did not provide input.") {
                Ok(()) => Err("Live HTTP diagnostics did not provide input.".to_string()),
                Err(error) => Err(error),
            };
        }
    };
    let stdout = match process.stdout.take() {
        Some(stdout) => stdout,
        None => {
            return match stop_spawned(process, "Live HTTP diagnostics did not provide output.") {
                Ok(()) => Err("Live HTTP diagnostics did not provide output.".to_string()),
                Err(error) => Err(error),
            };
        }
    };
    let (sender, events) = mpsc::sync_channel(EVENT_CAPACITY);
    let reader_thread = thread::Builder::new()
        .name("dawsha-http-feed".to_string())
        .spawn(move || {
            for line in BufReader::new(stdout).lines() {
                match line {
                    Ok(line) => match sender.try_send(line) {
                        Ok(()) | Err(TrySendError::Full(_)) => {}
                        Err(TrySendError::Disconnected(_)) => break,
                    },
                    _ => break,
                }
            }
        });
    if let Err(error) = reader_thread {
        let reason = format!("Could not read live HTTP diagnostics: {error}");
        return match stop_spawned(process, reason.clone()) {
            Ok(()) => Err(reason),
            Err(error) => Err(error),
        };
    }
    Ok(Reader {
        pid: owner.pid,
        port: owner.port,
        started_at,
        process,
        stdin: Some(stdin),
        events,
        active: false,
        closed: false,
        lines: Vec::new(),
        lease_until: Instant::now() + LEASE,
    })
}

fn stop_spawned(mut process: Child, reason: impl Into<String>) -> Result<(), String> {
    let reason = reason.into();
    match process.kill() {
        Ok(()) => process
            .wait()
            .map(|_| ())
            .map_err(|error| format!("{reason} Could not stop the helper: {error}")),
        Err(kill_error) => match process.try_wait() {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(format!("{reason} Could not stop the helper: {kill_error}")),
            Err(wait_error) => Err(format!("{reason} Could not check the helper: {wait_error}")),
        },
    }
}

fn receive_rows(reader: &mut Reader) {
    loop {
        match reader.events.try_recv() {
            Ok(line) if line == "ready" => reader.active = true,
            Ok(line) => {
                if let Some(row) = request_line(&line, reader.port) {
                    reader.lines.push(row);
                    if reader.lines.len() > MAX_ROWS {
                        reader.lines.remove(0);
                    }
                }
            }
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                reader.closed = true;
                break;
            }
        }
    }
    if lease_expired(reader.lease_until, Instant::now()) {
        reader.closed = true;
    }
}

fn spawn_lease_reaper(state: Weak<Mutex<State>>) {
    let result = thread::Builder::new()
        .name("dawsha-request-feed-lease".to_string())
        .spawn(move || loop {
            thread::sleep(Duration::from_millis(250));
            let Some(state) = state.upgrade() else {
                break;
            };
            let expired = {
                let mut state = lock(&state);
                if state
                    .reader
                    .as_ref()
                    .is_some_and(|reader| lease_expired(reader.lease_until, Instant::now()))
                {
                    state.reader.take()
                } else {
                    None
                }
            };
            if let Some(reader) = expired {
                let mut slot = Some(reader);
                if let Err(error) = stop_reader(&mut slot) {
                    eprintln!("Could not stop expired live HTTP diagnostics: {error}");
                }
            }
        });
    if let Err(error) = result {
        eprintln!("Could not monitor live HTTP diagnostics lease: {error}");
    }
}

fn stop_reader(slot: &mut Option<Reader>) -> Result<(), String> {
    if let Some(reader) = slot.as_mut() {
        reader.stdin.take();
        let until = Instant::now() + STOP_GRACE;
        while Instant::now() < until {
            match reader.process.try_wait() {
                Ok(Some(_)) => {
                    slot.take();
                    return Ok(());
                }
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(error) => return kill_reader(slot, error.to_string()),
            }
        }
        kill_reader(
            slot,
            "Live HTTP diagnostics did not stop in time.".to_string(),
        )
    } else {
        Ok(())
    }
}

fn kill_reader(slot: &mut Option<Reader>, cause: String) -> Result<(), String> {
    let Some(reader) = slot.as_mut() else {
        return Ok(());
    };
    match stop_child(&mut reader.process) {
        Ok(()) => {
            slot.take();
            Ok(())
        }
        Err(error) => Err(format!("{cause} {error}")),
    }
}

fn helper_directory() -> Option<PathBuf> {
    helper_directory_beside(&std::env::current_exe().ok()?)
}

/// The folder the helper is installed in: `request-feed` beside the program, as the installer and the portable zip lay it out.
pub fn helper_directory_beside(program: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    if program.parent()?.ends_with("Contents/MacOS") {
        return Some(program.parent()?.join("../Resources").join(HELPER_FOLDER));
    }
    program.parent().map(|folder| folder.join(HELPER_FOLDER))
}

fn resolve_dotnet() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "dotnet.exe"
    } else {
        "dotnet"
    };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(name))
        .find(|candidate| candidate.is_file())
}

fn valid_time(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 12
        && bytes[2] == b':'
        && bytes[5] == b':'
        && bytes[8] == b'.'
        && bytes
            .iter()
            .enumerate()
            .all(|(index, byte)| matches!(index, 2 | 5 | 8) || byte.is_ascii_digit())
}

fn valid_request(value: &str) -> bool {
    let Some((method, path)) = value.split_once(" /") else {
        return false;
    };
    !method.is_empty()
        && method
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch == '-')
        && !path.contains(['\r', '\n'])
}

fn unavailable() -> Snapshot {
    Snapshot {
        active: false,
        closed: true,
        output: String::new(),
        error: None,
    }
}

fn unavailable_with(error: String) -> Snapshot {
    Snapshot {
        active: false,
        closed: true,
        output: String::new(),
        error: Some(error),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
