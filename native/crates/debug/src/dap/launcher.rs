//! Starts debug adapters without a shell and connects to them, over their stdio pipes or a TCP port (dap/transport.ts).

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dawsha_services::run_launch::kill_run_tree;
use dawsha_services::ServiceError;

use crate::DebugResult;

/// How long a TCP adapter may take to open its port.
pub const CONNECT_WINDOW: Duration = Duration::from_secs(15);
const CONNECT_POLL: Duration = Duration::from_millis(100);
/// How long an adapter gets to leave on its own before its tree is killed.
pub const GRACE: Duration = Duration::from_millis(1500);
const TAIL_BYTES: usize = 4096;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// How the client talks to an adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportKind {
    /// Over the child's stdin and stdout.
    Stdio,
    /// Over a TCP connection to the port the child opens.
    Tcp,
}

/// How to start a debug adapter. The command runs directly, never through a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterSpec {
    pub transport: TransportKind,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<(String, String)>,
    pub host: Option<String>,
    pub port: Option<u16>,
}

/// Opens a second connection to the same TCP adapter, for js-debug child sessions.
pub type Sibling = Arc<dyn Fn() -> DebugResult<Adapter> + Send + Sync>;

/// One open connection to an adapter.
pub struct Adapter {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    /// Ends the connection; a process is given a moment to leave before its tree is killed.
    pub close: Arc<dyn Fn() + Send + Sync>,
    pub pid: Option<u32>,
    /// The adapter's last few KB of stderr, for failure messages.
    pub tail: Arc<dyn Fn() -> String + Send + Sync>,
    pub sibling: Option<Sibling>,
}

/// Opens adapters. The real one starts processes; tests supply in-process pipes.
pub trait AdapterOpener: Send + Sync {
    /// Starts or connects to the adapter described by `spec`.
    fn open(&self, spec: &AdapterSpec) -> DebugResult<Adapter>;
}

/// Starts real adapter processes.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProcessOpener;

impl AdapterOpener for ProcessOpener {
    fn open(&self, spec: &AdapterSpec) -> DebugResult<Adapter> {
        match spec.transport {
            TransportKind::Stdio => open_stdio(spec),
            TransportKind::Tcp => open_tcp(spec),
        }
    }
}

/// The last `TAIL_BYTES` of a stream, kept on a character boundary.
#[derive(Clone, Default)]
struct Tail(Arc<Mutex<String>>);

impl Tail {
    fn follow<R: Read + Send + 'static>(&self, mut reader: R) {
        let text = Arc::clone(&self.0);
        thread::spawn(move || {
            let mut buffer = [0u8; 1024];
            while let Ok(read) = reader.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                let mut guard = text.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                guard.push_str(&String::from_utf8_lossy(&buffer[..read]));
                keep_tail(&mut guard);
            }
        });
    }

    fn reader(&self) -> Arc<dyn Fn() -> String + Send + Sync> {
        let text = Arc::clone(&self.0);
        Arc::new(move || {
            text.lock()
                .map(|guard| guard.trim().to_string())
                .unwrap_or_default()
        })
    }
}

fn keep_tail(text: &mut String) {
    if text.len() <= TAIL_BYTES {
        return;
    }
    let mut cut = text.len() - TAIL_BYTES;
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    text.drain(..cut);
}

/// Child stdin that can be closed from the outside, which sends the adapter its end-of-input.
struct SharedStdin(Arc<Mutex<Option<ChildStdin>>>);

impl Write for SharedStdin {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        match self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_mut()
        {
            Some(stdin) => stdin.write(buffer),
            None => Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "The debug adapter input is closed.",
            )),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_mut()
        {
            Some(stdin) => stdin.flush(),
            None => Ok(()),
        }
    }
}

