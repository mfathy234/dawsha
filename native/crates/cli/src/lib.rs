//! Command parsing and the local protocol used by the Dawsha command-line client.

pub mod app_mcp;
pub mod db_mcp;
pub mod factory_mcp;
/// Reusable JSON-RPC stdio transport for mission MCP tools.
pub mod http_mcp;
pub mod knowledge_mcp;
pub mod missions_mcp;
pub mod notes_mcp;
pub mod orchestrator_mcp;
pub mod session_mcp;

use interprocess::local_socket::{prelude::*, GenericNamespaced, ListenerOptions, Stream};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The response used for actions unavailable in the native preview.
pub const PREVIEW_MESSAGE: &str = "This command is not in this preview yet.";

/// The command-line help shown by Dawsha 1.
pub const HELP_TEXT: &str = "Usage: dawsha-native [command]\n\n  open                                   Open Dawsha (default)\n  open <layout> [--replace|--alongside]  Open a saved layout\n  layouts                                List saved layouts\n  . | start <project|path>               Start a session in a project\n      [--agent claude|codex] [--here]\n  resume [project] [--last] [--agent]    Resume an earlier session\n  ls                                     List projects\n  sessions [project]                     List earlier sessions\n  add <path> [--name]                    Add a project\n  update-agents                          Update installed agents\n  agent list|start|prompt|wait|read|close|skill   Let an agent in a Dawsha pane drive other panes (needs Settings > Agent status)\n  http list|envs|run|send|last|runner|mock  Use the HTTP workspace from a verified agent pane\n  --version                              Print the version";

/// A parsed command from the Dawsha 1 CLI grammar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCommand {
    Open,
    OpenLayout {
        name: String,
        mode: Option<String>,
    },
    Layouts,
    Start {
        target: Option<String>,
        path: Option<String>,
        agent: Option<String>,
        here: bool,
    },
    Resume {
        project: Option<String>,
        path: Option<String>,
        last: bool,
        agent: Option<String>,
    },
    Ls,
    Sessions {
        project: Option<String>,
    },
    Add {
        path: String,
        name: Option<String>,
    },
    UpdateAgents,
    Agent,
    Http,
    Missions,
    MissionsTool,
    /// The plan, to-dos, notes, checks, database and facts tools of the calling pane.
    SessionTool,
    /// A tool of the Orchestrator, from the calling pane.
    Orchestrator,
    Help,
    Version,
}

/// A CLI reply with the process exit code and text to print.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    /// Whether the command succeeded.
    pub ok: bool,
    /// The process exit code.
    pub exit: i32,
    /// The text to print.
    pub out: String,
}

/// One request sent from a command process to the running desktop app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    /// Command words supplied by the user.
    pub args: Vec<String>,
    /// The command's working directory.
    pub cwd: String,
    /// Terminal output is read by a person.
    pub tty: Option<bool>,
    /// Per-pane credential supplied to agent commands.
    pub pane: Option<PaneCredential>,
}

/// A pane identifier and secret carried only for authenticated agent commands.
#[derive(Clone, Serialize, Deserialize)]
pub struct PaneCredential {
    /// Pane identifier.
    pub id: String,
    /// Per-launch secret.
    pub token: String,
}

impl std::fmt::Debug for PaneCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneCredential")
            .field("id", &self.id)
            .field("token", &"hidden")
            .finish()
    }
}

/// Maximum serialized request size, matching Dawsha 1's mission request limit.
pub const MAX_REQUEST_BYTES: usize = 512 * 1024;
/// Maximum character count for each pane credential field.
pub const CREDENTIAL_MAX: usize = 200;

/// Returns the native-only local socket name for the current account.
pub fn pipe_name() -> String {
    if let Some(name) = std::env::var_os("DAWSHA_NATIVE_CLI_PIPE") {
        return name.to_string_lossy().into_owned();
    }
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "user".into());
    let safe = user
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_.-".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect::<String>();
    let copy = dawsha_core::portable::root()
        .map(dawsha_core::portable::pipe_suffix)
        .unwrap_or_default();
    format!("dawsha-native-cli-{safe}{copy}")
}

/// Validates the request shape and credential size before a handler sees it.
pub fn validate_request(request: &Request) -> bool {
    request.pane.as_ref().is_none_or(|p| {
        p.id.chars().count() <= CREDENTIAL_MAX && p.token.chars().count() <= CREDENTIAL_MAX
    })
}

