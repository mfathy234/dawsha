//! Installed agent versions and their latest npm releases for the Settings screen.

use crate::pane::Kind;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const KILL_TIMEOUT: Duration = Duration::from_secs(5);
const REGISTRY_TIMEOUT: Duration = Duration::from_secs(8);
const CACHE_TTL: Duration = Duration::from_secs(30 * 60);
type VersionCache = Mutex<Option<(Instant, Vec<VersionRow>)>>;
static VERSION_CACHE: OnceLock<VersionCache> = OnceLock::new();
const TOOLS: [(&str, &str, &str, Option<&str>); 3] = [
    (
        "Claude Code",
        "DAWSHA_CLAUDE_COMMAND",
        "claude",
        Some("@anthropic-ai/claude-code"),
    ),
    (
        "Codex CLI",
        "DAWSHA_CODEX_COMMAND",
        "codex",
        Some("@openai/codex"),
    ),
    ("Antigravity CLI", "DAWSHA_AGY_COMMAND", "agy", None),
];

/// Installed and latest versions for one agent command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionRow {
    /// Agent name shown in Settings.
    pub name: &'static str,
    /// Installed version, if the command answered.
    pub installed: Option<String>,
    /// Latest registry version, if available.
    pub latest: Option<String>,
    /// Whether the registry version is newer than the installed one.
    pub update_available: bool,
}

/// Results and loading state for the Settings agent version card.
#[derive(Debug, Default)]
pub struct State {
    /// The latest completed version check.
    pub rows: Vec<VersionRow>,
    /// Whether the check is running.
    pub checking: bool,
}

/// Checks installed agent commands and latest npm releases without displaying command output.
pub fn check(force: bool) -> Vec<VersionRow> {
    let cache = VERSION_CACHE.get_or_init(|| Mutex::new(None));
    if !force {
        if let Some((_, rows)) = cache
            .lock()
            .ok()
            .and_then(|cached| {
                cached
                    .as_ref()
                    .map(|(at, rows)| (at.elapsed(), rows.clone()))
            })
            .filter(|(age, _)| *age < CACHE_TTL)
        {
            return rows;
        }
    }
    let rows = check_using(resolve_executable, run_path, registry_version);
    if let Ok(mut cached) = cache.lock() {
        *cached = Some((Instant::now(), rows.clone()));
    }
    rows
}

/// [`check_with_runner`], asking `registry` once for each latest version npm could not give.
pub fn check_using(
    locate: impl FnMut(&str) -> Option<PathBuf>,
    run: impl FnMut(&Path, &[&str]) -> Option<String>,
    mut registry: impl FnMut(&str) -> Option<String>,
) -> Vec<VersionRow> {
    let mut rows = check_with_runner(locate, run);
    for (row, (_, _, _, package)) in rows.iter_mut().zip(TOOLS) {
        if row.latest.is_none() {
            row.latest = package.and_then(&mut registry);
            row.update_available = row
                .installed
                .as_deref()
                .zip(row.latest.as_deref())
                .is_some_and(|(current, newest)| is_newer(newest, current));
        }
    }
    rows
}

/// Checks tool versions through injected executable lookup and command runner, without network access.
pub fn check_with_runner(
    mut locate: impl FnMut(&str) -> Option<PathBuf>,
    mut run: impl FnMut(&Path, &[&str]) -> Option<String>,
) -> Vec<VersionRow> {
    TOOLS
        .iter()
        .map(|(name, override_name, default, package)| {
            let saved = (*default == "agy")
                .then(crate::settings_more::agy_override)
                .flatten();
            let command = saved
                .or_else(|| std::env::var(override_name).ok())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| (*default).to_string());
            let installed = locate(&command)
                .and_then(|path| run(&path, &["--version"]))
                .and_then(|output| parse_version(&output));
            let latest = package
                .and_then(|package| {
                    locate("npm").and_then(|path| run(&path, &["view", package, "version"]))
                })
                .and_then(|output| parse_version(&output));
            let update_available = installed
                .as_deref()
                .zip(latest.as_deref())
                .is_some_and(|(current, newest)| is_newer(newest, current));
            VersionRow {
                name,
                installed,
                latest,
                update_available,
            }
        })
        .collect()
}

/// The agents whose command is not on this computer.
pub fn missing() -> Vec<Kind> {
    [
        (Kind::Claude, "DAWSHA_CLAUDE", "claude"),
        (Kind::Codex, "DAWSHA_CODEX", "codex"),
        (Kind::Antigravity, "DAWSHA_AGY", "agy"),
    ]
    .into_iter()
    .filter(|(kind, variable, default)| {
        let saved = (*kind == Kind::Antigravity)
            .then(crate::settings_more::agy_override)
            .flatten();
        let command = saved
            .or_else(|| std::env::var(variable).ok())
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| (*default).to_string());
        resolve_executable(&command).is_none()
    })
    .map(|(kind, _, _)| kind)
    .collect()
}

fn is_newer(candidate: &str, current: &str) -> bool {
    let Some(candidate) = version_core(candidate) else {
        return false;
    };
    let Some(current) = version_core(current) else {
        return false;
    };
    candidate > current
}