fn spawn(spec: &AdapterSpec) -> DebugResult<Child> {
    let mut command = Command::new(&spec.command);
    command
        .args(&spec.args)
        .envs(spec.env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = &spec.cwd {
        command.current_dir(cwd);
    }
    apply_platform_flags(&mut command);
    command
        .spawn()
        .map_err(|error| ServiceError::new(format!("Could not start the debug adapter: {error}")))
}

#[cfg(windows)]
fn apply_platform_flags(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn apply_platform_flags(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

/// Waits for the child to exit in the background and records it.
fn watch_exit(mut child: Child) -> Arc<AtomicBool> {
    let exited = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&exited);
    thread::spawn(move || {
        let _ = child.wait();
        flag.store(true, Ordering::SeqCst);
    });
    exited
}

/// Gives the process a grace period to leave, then kills its tree unless it has already gone.
fn leave_later(pid: u32, exited: Arc<AtomicBool>) {
    thread::spawn(move || {
        thread::sleep(GRACE);
        if !exited.load(Ordering::SeqCst) {
            let _ = kill_run_tree(pid);
        }
    });
}

fn open_stdio(spec: &AdapterSpec) -> DebugResult<Adapter> {
    let mut child = spawn(spec)?;
    let pid = child.id();
    let tail = Tail::default();
    if let Some(stderr) = child.stderr.take() {
        tail.follow(stderr);
    }
    let stdin = Arc::new(Mutex::new(child.stdin.take()));
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ServiceError::new("The debug adapter has no output pipe."))?;
    let exited = watch_exit(child);
    let closer = Arc::clone(&stdin);
    let flag = Arc::clone(&exited);
    let close: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        closer
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();
        leave_later(pid, Arc::clone(&flag));
    });
    Ok(Adapter {
        reader: Box::new(stdout),
        writer: Box::new(SharedStdin(stdin)),
        close,
        pid: Some(pid),
        tail: tail.reader(),
        sibling: None,
    })
}

/// Connects to `host:port`, retrying until the window closes or `gone` says the adapter has stopped.
fn connect_within(host: &str, port: u16, gone: &dyn Fn() -> bool) -> DebugResult<TcpStream> {
    let deadline = Instant::now() + CONNECT_WINDOW;
    loop {
        match TcpStream::connect((host, port)) {
            Ok(socket) => return Ok(socket),
            Err(error) => {
                if gone() || Instant::now() > deadline {
                    return Err(ServiceError::new(format!(
                        "Could not connect to the debug adapter on port {port}: {error}"
                    )));
                }
                thread::sleep(CONNECT_POLL);
            }
        }
    }
}

fn connect_only(host: String, port: u16) -> DebugResult<Adapter> {
    let socket = connect_within(&host, port, &|| false)?;
    socket_adapter(socket, None, Tail::default().reader(), host, port)
}

fn socket_adapter(
    socket: TcpStream,
    child: Option<(u32, Arc<AtomicBool>)>,
    tail: Arc<dyn Fn() -> String + Send + Sync>,
    host: String,
    port: u16,
) -> DebugResult<Adapter> {
    let reader = socket
        .try_clone()
        .map_err(|error| ServiceError::new(error.to_string()))?;
    let control = socket
        .try_clone()
        .map_err(|error| ServiceError::new(error.to_string()))?;
    let pid = child.as_ref().map(|(pid, _)| *pid);
    let close: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = control.shutdown(Shutdown::Both);
        if let Some((pid, exited)) = &child {
            leave_later(*pid, Arc::clone(exited));
        }
    });
    let sibling: Sibling = Arc::new(move || connect_only(host.clone(), port));
    Ok(Adapter {
        reader: Box::new(reader),
        writer: Box::new(socket),
        close,
        pid,
        tail,
        sibling: Some(sibling),
    })
}

fn open_tcp(spec: &AdapterSpec) -> DebugResult<Adapter> {
    let host = spec.host.clone().unwrap_or_else(|| "127.0.0.1".to_string());
    let port = spec.port.unwrap_or(0);
    if spec.command.is_empty() {
        let socket = connect_within(&host, port, &|| false)?;
        return socket_adapter(socket, None, Tail::default().reader(), host, port);
    }
    let mut child = spawn(spec)?;
    let pid = child.id();
    let tail = Tail::default();
    if let Some(stderr) = child.stderr.take() {
        tail.follow(stderr);
    }
    if let Some(stdout) = child.stdout.take() {
        thread::spawn(move || {
            let _ = io::copy(&mut { stdout }, &mut io::sink());
        });
    }
    let exited = watch_exit(child);
    let flag = Arc::clone(&exited);
    let socket = match connect_within(&host, port, &|| flag.load(Ordering::SeqCst)) {
        Ok(socket) => socket,
        Err(error) => {
            let _ = kill_run_tree(pid);
            if exited.load(Ordering::SeqCst) {
                return Err(ServiceError::new(
                    format!(
                        "The debug adapter stopped before it opened a port. {}",
                        tail.reader()()
                    )
                    .trim()
                    .to_string(),
                ));
            }
            return Err(error);
        }
    };
    socket_adapter(socket, Some((pid, exited)), tail.reader(), host, port)
}

/// Opens the adapter described by `spec` with the real process opener.
pub fn open_adapter(spec: &AdapterSpec) -> DebugResult<Adapter> {
    ProcessOpener.open(spec)
}
