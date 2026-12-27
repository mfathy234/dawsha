//! Finds and manages the Cloudflare tunnel process owned by the remote worker.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

const START_TIMEOUT: Duration = Duration::from_secs(20);
/// Cloudflare did not answer with a link. It often does a moment later, so this is worth another try.
pub const NO_LINK: &str =
    "Cloudflare did not give a link. Check the internet connection and try again.";
const MAX_LOG_BYTES: usize = 64 * 1024;

/// Interface used by the remote worker to start, inspect, and stop its tunnel.
pub trait Tunnel: Send {
    /// Starts a tunnel to the given loopback port and returns its public origin.
    fn start(&mut self, port: u16) -> Result<String, String>;
    /// Stops only the child process this tunnel instance started.
    fn stop(&mut self) -> Result<(), String>;
    /// Reports whether the owned tunnel process is still running.
    fn is_running(&mut self) -> bool;
    /// Has Cloudflare email a one-time PIN to this address before the next tunnel's link opens. Empty for none.
    fn set_allowed_email(&mut self, _email: String) {}
}

/// A Cloudflare Quick Tunnel process found on PATH or in a common install folder.
#[derive(Default)]
pub struct CloudflaredTunnel {
    child: Option<Child>,
    allowed_email: String,
    /// Ends the tunnel program when the app ends, also after a crash.
    #[cfg(windows)]
    job: Option<win32job::Job>,
}

impl Tunnel for CloudflaredTunnel {
    fn set_allowed_email(&mut self, email: String) {
        self.allowed_email = email;
    }

    fn start(&mut self, port: u16) -> Result<String, String> {
        if self.child.is_some() {
            return Err("A remote tunnel is already running.".to_owned());
        }
        let executable = find_cloudflared().ok_or_else(|| {
            "Cloudflare Tunnel is not installed. Install cloudflared and try again.".to_owned()
        })?;
        let mut command = Command::new(executable);
        command.args(["tunnel", "--url", &format!("http://127.0.0.1:{port}")]);
        if !self.allowed_email.is_empty() {
            // An older cloudflared refuses the option and exits, so the link never opens without the PIN.
            if !valid_email(&self.allowed_email) {
                return Err("Enter a valid email address for the Cloudflare PIN gate in Remote Access settings, or leave it blank to use Dawsha pairing only.".to_owned());
            }
            command.args(["--allowed-mail", &self.allowed_email]);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .spawn()
            .map_err(|_| "Cloudflare Tunnel could not be started.".to_owned())?;
        #[cfg(windows)]
        {
            self.job = match end_with_app(&child) {
                Ok(job) => Some(job),
                Err(message) => {
                    let _ = terminate(&mut child);
                    return Err(message);
                }
            };
        }
        let (log_sender, log_receiver) = mpsc::sync_channel(16);
        if let Some(stdout) = child.stdout.take() {
            read_output(stdout, log_sender.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            read_output(stderr, log_sender);
        }
        let result = read_tunnel_address(&mut child, &log_receiver);
        match result {
            Ok(origin) => {
                self.child = Some(child);
                Ok(origin)
            }
            Err(message) => match terminate(&mut child) {
                Ok(()) => Err(message),
                Err(stop_message) => Err(format!("{message} {stop_message}")),
            },
        }
    }

    fn stop(&mut self) -> Result<(), String> {
        match self.child.take() {
            Some(mut child) => match terminate(&mut child) {
                Ok(()) => Ok(()),
                Err(message) => {
                    self.child = Some(child);
                    Err(message)
                }
            },
            None => Ok(()),
        }
    }

    fn is_running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| child.try_wait().ok().flatten().is_none())
    }
}

#[cfg(windows)]
fn end_with_app(child: &Child) -> Result<win32job::Job, String> {
    use std::os::windows::io::AsRawHandle;
    let failed = || "Cloudflare Tunnel could not be tied to the app.".to_owned();
    let mut limits = win32job::ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&limits).map_err(|_| failed())?;
    job.assign_process(child.as_raw_handle() as isize)
        .map_err(|_| failed())?;
    Ok(job)
}

/// Whether text is shaped like one email address.
pub fn valid_email(email: &str) -> bool {
    let Some((name, domain)) = email.split_once('@') else {
        return false;
    };
    let dotted = domain
        .split_once('.')
        .is_some_and(|(host, rest)| !host.is_empty() && !rest.is_empty());
    email.len() <= 254
        && !name.is_empty()
        && dotted
        && !domain.contains('@')
        && !email.chars().any(char::is_whitespace)
}

/// The last look for the program: not looked yet, missing or found.
static LOOKED: AtomicU8 = AtomicU8::new(0);

