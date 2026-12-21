//! Reads what build tools, Hot Reload and programs print (runParsers.ts): build problems, watch lines, addresses and port moves.

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::model::{BuildProblem, ConfigKind, HotOutcome, HotReloadEvent, Severity};

const MAX_PROBLEMS: usize = 200;
const MAX_LINE: usize = 300;

fn re(cell: &'static OnceLock<Option<Regex>>, pattern: &str) -> Option<&'static Regex> {
    cell.get_or_init(|| Regex::new(pattern).ok()).as_ref()
}

static ANSI: OnceLock<Option<Regex>> = OnceLock::new();
static MSBUILD: OnceLock<Option<Regex>> = OnceLock::new();
static URL_IN_OUTPUT: OnceLock<Option<Regex>> = OnceLock::new();
static PORT_FLAG: OnceLock<Option<Regex>> = OnceLock::new();
static NODE_PORT: OnceLock<Option<Regex>> = OnceLock::new();
static TOOK: OnceLock<Option<Regex>> = OnceLock::new();
static CHANGED: OnceLock<Option<Regex>> = OnceLock::new();
static APPLIED: OnceLock<Option<Regex>> = OnceLock::new();
static CANNOT: OnceLock<Option<Regex>> = OnceLock::new();
static BUILDING: OnceLock<Option<Regex>> = OnceLock::new();
static READY: OnceLock<Option<Regex>> = OnceLock::new();
static WATCH_HEAD: OnceLock<Option<Regex>> = OnceLock::new();
static WATCH_LEAD: OnceLock<Option<Regex>> = OnceLock::new();
static RUN_PREFIX: OnceLock<Option<Regex>> = OnceLock::new();

/// Removes colour and cursor escape codes.
pub fn strip_ansi(value: &str) -> String {
    match re(&ANSI, r"\x1b\[[0-9;]*[A-Za-z]") {
        Some(pattern) => pattern.replace_all(value, "").to_string(),
        None => value.to_string(),
    }
}

/// The problem lines of compiler and MSBuild output, with repo-relative paths. Repeats collapse.
pub fn parse_build_problems(output: &str, root: &str) -> Vec<BuildProblem> {
    let Some(pattern) = re(
        &MSBUILD,
        r"^\s*(?:\d+>)?(.+?)\((\d+)(?:,(\d+))?(?:,\d+,\d+)?\):\s+(error|warning)\s+([A-Za-z]+\d+)\s*:\s*(.*?)(?:\s+\[[^\]]+\])?\s*$",
    ) else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut problems = Vec::new();
    for raw in strip_ansi(output).lines() {
        let Some(found) = pattern.captures(raw) else {
            continue;
        };
        let path = found.get(1).map(|m| m.as_str()).unwrap_or_default();
        let absolute = if Path::new(path).is_absolute() {
            path.to_string()
        } else {
            format!("{}/{}", root.trim_end_matches(['/', '\\']), path)
        };
        let relative = relative_to(root, &absolute);
        let file = if relative.starts_with("..") || Path::new(&relative).is_absolute() {
            absolute.replace('\\', "/")
        } else {
            relative
        };
        let line: usize = found
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(1);
        let column: usize = found
            .get(3)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(1);
        let code = found
            .get(5)
            .map(|m| m.as_str().to_string())
            .unwrap_or_default();
        let key = format!("{file}:{line}:{column}:{code}");
        if !seen.insert(key) {
            continue;
        }
        let severity = if found.get(4).map(|m| m.as_str()) == Some("warning") {
            Severity::Warning
        } else {
            Severity::Error
        };
        let message = found
            .get(6)
            .map(|m| m.as_str().trim().to_string())
            .unwrap_or_default();
        problems.push(BuildProblem {
            file,
            line,
            column,
            severity,
            code,
            message,
        });
        if problems.len() >= MAX_PROBLEMS {
            break;
        }
    }
    problems
}

/// The path of `absolute` relative to `root` with forward slashes; the path unchanged when it is outside.
fn relative_to(root: &str, absolute: &str) -> String {
    let root = root.replace('\\', "/");
    let absolute = absolute.replace('\\', "/");
    let base = root.trim_end_matches('/');
    match absolute.strip_prefix(base) {
        Some(rest) if rest.starts_with('/') => rest.trim_start_matches('/').to_string(),
        _ => absolute,
    }
}

/// What one line of `dotnet watch` output says about Hot Reload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchSignal {
    Changed { file: Option<String> },
    Building,
    Applied { ms: Option<u64> },
    CannotApply { message: String },
    Ready,
}

