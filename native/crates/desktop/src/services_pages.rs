//! The pure rules of the Services pages: the environment keys in pages, the Performance list, the package picks, the local
//! command draft and the terminal panes' process ids the port scanner matches. Nothing here reads or starts a process.

use dawsha_services::deps_outdated::OutdatedPackage;
use dawsha_services::dev_port_actions::visible_ports;
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::dev_ports::{DevPort, PtyRoot};
use dawsha_services::run_commands::{js_len, safe_run_relative_path, RunCustomCommand};
use dawsha_services::service_resources::{Container, EnvironmentFile};

use crate::services_ui::{Ask, LocalDraft};

/// The environment keys shown on one page.
pub const ENV_BATCH: usize = 100;
/// The longest name a local command may have, in UTF-16 units.
const MAX_NAME: usize = 200;
/// The longest shell command a local command may have, in UTF-16 units.
const MAX_SHELL: usize = 8192;
/// The folder a local command runs in when the draft leaves it blank.
const DEFAULT_CWD: &str = ".";

/// One row of the Performance list: a dev server or a running container, and the key its samples are kept under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PerfItem {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub port: Option<u16>,
    pub pid: Option<u32>,
    pub container_id: Option<String>,
    pub started_at: Option<i64>,
    /// Whether its HTTP requests can be followed: an ASP.NET process started outside Dawsha.
    pub http: bool,
}