/// Connects to the per-user app socket, sending one bounded JSON-lines request.
pub fn send_request(name: &str, request: &Request) -> io::Result<Reply> {
    if !validate_request(request) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The pane credential is too long.",
        ));
    }
    let mut stream = Stream::connect(
        dawsha_core::socket_name::private(name)?.to_ns_name::<GenericNamespaced>()?,
    )?;
    let bytes = serde_json::to_vec(request).map_err(io::Error::other)?;
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "The request is too large.",
        ));
    }
    stream.write_all(&bytes)?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    serde_json::from_str(&line).map_err(io::Error::other)
}

/// How many clients are answered at once; past it a client is told the app is too busy.
pub const MOST_CLIENTS: usize = 64;

/// The pause after a connection that could not be accepted, so a lasting fault does not spin.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

/// Calls `accept` until `handle` says to stop; a failed accept is tried again.
pub fn accept_each<S>(
    mut accept: impl FnMut() -> io::Result<S>,
    mut handle: impl FnMut(S) -> ControlFlow<()>,
) {
    loop {
        let Ok(client) = accept() else {
            std::thread::sleep(ACCEPT_PAUSE);
            continue;
        };
        if handle(client).is_break() {
            return;
        }
    }
}

/// Runs a local socket accept loop and handles one request per client, each client on its own thread so a slow command
/// or a silent client holds up nobody else.
pub fn serve<F>(name: &str, run: F) -> io::Result<()>
where
    F: Fn(Request) -> Reply + Send + Sync + 'static,
{
    accept(listener(name)?, run);
    Ok(())
}

/// As [`serve`] on a thread of its own, returning once the name is this process's alone, or with the
/// reason it is not.
pub fn listen<F>(name: &str, run: F) -> io::Result<()>
where
    F: Fn(Request) -> Reply + Send + Sync + 'static,
{
    let listener = listener(name)?;
    std::thread::spawn(move || accept(listener, run));
    Ok(())
}

fn listener(name: &str) -> io::Result<interprocess::local_socket::Listener> {
    #[cfg(target_os = "macos")]
    let plain = name;
    let name = dawsha_core::socket_name::private(name)?;
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        let socket = std::path::Path::new(dawsha_core::socket_name::ROOT).join(&name);
        let lock = socket.with_file_name(format!("{plain}.lock"));
        dawsha_core::local_socket::listen(&socket, &lock, || {
            let listener = ListenerOptions::new()
                .name(name.as_str().to_ns_name::<GenericNamespaced>()?)
                .create_sync()?;
            std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
            Ok(listener)
        })
    }
    #[cfg(not(target_os = "macos"))]
    ListenerOptions::new()
        .name(name.as_str().to_ns_name::<GenericNamespaced>()?)
        .create_sync()
}

#[cfg(all(test, target_os = "macos"))]
mod socket_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    #[test]
    fn listener_recovers_stale_socket_with_private_mode() {
        let name = format!("dawsha-cli-test-{}", std::process::id());
        let path = std::path::Path::new(dawsha_core::socket_name::ROOT)
            .join(dawsha_core::socket_name::private(&name).unwrap());
        let stale = UnixListener::bind(&path).unwrap();
        drop(stale);
        let live = listener(&name).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            listener(&name).unwrap_err().kind(),
            io::ErrorKind::AddrInUse
        );
        drop(live);
    }
}

fn accept<F>(listener: interprocess::local_socket::Listener, run: F)
where
    F: Fn(Request) -> Reply + Send + Sync + 'static,
{
    let run = Arc::new(run);
    let clients = Arc::new(AtomicUsize::new(0));
    accept_each(
        || listener.accept(),
        |stream| {
            if clients.load(Ordering::SeqCst) >= MOST_CLIENTS {
                send_reply(
                    stream,
                    &refused("dawsha: Dawsha is too busy. Try again in a moment."),
                );
                return ControlFlow::Continue(());
            }
            let slot = Slot::taken(&clients);
            let run = run.clone();
            std::thread::spawn(move || {
                answer(stream, run.as_ref());
                drop(slot);
            });
            ControlFlow::Continue(())
        },
    );
}

/// One of the [`MOST_CLIENTS`] places, given back when the client's thread ends however it ends.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    fn taken(clients: &Arc<AtomicUsize>) -> Self {
        clients.fetch_add(1, Ordering::SeqCst);
        Self(clients.clone())
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn refused(out: &str) -> Reply {
    Reply {
        ok: false,
        exit: 2,
        out: out.into(),
    }
}

