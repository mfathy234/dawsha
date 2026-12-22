//! Installed agent versions and their latest npm releases for the Settings screen.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
const REGISTRY_TIMEOUT: Duration = Duration::from_secs(8);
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
pub fn check() -> Vec<VersionRow> {
    TOOLS
        .iter()
        .map(|(name, override_name, default, package)| {
            let command = std::env::var(override_name)
                .ok()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| (*default).to_string());
            let installed = run(&command, &["--version"]).and_then(|output| parse_version(&output));
            let latest = package.and_then(latest_version);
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

fn latest_version(package: &str) -> Option<String> {
    if let Some(version) =
        run("npm", &["view", package, "version"]).and_then(|out| parse_version(&out))
    {
        return Some(version);
    }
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

fn run(program: &str, args: &[&str]) -> Option<String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < CHECK_TIMEOUT => {
                std::thread::sleep(Duration::from_millis(40));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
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