/// Every variable name the environment files define, once each and sorted.
pub fn env_keys(environments: &[EnvironmentFile]) -> Vec<String> {
    let mut keys: Vec<String> = environments
        .iter()
        .flat_map(|file| file.keys.iter().cloned())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// How many pages the keys fill; an empty list still has one page.
pub fn env_page_count(total: usize) -> usize {
    total.div_ceil(ENV_BATCH).max(1)
}

/// The keys on one page. A page past the last one shows the last page.
pub fn env_slice(keys: &[String], page: usize) -> &[String] {
    let last = env_page_count(keys.len()) - 1;
    let start = page.min(last) * ENV_BATCH;
    let end = (start + ENV_BATCH).min(keys.len());
    &keys[start..end]
}

/// The host port a container publishes first, read from Docker's ports text such as `0.0.0.0:8080->80/tcp`.
pub fn published_port(ports: &str) -> Option<u16> {
    let at = ports.find("->")?;
    let digits: String = ports[..at]
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect();
    let ordered: String = digits.chars().rev().collect();
    ordered.parse().ok()
}

/// The Performance list: the dev servers that have a pid, then the running containers.
pub fn perf_items_of(ports: Option<&PortsSnapshot>, containers: &[Container]) -> Vec<PerfItem> {
    let visible: Vec<&DevPort> = ports
        .map(|snapshot| visible_ports(&snapshot.ports, false))
        .unwrap_or_default();
    let mut seen: Vec<u32> = Vec::new();
    let mut items: Vec<PerfItem> = Vec::new();
    for port in visible {
        if seen.contains(&port.pid) {
            continue;
        }
        seen.push(port.pid);
        items.push(PerfItem {
            key: format!("{}-{}", port.pid, port.started_at.unwrap_or(0)),
            name: port.name.clone(),
            kind: service_kind(port),
            port: Some(port.port),
            pid: Some(port.pid),
            container_id: None,
            started_at: port.started_at,
            http: port.run.is_none()
                && port.tab_id.is_none()
                && port.started_at.is_some()
                && crate::live_requests::is_dotnet_command(&port.command),
        });
    }
    for container in containers.iter().filter(|c| c.state == "running") {
        items.push(PerfItem {
            key: container.id.clone(),
            name: container.name.clone(),
            kind: container.image.clone(),
            port: published_port(&container.ports),
            pid: None,
            container_id: Some(container.id.clone()),
            started_at: None,
            http: false,
        });
    }
    items
}

/// The ports a database listens on by default.
pub const DB_PORTS: [u16; 4] = [1433, 5432, 3306, 27017];

/// A short technology label for a local service, from its port and command.
fn service_kind(port: &DevPort) -> String {
    let by_port = match port.port {
        1433 => Some("SQL Server"),
        5432 => Some("PostgreSQL"),
        3306 => Some("MySQL"),
        27017 => Some("MongoDB"),
        6379 => Some("Redis"),
        _ => None,
    };
    if let Some(kind) = by_port {
        return kind.to_string();
    }
    if crate::live_requests::is_dotnet_command(&port.command) {
        return "ASP.NET Core".to_string();
    }
    let lower = port.command.to_lowercase();
    let node = lower
        .split([' ', '"', '\\', '/'])
        .any(|part| part == "node" || part == "node.exe");
    if node {
        return "Node.js".to_string();
    }
    match (&port.run, &port.tab_id) {
        (Some(run), _) => run.name.clone(),
        (None, Some(_)) => "Terminal".to_string(),
        (None, None) => "External".to_string(),
    }
}

/// The packages whose names are picked, in the order the check listed them.
pub fn picked_packages(packages: &[OutdatedPackage], picked: &[String]) -> Vec<OutdatedPackage> {
    packages
        .iter()
        .filter(|package| picked.contains(&package.name))
        .cloned()
        .collect()
}

/// The picks with this package added when it was not picked, and removed when it was.
pub fn toggle_pick(picked: &[String], name: &str) -> Vec<String> {
    if picked.iter().any(|item| item == name) {
        picked
            .iter()
            .filter(|item| item.as_str() != name)
            .cloned()
            .collect()
    } else {
        let mut next = picked.to_vec();
        next.push(name.to_string());
        next
    }
}

/// The picks that still name a listed package, so a new check drops packages it no longer lists.
pub fn keep_picks(picked: &[String], packages: &[OutdatedPackage]) -> Vec<String> {
    picked
        .iter()
        .filter(|name| packages.iter().any(|package| &package.name == *name))
        .cloned()
        .collect()
}

/// Checks the draft and makes the local command with this id. A blank folder runs in the checkout itself.
pub fn local_command(draft: &LocalDraft, id: &str) -> Result<RunCustomCommand, String> {
    let name = draft.name.trim();
    if name.is_empty() || js_len(name) > MAX_NAME || name.contains('\0') {
        return Err("Give the command a name of up to 200 characters.".to_string());
    }
    let shell = draft.shell.trim();
    if shell.is_empty() || js_len(shell) > MAX_SHELL || shell.contains('\0') {
        return Err("Write the shell command to run.".to_string());
    }
    let cwd = match draft.cwd.trim() {
        "" => DEFAULT_CWD,
        value => value,
    };
    if !safe_run_relative_path(cwd) {
        return Err("Use a working folder inside the project.".to_string());
    }
    Ok(RunCustomCommand {
        id: id.to_string(),
        name: name.to_string(),
        cwd: cwd.to_string(),
        shell_command: shell.to_string(),
    })
}

/// The local commands without the one with this id.
pub fn local_without(local: &[RunCustomCommand], id: &str) -> Vec<RunCustomCommand> {
    local
        .iter()
        .filter(|command| command.id != id)
        .cloned()
        .collect()
}

/// The local commands with one more added, at the end.
pub fn local_with(local: &[RunCustomCommand], added: RunCustomCommand) -> Vec<RunCustomCommand> {
    let mut next = local.to_vec();
    next.push(added);
    next
}

/// An id for a new local command, unique within one run of the window.
pub fn new_local_id(now_ms: i64, seq: u64) -> String {
    format!("local-{now_ms:x}-{seq:x}")
}

/// The confirmation for removing a local command, naming it in the words and on the button.
pub fn remove_local_ask(command: &RunCustomCommand) -> Ask {
    Ask::RemoveLocal {
        id: command.id.clone(),
        title: format!("Remove {}?", command.name),
        body: format!(
            "This forgets the local command {} for this project. Its shell command is not run again.",
            command.name
        ),
        confirm: format!("Remove {}", command.name),
    }
}

/// The terminal panes' shell processes, as the port scanner needs them: each pane is a session id and the process it started.
pub fn pane_roots(panes: impl IntoIterator<Item = (u64, u32)>) -> Vec<PtyRoot> {
    panes
        .into_iter()
        .map(|(session, pid)| PtyRoot {
            tab_id: session.to_string(),
            pid,
        })
        .collect()
}