/// The signal a watch line carries, or None.
pub fn parse_watch_line(line: &str) -> Option<WatchSignal> {
    let cleaned: String = strip_ansi(line)
        .chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { ' ' })
        .collect();
    let text = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let head = re(
        &WATCH_HEAD,
        r"(?i)dotnet watch|Now listening|Application started",
    )?;
    if !head.is_match(&text) {
        return None;
    }
    let applied = re(
        &APPLIED,
        r"(?i)hot reload (?:of changes )?succeeded|changes applied|\bapplied\b.*hot reload",
    )?;
    if applied.is_match(&text) {
        let took = re(&TOOK, r"(?i)\bapplied in (\d+) ?ms")?;
        let ms = took
            .captures(&text)
            .and_then(|found| found.get(1))
            .and_then(|m| m.as_str().parse().ok());
        return Some(WatchSignal::Applied { ms });
    }
    let cannot = re(
        &CANNOT,
        r"(?i)rude edit|unable to apply|cannot be applied|can't be applied|compilation errors|restart(?:ing)? (?:is )?(?:required|needed)",
    )?;
    if cannot.is_match(&text) {
        let lead = re(&WATCH_LEAD, r"(?i)^dotnet watch\s*")?;
        return Some(WatchSignal::CannotApply {
            message: lead.replace(&text, "").to_string(),
        });
    }
    let changed = re(
        &CHANGED,
        r"(?i)file (?:changed|updated|added|modified)\s*:?\s*(.+)$",
    )?;
    if let Some(found) = changed.captures(&text) {
        return Some(WatchSignal::Changed {
            file: found.get(1).map(|m| m.as_str().trim().to_string()),
        });
    }
    if re(&BUILDING, r"(?i)building\.\.\.|\bbuild started\b")?.is_match(&text) {
        return Some(WatchSignal::Building);
    }
    if re(&READY, r"(?i)\bstarted\b|now listening|application started")?.is_match(&text) {
        return Some(WatchSignal::Ready);
    }
    None
}

/// Turns watch lines into Hot Reload events, with the time from the file change to the applied edit.
pub struct WatchTracker {
    app_id: String,
    changed_at: Option<i64>,
    file: Option<String>,
}

impl WatchTracker {
    /// A tracker for one app.
    pub fn new(app_id: &str) -> Self {
        Self {
            app_id: app_id.to_string(),
            changed_at: None,
            file: None,
        }
    }

    /// Reads one line; `now` is the current time in milliseconds.
    pub fn feed(&mut self, line: &str, now: i64) -> Option<HotReloadEvent> {
        match parse_watch_line(line)? {
            WatchSignal::Changed { file } => {
                self.changed_at = Some(now);
                self.file = file;
                None
            }
            WatchSignal::Building => {
                Some(self.event(HotOutcome::Building, "Building your changes", None))
            }
            WatchSignal::Applied { ms } => {
                let measured = ms.or_else(|| self.changed_at.map(|at| (now - at).max(0) as u64));
                let event = HotReloadEvent {
                    app_id: self.app_id.clone(),
                    outcome: HotOutcome::Applied,
                    message: "Changes applied to the running app".to_string(),
                    file: self.file.clone(),
                    ms: measured,
                };
                self.changed_at = None;
                Some(event)
            }
            WatchSignal::CannotApply { message } => {
                Some(self.event(HotOutcome::CannotApply, &message, None))
            }
            WatchSignal::Ready => None,
        }
    }