fn version_core(version: &str) -> Option<[u64; 3]> {
    let core = version.split('-').next()?;
    let mut parts = core.split('.');
    let values = [
        parts.next()?.parse::<u64>().ok()?,
        parts.next()?.parse::<u64>().ok()?,
        parts.next()?.parse::<u64>().ok()?,
    ];
    parts.next().is_none().then_some(values)
}

fn registry_version(package: &str) -> Option<String> {
    let encoded = package.replace('/', "%2F");
    let agent = ureq::AgentBuilder::new().timeout(REGISTRY_TIMEOUT).build();
    let response = agent
        .get(&format!("https://registry.npmjs.org/{encoded}/latest"))
        .call()
        .ok()?;
    let body = response.into_string().ok()?;
    let value = serde_json::from_str::<serde_json::Value>(&body).ok()?;
    value.get("version")?.as_str().and_then(parse_version)
}

/// Runs one found program and returns what it printed, or nothing when it fails or takes too long.
pub fn run_path(path: &Path, args: &[&str]) -> Option<String> {
    run_path_within(path, args, CHECK_TIMEOUT)
}

/// [`run_path`] with its own time limit.
pub fn run_path_within(path: &Path, args: &[&str], limit: Duration) -> Option<String> {
    let via_shell = cfg!(windows)
        && path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                matches!(extension.to_ascii_lowercase().as_str(), "cmd" | "bat")
            });
    let mut command = if via_shell {
        shell_command(path, args)?
    } else {
        let mut command = Command::new(path);
        command.args(args);
        command
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < limit => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Ok(None) | Err(_) => {
                end_tree(&mut child);
                return None;
            }
        }
    }
    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(_) => return None,
    };
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Ends the process and everything it started: a `.cmd` leaves its program running when only `cmd.exe` is stopped.
fn end_tree(child: &mut Child) {
    #[cfg(unix)]
    let _ = dawsha_winsafe::end_tree(child.id());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let killer = Command::new("taskkill")
            .args(["/pid", &child.id().to_string(), "/t", "/f"])
            .creation_flags(0x0800_0000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut killer) = killer {
            let started = Instant::now();
            while matches!(killer.try_wait(), Ok(None)) && started.elapsed() < KILL_TIMEOUT {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
    // Already gone when taskkill worked; these then only collect the exit.
    let _ = child.kill();
    let _ = child.wait();
}

/// The `cmd.exe` call for a script. The line is passed as it is: `args` would quote it a second time.
#[cfg(windows)]
fn shell_command(path: &Path, args: &[&str]) -> Option<Command> {
    use std::os::windows::process::CommandExt;
    let script = path.to_str()?;
    // Either character would let the path change what cmd.exe runs.
    if script.contains(['"', '%']) {
        return None;
    }
    let shell = std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into());
    let mut command = Command::new(shell);
    command
        .args(["/d", "/s", "/c"])
        .raw_arg(format!("\"\"{script}\" {}\"", args.join(" ")));
    Some(command)
}

#[cfg(not(windows))]
fn shell_command(_path: &Path, _args: &[&str]) -> Option<Command> {
    None
}

/// Finds the program a command name or path stands for.
pub fn resolve_executable(command: &str) -> Option<PathBuf> {
    let direct = PathBuf::from(command);
    if direct.components().count() > 1 || direct.is_absolute() {
        return executable_candidate(&direct);
    }
    let mut directories: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    if cfg!(windows) {
        for key in ["APPDATA", "LOCALAPPDATA"] {
            if let Some(folder) = std::env::var_os(key) {
                let root = PathBuf::from(folder);
                directories.push(root.join("npm"));
                directories.push(root.join("Programs").join("Claude Code"));
            }
        }
    }
    directories
        .into_iter()
        .find_map(|directory| executable_candidate(&directory.join(command)))
}

fn executable_candidate(path: &Path) -> Option<PathBuf> {
    // npm leaves a shell script without an extension beside its .cmd, which Windows cannot start.
    if cfg!(windows) && path.extension().is_none() {
        return ["exe", "cmd", "bat"]
            .into_iter()
            .map(|extension| path.with_extension(extension))
            .find(|candidate| candidate.is_file());
    }
    path.is_file().then(|| path.to_path_buf())
}

/// Extracts the first semantic version from a version command's output.
pub fn parse_version(output: &str) -> Option<String> {
    output.split_whitespace().find_map(|token| {
        let candidate = token.trim_matches(|character: char| {
            !character.is_ascii_alphanumeric() && character != '.' && character != '-'
        });
        let candidate = candidate.strip_prefix('v').unwrap_or(candidate);
        let (core, prerelease) = candidate
            .split_once('-')
            .map_or((candidate, None), |(core, pre)| (core, Some(pre)));
        let parts = core.split('.').collect::<Vec<_>>();
        let core_valid = parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()));
        let prerelease_valid = prerelease.is_none_or(|pre| {
            !pre.is_empty()
                && pre
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
        });
        (core_valid && prerelease_valid).then(|| candidate.to_string())
    })
}
