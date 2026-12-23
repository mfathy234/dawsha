//! One window per data folder and supervisor pipe. A second start hands what it was asked to do to
//! the first and ends before it touches the supervisor or the settings. The pipe is held by the
//! first window's process, so it goes away when that process does.

use dawsha_cli::{Reply, Request};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{Duration, Instant};

const ARGUMENTS_MAX: usize = 16;
const ARGUMENT_MAX: usize = 4096;
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const HELLO: &str = "--who";

/// What a start may ask of the window. Never a program to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Bring the window to the front.
    Show,
    MiniWindow,
    /// A new session, in this folder when one is named.
    NewSession(Option<String>),
    Folder(String),
}

/// Whether this process is the window for its data folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    First,
    Second,
    /// Another process holds the name and does not answer; this one must not become a window.
    Unanswered,
}

fn local_folder(text: &str, cwd: &str) -> Option<String> {
    let path = Path::new(text);
    if !dawsha_core::local_path::is_local(path) {
        return None;
    }
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(cwd).join(path)
    };
    crate::restore::usable_folder(&path.to_string_lossy()).filter(|folder| !folder.is_empty())
}

/// Reads arguments that came from outside: a known word or a folder on this computer, nothing else.
pub fn asks(args: &[String], cwd: &str) -> Vec<Ask> {
    if args.iter().any(|arg| arg == "--hidden") {
        return Vec::new();
    }
    let mut asks = vec![Ask::Show];
    for arg in args
        .iter()
        .take(ARGUMENTS_MAX)
        .filter(|arg| arg.len() <= ARGUMENT_MAX && !arg.chars().any(char::is_control))
    {
        if arg == "--mini-window" {
            asks.push(Ask::MiniWindow);
        } else if arg == "--new-session" {
            asks.push(Ask::NewSession(None));
        } else if let Some(named) = arg.strip_prefix("--new-session=") {
            if let Some(folder) = decode(named).and_then(|named| local_folder(&named, cwd)) {
                asks.push(Ask::NewSession(Some(folder)));
            }
        } else if !arg.starts_with('-') {
            if let Some(folder) = local_folder(arg, cwd) {
                asks.push(Ask::Folder(folder));
            }
        }
    }
    asks
}

/// Percent-encodes a folder for a jump list argument, so it holds no space or quote.
pub fn encode(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let pair = [rest.next()?, rest.next()?];
        let pair = std::str::from_utf8(&pair).ok()?;
        bytes.push(u8::from_str_radix(pair, 16).ok()?);
    }
    String::from_utf8(bytes).ok()
}

/// The pipe name of the window that owns this data folder and supervisor pipe.
pub fn pipe_name(data_dir: &Path, supervisor_pipe: &str) -> String {
    let folder = data_dir
        .canonicalize()
        .unwrap_or_else(|_| data_dir.to_path_buf());
    let mut hash = Sha256::new();
    hash.update(folder.to_string_lossy().to_lowercase());
    hash.update([0]);
    hash.update(supervisor_pipe);
    let hex: String = hash
        .finalize()
        .iter()
        .take(12)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("dawsha-native-window-{hex}")
}

/// Takes the name for this process, or hands `args` to the window that has it. `key_file` holds a
/// secret only this user can read, which both sides show each other.
pub fn claim<F>(name: &str, key_file: &Path, args: &[String], cwd: &str, deliver: F) -> Claim
where
    F: Fn(Vec<Ask>) + Clone + Send + Sync + 'static,
{
    let Some(key) = dawsha_supervisor::pane_env::new_pane_token().map(|token| token.hex()) else {
        return Claim::First;
    };
    if listen(name, key_file, &key, deliver.clone()) {
        return Claim::First;
    }
    let deadline = Instant::now() + ANSWER_WITHIN;
    while Instant::now() < deadline {
        if hand_over(name, key_file, args, cwd).is_some() {
            return Claim::Second;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // The holder may have ended while we waited.
    if held(name) || (!listen(name, key_file, &key, deliver) && held(name)) {
        return Claim::Unanswered;
    }
    Claim::First
}

/// Takes the name and leaves the key beside the data for later starts; false when it cannot be taken.
fn listen<F>(name: &str, key_file: &Path, key: &str, deliver: F) -> bool
where
    F: Fn(Vec<Ask>) + Send + Sync + 'static,
{
    let secret = key.to_string();
    let listening = dawsha_cli::listen(name, move |request| {
        let shown = request.pane.as_ref().map(|pane| pane.token.as_str());
        if shown != Some(secret.as_str()) {
            return Reply {
                ok: false,
                exit: 1,
                out: String::new(),
            };
        }
        if request.args.first().map(String::as_str) != Some(HELLO) {
            deliver(asks(&request.args, &request.cwd));
        }
        Reply {
            ok: true,
            exit: 0,
            out: format!("{} {secret}", std::process::id()),
        }
    });
    if listening.is_err() {
        return false;
    }
    if let Some(folder) = key_file.parent() {
        // Without the key a second start cannot reach this window.
        let _ = std::fs::create_dir_all(folder)
            .and_then(|()| dawsha_store::write_atomic(key_file, key.as_bytes()));
    }
    true
}

/// Whether some process has the name. Only "there is no such pipe" says nobody does.
fn held(name: &str) -> bool {
    let request = Request {
        args: vec![HELLO.to_string()],
        cwd: String::new(),
        tty: None,
        pane: None,
    };
    let (answer, answered) = std::sync::mpsc::channel();
    let name = name.to_string();
    std::thread::spawn(move || {
        let _ = answer.send(dawsha_cli::send_request(&name, &request));
    });
    match answered.recv_timeout(Duration::from_secs(1)) {
        Ok(Err(error)) => error.kind() != std::io::ErrorKind::NotFound,
        _ => true,
    }
}

fn hand_over(name: &str, key_file: &Path, args: &[String], cwd: &str) -> Option<()> {
    let key = std::fs::read_to_string(key_file).ok()?;
    let send = |args: Vec<String>| {
        let request = Request {
            args,
            cwd: cwd.to_string(),
            tty: None,
            pane: Some(dawsha_cli::PaneCredential {
                id: String::new(),
                token: key.clone(),
            }),
        };
        let (answer, answered) = std::sync::mpsc::channel();
        let name = name.to_string();
        std::thread::spawn(move || {
            let _ = answer.send(dawsha_cli::send_request(&name, &request));
        });
        answered.recv_timeout(ANSWER_WITHIN).ok()?.ok()
    };
    let hello = send(vec![HELLO.to_string()]).filter(|reply| reply.ok)?;
    let (pid, shown) = hello.out.split_once(' ')?;
    if shown != key {
        return None;
    }
    dawsha_winsafe::allow_foreground(pid.parse().ok()?);
    send(args.to_vec()).filter(|reply| reply.ok)?;
    Some(())
}