fn send_reply(mut stream: Stream, reply: &Reply) {
    let Ok(mut line) = serde_json::to_vec(reply) else {
        return;
    };
    line.push(b'\n');
    // A client that went away has nobody to read its answer.
    let _ = stream.write_all(&line);
}

/// How long a client has to send its whole request; a silent one would keep its place for good.
const REQUEST_TIME: Duration = Duration::from_secs(10);

/// A client's request, given up at `until`.
struct Timed<'a> {
    stream: &'a Stream,
    until: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        #[cfg(windows)]
        {
            let Stream::NamedPipe(pipe) = self.stream;
            if !dawsha_winsafe::pipe::has_data_before(pipe, self.until) {
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
        #[cfg(not(windows))]
        self.stream.set_recv_timeout(Some(
            self.until
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1)),
        ))?;
        let mut stream = self.stream;
        stream.read(buf)
    }
}

fn answer<F: Fn(Request) -> Reply>(stream: Stream, run: &F) {
    let mut bytes = Vec::new();
    let read = {
        let reader = BufReader::new(Timed {
            stream: &stream,
            until: Instant::now() + REQUEST_TIME,
        });
        reader
            .take((MAX_REQUEST_BYTES + 1) as u64)
            .read_until(b'\n', &mut bytes)
    };
    let reply = match read {
        Ok(size) if size > MAX_REQUEST_BYTES => refused("dawsha: request too large."),
        Ok(_) => match serde_json::from_slice::<Request>(&bytes) {
            Ok(request) if validate_request(&request) => run(request),
            _ => refused("dawsha: could not read the request."),
        },
        Err(_) => refused("dawsha: could not read the request."),
    };
    send_reply(stream, &reply);
}

impl Reply {
    /// Creates the preview response for a command the native app cannot execute yet.
    pub fn preview(_command: &str) -> Self {
        Self {
            ok: false,
            exit: 1,
            out: PREVIEW_MESSAGE.to_string(),
        }
    }
}

/// Parses Dawsha 1 command words using the request's working folder for relative paths.
pub fn parse(args: &[String], cwd: &str) -> Result<CliCommand, String> {
    if args.is_empty() {
        return Ok(CliCommand::Open);
    }
    match args[0].as_str() {
        "open" if args.len() == 1 => Ok(CliCommand::Open),
        "open" => parse_open(args),
        "--help" | "-h" | "help" => Ok(CliCommand::Help),
        "--version" | "-v" => Ok(CliCommand::Version),
        "agent" => Ok(CliCommand::Agent),
        "http" => Ok(CliCommand::Http),
        "missions" if args.len() == 1 => Ok(CliCommand::Missions),
        "missions" => Ok(CliCommand::MissionsTool),
        "plan" | "checks" | "notes" | "db" | "knowledge" | "factory" | "app" => {
            Ok(CliCommand::SessionTool)
        }
        "orch" => Ok(CliCommand::Orchestrator),
        "." => parse_start_words(args, Some(cwd.to_string()), None),
        "start" if args.len() == 1 => Err("start needs a project name or a folder.".into()),
        "start" => parse_start(args),
        "resume" => parse_resume(args, cwd),
        "ls" => {
            check_no_args(args)?;
            Ok(CliCommand::Ls)
        }
        "layouts" => {
            check_no_args(args)?;
            Ok(CliCommand::Layouts)
        }
        "sessions" => {
            if args.len() > 2 {
                return Err(format!("Unexpected argument '{}'.", args[2]));
            }
            Ok(CliCommand::Sessions {
                project: args.get(1).cloned(),
            })
        }
        "add" if args.len() < 2 => Err("add needs a folder.".into()),
        "add" => parse_add(args),
        "update-agents" => {
            check_no_args(args)?;
            Ok(CliCommand::UpdateAgents)
        }
        name => Err(format!("Unknown command '{name}'. Run dawsha --help.")),
    }
}

fn parse_start(args: &[String]) -> Result<CliCommand, String> {
    parse_start_words(&args[1..], None, Some(args[1].clone()))
}