/// Looks for the tunnel program off the window thread, since a folder on PATH can be slow to answer.
pub fn look_for_program() {
    thread::spawn(|| {
        let found = find_cloudflared().is_some();
        LOOKED.store(if found { 2 } else { 1 }, Ordering::Relaxed);
    });
}

/// Whether the last look did not find the tunnel program.
pub fn is_missing() -> bool {
    LOOKED.load(Ordering::Relaxed) == 1
}

fn find_cloudflared() -> Option<PathBuf> {
    let filename = if cfg!(windows) {
        "cloudflared.exe"
    } else {
        "cloudflared"
    };
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join(filename);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    if cfg!(windows) {
        let roots = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"];
        for name in roots {
            if let Some(root) = std::env::var_os(name) {
                let candidate = PathBuf::from(root).join("cloudflared").join(filename);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            for part in ["Microsoft/WinGet/Links", "Microsoft/WindowsApps"] {
                let candidate = PathBuf::from(&local).join(part).join(filename);
                if is_executable(&candidate) {
                    return Some(candidate);
                }
            }
        }
    } else {
        for path in [
            "/opt/homebrew/bin/cloudflared",
            "/usr/local/bin/cloudflared",
            "/usr/bin/cloudflared",
        ] {
            let candidate = PathBuf::from(path);
            if is_executable(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    #[cfg(not(windows))]
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        return path
            .metadata()
            .ok()
            .is_some_and(|metadata| metadata.permissions().mode() & 0o111 != 0);
    }
    #[cfg(windows)]
    {
        path.is_file()
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

fn read_output(mut input: impl Read + Send + 'static, sender: SyncSender<Vec<u8>>) {
    thread::spawn(move || {
        let mut buffer = [0_u8; 2048];
        loop {
            match input.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    // Once the address is found nobody listens; keep reading so that the
                    // program never stalls on a full pipe.
                    let _ = sender.send(buffer.get(..count).unwrap_or_default().to_vec());
                }
            }
        }
    });
}

/// Why the program ended without an address, in words that say what to do. Its own output is never shown.
fn refusal(log: &str) -> &'static str {
    if log.contains("429") {
        "Cloudflare has given out too many links to this network. Wait a few minutes and try again."
    } else if log.contains("api.trycloudflare.com") {
        NO_LINK
    } else {
        "Cloudflare Tunnel stopped before it gave a link. Update cloudflared and try again."
    }
}

fn read_tunnel_address(child: &mut Child, output: &Receiver<Vec<u8>>) -> Result<String, String> {
    let deadline = Instant::now() + START_TIMEOUT;
    let mut log = String::new();
    let mut bytes = 0_usize;
    while Instant::now() < deadline && bytes < MAX_LOG_BYTES {
        match output.recv_timeout(Duration::from_millis(200)) {
            Ok(chunk) => {
                bytes = bytes.saturating_add(chunk.len());
                let bounded = chunk.into_iter().take(MAX_LOG_BYTES.saturating_sub(bytes));
                log.extend(String::from_utf8_lossy(&bounded.collect::<Vec<_>>()).chars());
                if let Some(origin) = parse_tunnel_origin(&log) {
                    return Ok(origin);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(refusal(&log).into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if child.try_wait().ok().flatten().is_some() {
                    return Err(refusal(&log).into());
                }
            }
        }
    }
    Err(NO_LINK.into())
}

/// The address of the new Quick Tunnel in the program's output. The program also prints links to its terms and its
/// guide, and Cloudflare's own `api` address when it fails; none of those is the tunnel.
pub fn parse_tunnel_origin(log: &str) -> Option<String> {
    log.split("https://").skip(1).find_map(|rest| {
        let host = rest
            .chars()
            .take_while(|character| {
                character.is_ascii_alphanumeric() || *character == '-' || *character == '.'
            })
            .collect::<String>()
            .to_ascii_lowercase();
        let name = host.strip_suffix(".trycloudflare.com")?;
        let own = !name.is_empty() && !name.contains('.') && name != "api";
        (own && host.len() <= 253).then(|| format!("https://{host}"))
    })
}

/// Returns the validated hostname from a Cloudflare Quick Tunnel origin.
pub fn tunnel_hostname(origin: &str) -> Option<String> {
    let normalized = parse_tunnel_origin(origin)?;
    normalized.strip_prefix("https://").map(str::to_owned)
}

fn terminate(child: &mut Child) -> Result<(), String> {
    if child.try_wait().ok().flatten().is_some() {
        return Ok(());
    }
    child
        .kill()
        .map_err(|_| "Cloudflare Tunnel could not be stopped.".to_owned())?;
    child
        .wait()
        .map(|_| ())
        .map_err(|_| "Cloudflare Tunnel could not be stopped.".to_owned())
}
