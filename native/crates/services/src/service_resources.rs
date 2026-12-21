//! Containers, environment key names and process metrics for the services panel (main/serviceResources.ts, shared/serviceResources.ts).

use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::error::{ServiceError, ServiceResult};
use crate::local_command::{LocalCommands, DOCKER_HOST};
use crate::patterns::{CONTAINER_ID_RE, DOTENV_LINE_RE, ENV_FILE_NAME_RE};

/// Largest environment file read, in bytes.
pub const MAX_CONFIG_BYTES: u64 = 512 * 1024;
/// Most keys read from one environment file.
pub const MAX_CONFIG_ENTRIES: usize = 5000;
const MAX_ENV_FILES: usize = 32;
const LOG_TAIL_BYTES: usize = 131_072;
/// The maximum number of lines retained by a live container log.
pub const CONTAINER_LOG_ROWS: usize = 2000;
const CONTAINER_FORMAT: &str = "{{.ID}}\t{{.Names}}\t{{.Image}}\t{{.State}}\t{{.Ports}}";
const WINDOWS_METRICS: &str = "$ErrorActionPreference = 'Stop'\nGet-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object {\n  \"$($_.IDProcess) $([long]($_.WorkingSet / 1024)) $($_.PercentProcessorTime)\"\n}";

/// A local container as the panel shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub ports: String,
}

/// The variable names of one `.env` file in the project root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvironmentFile {
    pub file: String,
    pub keys: Vec<String>,
}

/// One process's memory and CPU.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcessMetric {
    pub pid: u32,
    pub memory_mb: f64,
    pub cpu: Option<f64>,
}

/// Everything the services panel shows for the machine and the selected project.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ServiceResources {
    pub containers: Vec<Container>,
    pub docker_error: Option<String>,
    pub environments: Vec<EnvironmentFile>,
    pub env_error: Option<String>,
    pub processes: Vec<ProcessMetric>,
}

/// Lists processes. The default source runs a platform command; tests and the sampler provide their own.
pub trait ProcessSource {
    /// The current processes, or an error when they cannot be listed.
    fn processes(&self) -> ServiceResult<Vec<ProcessMetric>>;
}

/// Reads processes by running PowerShell on Windows or `ps` elsewhere.
pub struct CommandProcesses<'a> {
    pub commands: &'a dyn LocalCommands,
}

impl ProcessSource for CommandProcesses<'_> {
    fn processes(&self) -> ServiceResult<Vec<ProcessMetric>> {
        let output = if cfg!(windows) {
            self.commands.run(
                "powershell.exe",
                &[
                    "-NoProfile".into(),
                    "-NonInteractive".into(),
                    "-Command".into(),
                    WINDOWS_METRICS.into(),
                ],
            )?
        } else {
            self.commands
                .run("ps", &["-axo".into(), "pid=,rss=,pcpu=".into()])?
        };
        Ok(parse_process_lines(&output))
    }
}

/// Parses `pid resident-KiB percent-CPU` lines. Anything that is not a positive pid with a sane size is skipped.
pub fn parse_process_lines(output: &str) -> Vec<ProcessMetric> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let pid: u32 = parts.next()?.parse().ok()?;
            let rss: f64 = parts.next()?.parse().ok()?;
            let cpu: Option<f64> = parts.next().and_then(|value| value.parse::<f64>().ok());
            if pid == 0 || !rss.is_finite() || rss < 0.0 {
                return None;
            }
            Some(ProcessMetric {
                pid,
                memory_mb: (rss / 1024.0).round(),
                cpu: cpu.filter(|value| value.is_finite() && *value >= 0.0),
            })
        })
        .collect()
}

/// Lists local containers. A failure is reported as a sentence and never includes the command's own error text.
pub fn list_containers(commands: &dyn LocalCommands) -> (Vec<Container>, Option<String>) {
    let args = [
        "--host".to_string(),
        DOCKER_HOST.to_string(),
        "ps".into(),
        "--format".into(),
        CONTAINER_FORMAT.into(),
    ];
    match commands.run("docker", &args) {
        Ok(output) => (parse_containers(&output), None),
        Err(_) => (
            Vec::new(),
            Some(
                "Could not list local containers. Check that Docker is installed and running."
                    .to_string(),
            ),
        ),
    }
}

/// Parses the tab-separated `docker ps` rows, skipping any row with a missing field.
pub fn parse_containers(output: &str) -> Vec<Container> {
    output
        .split('\n')
        .map(|line| line.trim_end_matches('\r'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let id = fields.next().unwrap_or_default();
            let name = fields.next().unwrap_or_default();
            let image = fields.next().unwrap_or_default();
            let state = fields.next().unwrap_or_default();
            let ports = fields.next().unwrap_or_default();
            (!id.is_empty() && !name.is_empty() && !image.is_empty() && !state.is_empty()).then(
                || Container {
                    id: id.into(),
                    name: name.into(),
                    image: image.into(),
                    state: state.into(),
                    ports: ports.into(),
                },
            )
        })
        .collect()
}