fn parse_start_words(
    words: &[String],
    cwd: Option<String>,
    first: Option<String>,
) -> Result<CliCommand, String> {
    let mut target = None;
    let mut agent = None;
    let mut here = false;
    let mut i = 0;
    while i < words.len() {
        match words[i].as_str() {
            "--here" => here = true,
            "--agent" | "--agent=claude" | "--agent=codex" | "--agent=shell" | "--agent=agy" => {
                let value = if words[i] == "--agent" {
                    i += 1;
                    words.get(i).map(String::as_str)
                } else {
                    words[i].split_once('=').map(|(_, v)| v)
                };
                agent = Some(agent_value(value)?);
            }
            a if a.starts_with('-') => return Err(format!("Unknown option '{a}'.")),
            value if target.is_none() => target = Some(value.to_string()),
            value => return Err(format!("Unexpected argument '{value}'.")),
        }
        i += 1;
    }
    let value = target
        .or(first)
        .ok_or_else(|| "start needs a project name or a folder.".to_string())?;
    if cwd.is_some() {
        return Ok(CliCommand::Start {
            target: None,
            path: cwd,
            agent,
            here,
        });
    }
    let path = looks_like_path(&value).then_some(value.clone());
    Ok(CliCommand::Start {
        target: if path.is_none() { Some(value) } else { None },
        path,
        agent,
        here,
    })
}

fn agent_value(value: Option<&str>) -> Result<String, String> {
    match value {
        Some(agent @ ("claude" | "codex" | "shell" | "agy")) => Ok(agent.to_string()),
        Some(value) => Err(format!("Unknown agent '{value}'. Use claude or codex.")),
        None => Err("--agent needs a value.".into()),
    }
}

fn parse_open(args: &[String]) -> Result<CliCommand, String> {
    let mut words = Vec::new();
    let mut mode = None;
    for arg in &args[1..] {
        match arg.as_str() {
            "--replace" => mode = Some("replace"),
            "--alongside" => mode = Some("add"),
            a if a.starts_with('-') => return Err(format!("Unknown option '{a}'.")),
            a => words.push(a),
        }
    }
    if args.iter().any(|a| a == "--replace") && args.iter().any(|a| a == "--alongside") {
        return Err("Use --replace or --alongside, not both.".into());
    }
    if words.is_empty() {
        Ok(CliCommand::Open)
    } else {
        Ok(CliCommand::OpenLayout {
            name: words.join(" "),
            mode: mode.map(str::to_string),
        })
    }
}

fn parse_resume(args: &[String], cwd: &str) -> Result<CliCommand, String> {
    let mut project = None;
    let mut path = Some(cwd.to_string());
    let mut last = false;
    let mut agent = None;
    let mut words = args[1..].iter();
    while let Some(arg) = words.next() {
        match arg.as_str() {
            "--last" => last = true,
            "--agent" => agent = Some(agent_value(words.next().map(String::as_str))?),
            "--agent=claude" => agent = Some("claude".into()),
            "--agent=codex" => agent = Some("codex".into()),
            "--agent=shell" => agent = Some("shell".into()),
            "--agent=agy" => agent = Some("agy".into()),
            a if a.starts_with('-') => return Err(format!("Unknown option '{a}'.")),
            value if project.is_none() => {
                if looks_like_path(value) {
                    path = Some(value.to_string());
                } else {
                    project = Some(value.to_string());
                    path = None;
                }
            }
            value => return Err(format!("Unexpected argument '{value}'.")),
        }
    }
    Ok(CliCommand::Resume {
        project,
        path,
        last,
        agent,
    })
}

fn parse_add(args: &[String]) -> Result<CliCommand, String> {
    let path = args
        .get(1)
        .ok_or_else(|| "add needs a folder.".to_string())?
        .clone();
    let name = if args.len() == 2 {
        None
    } else if args.len() == 4 && args[2] == "--name" {
        Some(args[3].clone())
    } else {
        return Err(format!("Unknown option '{}'.", args[2]));
    };
    Ok(CliCommand::Add { path, name })
}

fn check_no_args(args: &[String]) -> Result<(), String> {
    if args.len() > 1 {
        let a = &args[1];
        if a.starts_with('-') {
            Err(format!("Unknown option '{a}'."))
        } else {
            Err(format!("Unexpected argument '{a}'."))
        }
    } else {
        Ok(())
    }
}

fn looks_like_path(value: &str) -> bool {
    value.starts_with(['.', '~'])
        || value.contains(['/', '\\'])
        || value.chars().nth(1) == Some(':')
}