    fn event(&self, outcome: HotOutcome, message: &str, ms: Option<u64>) -> HotReloadEvent {
        HotReloadEvent {
            app_id: self.app_id.clone(),
            outcome,
            message: message.to_string(),
            file: self.file.clone(),
            ms,
        }
    }
}

/// The first local address a program printed, with 0.0.0.0 shown as localhost.
pub fn url_from_output(output: &str) -> Option<String> {
    let pattern = re(
        &URL_IN_OUTPUT,
        r#"(?i)https?://(?:localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0)(?::\d{2,5})?[^\s"'<>)\]]*"#,
    )?;
    let cleaned = strip_ansi(output);
    let found = pattern.find(&cleaned)?.as_str();
    Some(
        found
            .trim_end_matches(['.', ',', ';'])
            .replace("0.0.0.0", "localhost"),
    )
}

/// The port of an address: explicit, or the scheme's default.
pub fn port_of(url: Option<&str>) -> Option<u16> {
    let url = url?;
    let (scheme, rest) = url.split_once("://")?;
    let authority = rest.split('/').next().unwrap_or_default();
    let explicit = if let Some(after) = authority.strip_prefix('[') {
        after
            .split_once("]:")
            .and_then(|(_, port)| port.parse::<u16>().ok())
    } else {
        authority
            .rsplit_once(':')
            .and_then(|(_, port)| port.parse::<u16>().ok())
    };
    explicit.or(match scheme.to_ascii_lowercase().as_str() {
        "https" => Some(443),
        "http" => Some(80),
        _ => None,
    })
}

/// A configuration moved to another port: the environment, the arguments and the address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortRewrite {
    pub env: Vec<(String, String)>,
    pub args: String,
    pub url: Option<String>,
}

/// Replaces the first `:<digits>` that ends the host part (before a `/` or the end) with the new port.
fn replace_url_port(url: &str, port: u16) -> String {
    let Some(pattern) = re(&PORT_FLAG, r":\d+") else {
        return url.to_string();
    };
    for found in pattern.find_iter(url) {
        let after = url[found.end()..].chars().next();
        if after.is_none() || after == Some('/') {
            return format!("{}:{port}{}", &url[..found.start()], &url[found.end()..]);
        }
    }
    url.to_string()
}

/// Moves a configuration to another port: the address, ASPNETCORE_URLS or PORT, and `--port` for scripts.
pub fn rewrite_port(kind: ConfigKind, url: Option<&str>, args: &str, port: u16) -> PortRewrite {
    let next_url = match url {
        Some(url) => replace_url_port(url, port),
        None => format!("http://localhost:{port}"),
    };
    match kind {
        ConfigKind::Net => PortRewrite {
            env: vec![
                ("ASPNETCORE_URLS".to_string(), next_url.clone()),
                ("DOTNET_URLS".to_string(), next_url.clone()),
            ],
            args: args.to_string(),
            url: Some(next_url),
        },
        ConfigKind::Node => {
            let flag = re(&NODE_PORT, r"--port[ =]\d+");
            let has_flag = flag.is_some_and(|pattern| pattern.is_match(args));
            let next_args = if has_flag {
                flag.map(|pattern| {
                    pattern
                        .replace(args, format!("--port {port}").as_str())
                        .to_string()
                })
                .unwrap_or_else(|| args.to_string())
            } else if re(&RUN_PREFIX, r"^run\b").is_some_and(|pattern| pattern.is_match(args)) {
                format!("{args} -- --port {port}")
            } else {
                args.to_string()
            };
            PortRewrite {
                env: vec![("PORT".to_string(), port.to_string())],
                args: next_args,
                url: Some(next_url),
            }
        }
        _ => PortRewrite {
            env: vec![("PORT".to_string(), port.to_string())],
            args: args.to_string(),
            url: Some(next_url),
        },
    }
}

/// Keeps a line for an error message: stripped of colour codes, the last part, bounded in length.
pub fn tail_line(output: &str) -> String {
    let stripped = strip_ansi(output);
    let last: Vec<&str> = stripped
        .trim()
        .lines()
        .rev()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let joined = last.join(" ");
    joined.chars().take(MAX_LINE).collect()
}