/// The recent log of a local container, or a sentence when the id is not a container id or Docker cannot read it.
pub fn read_container_log(commands: &dyn LocalCommands, id: &str) -> Result<String, ServiceError> {
    let valid = CONTAINER_ID_RE
        .as_ref()
        .ok_or_else(|| ServiceError::new("Select a local container."))?;
    if !valid.is_match(id) {
        return Err(ServiceError::new("Select a local container."));
    }
    let args = [
        "--host".to_string(),
        DOCKER_HOST.to_string(),
        "logs".into(),
        "--timestamps".into(),
        "--tail".into(),
        "250".into(),
        id.into(),
    ];
    let output = commands.run("docker", &args).map_err(|_| {
        ServiceError::new(
            "Docker logs unavailable. Refresh containers or check the logging driver.",
        )
    })?;
    Ok(tail_chars(&output, LOG_TAIL_BYTES))
}

/// Starts following one local container's timestamped log lines until `stop` is set.
pub fn follow_container_log(
    commands: &dyn LocalCommands,
    id: &str,
    stop: &AtomicBool,
    line: &mut dyn FnMut(String),
) -> Result<(), ServiceError> {
    let valid = CONTAINER_ID_RE
        .as_ref()
        .ok_or_else(|| ServiceError::new("Select a local container."))?;
    if !valid.is_match(id) {
        return Err(ServiceError::new("Select a local container."));
    }
    let args = [
        "--host",
        DOCKER_HOST,
        "logs",
        "--timestamps",
        "--tail",
        "250",
        "--follow",
        id,
    ]
    .into_iter()
    .map(str::to_string)
    .collect::<Vec<_>>();
    commands.follow("docker", &args, stop, line).map_err(|_| {
        ServiceError::new(
            "Docker logs unavailable. Refresh containers or check the logging driver.",
        )
    })
}

/// Keeps the newest lines from a live container log, as Electron's follower does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContainerLogBuffer {
    lines: VecDeque<String>,
}

impl ContainerLogBuffer {
    /// Appends a line and drops the oldest line when the 2,000-line cap is exceeded.
    pub fn append(&mut self, line: String) {
        self.lines.push_back(line);
        if self.lines.len() > CONTAINER_LOG_ROWS {
            self.lines.pop_front();
        }
    }

    /// Returns the retained lines joined by newlines.
    pub fn text(&self) -> String {
        self.lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

fn tail_chars(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.to_string();
    }
    text.chars().skip(count - max).collect()
}

/// The variable names defined in dotenv text, first occurrence first.
pub fn env_keys(text: &str) -> Vec<String> {
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    let Some(line) = DOTENV_LINE_RE.as_ref() else {
        return Vec::new();
    };
    let mut keys: Vec<String> = Vec::new();
    for captures in line.captures_iter(&normalised) {
        let key = captures[1].to_string();
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

fn key_name_ok(key: &str) -> bool {
    let mut chars = key.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    first_ok && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
}

fn read_keys(path: &Path) -> ServiceResult<Vec<String>> {
    let info = fs::symlink_metadata(path)?;
    if !info.is_file() || info.len() > MAX_CONFIG_BYTES {
        return Err(ServiceError::new("Skipped environment file"));
    }
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    if size > MAX_CONFIG_BYTES {
        return Err(ServiceError::new("Environment file changed"));
    }
    let mut buffer = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
    file.by_ref().take(size).read_to_end(&mut buffer)?;
    if u64::try_from(buffer.len()).ok() != Some(size) {
        return Err(ServiceError::new("Incomplete environment file"));
    }
    Ok(env_keys(&String::from_utf8_lossy(&buffer))
        .into_iter()
        .filter(|key| key_name_ok(key))
        .take(MAX_CONFIG_ENTRIES)
        .collect())
}

/// Reads the key names of the `.env` files at the root of a project folder. Nested files and links are ignored.
pub fn environment_files(root: Option<&Path>) -> (Vec<EnvironmentFile>, Option<String>) {
    let Some(root) = root else {
        return (
            Vec::new(),
            Some("Select a saved project to see environment keys.".to_string()),
        );
    };
    let Ok(info) = fs::symlink_metadata(root) else {
        return (Vec::new(), Some("Project folder unavailable.".to_string()));
    };
    if !info.is_dir() {
        return (Vec::new(), Some("Project folder unavailable.".to_string()));
    }
    let Ok(entries) = fs::read_dir(root) else {
        return (
            Vec::new(),
            Some("Could not read the project folder.".to_string()),
        );
    };
    let Some(pattern) = ENV_FILE_NAME_RE.as_ref() else {
        return (
            Vec::new(),
            Some("Could not read the project folder.".to_string()),
        );
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| pattern.is_match(name))
        .collect();
    names.sort();
    let total = names.len();
    let mut environments = Vec::new();
    for file in names.iter().take(MAX_ENV_FILES) {
        if let Ok(keys) = read_keys(&root.join(file)) {
            environments.push(EnvironmentFile {
                file: file.clone(),
                keys,
            });
        }
    }
    if environments.len() == total {
        return (environments, None);
    }
    (
        environments,
        Some("Some environment files could not be read or exceeded the scan limits.".to_string()),
    )
}

/// Gathers the panel's data. Docker, environment files and processes fail independently.
pub fn read_service_resources(
    root: Option<&Path>,
    commands: &dyn LocalCommands,
    processes: &dyn ProcessSource,
) -> ServiceResources {
    let (containers, docker_error) = list_containers(commands);
    let (environments, env_error) = environment_files(root);
    ServiceResources {
        containers,
        docker_error,
        environments,
        env_error,
        processes: processes.processes().unwrap_or_default(),
    }
}
