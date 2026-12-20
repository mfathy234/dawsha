//! Dev ports: what listens on this computer, which Dawsha session started it, and what to hide as noise (shared/devPorts.ts). Pure, so the views and the tests share it.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;

use crate::patterns::{strip, ANSI_SGR_RE, DEV_TOOL_NAME_RE};
use crate::process_sample::TableRow;
use crate::run_processes::PortRoot;

/// How many ancestors a chain may hold before the walk stops.
const MAX_CHAIN: usize = 64;
const FIRST_FREE_PORT: u16 = 1024;
pub const LAST_REGISTERED_PORT: u16 = 49151;
/// Output longer than this is never read for a port.
pub const MAX_OUTPUT_HINT: usize = 8000;
/// How many port wishes are kept.
pub const MAX_WISHES: usize = 32;
/// How long a "port in use" message counts as a conflict while the port stays held.
pub const CONFLICT_WINDOW_MS: i64 = 10 * 60_000;
/// How long a wish stays in the list before it is dropped.
pub const WISH_TTL_MS: i64 = 10 * 60_000;

const SYSTEM_NAMES: &[&str] = &[
    "system",
    "svchost",
    "lsass",
    "services",
    "wininit",
    "spoolsv",
    "wlanext",
    "searchhost",
    "sihost",
    "dashost",
    "mdnsresponder",
    "rapportd",
    "controlcenter",
    "sharingd",
    "identityservicesd",
    "airplayxpchelper",
    "systemd",
    "systemd-resolve",
    "cupsd",
    "avahi-daemon",
    "sshd",
    "launchd",
    "remindd",
    "universalaccessd",
    "wsl",
    "wslrelay",
    "wslhost",
    "vmmem",
    "com.docker.backend",
    "vpnkit",
];
const SYSTEM_PORTS: &[u16] = &[
    135, 139, 445, 1900, 3702, 5040, 5353, 5355, 5357, 5985, 5986, 7680, 47001,
];
const DEV_RUNTIMES: &[&str] = &[
    "node", "bun", "deno", "python", "python3", "py", "ruby", "java", "dotnet", "npm", "npx",
    "pnpm", "yarn",
];

/// Where a listener binds: every interface, this computer only, or another machine's address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenHost {
    Loopback,
    Any,
    Other,
}

/// One listening port and the process that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Listener {
    pub port: u16,
    pub pid: u32,
    pub host: ListenHost,
}

/// Why a port is hidden unless the owner chooses to see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortNoise {
    System,
    Dawsha,
    OtherHost,
}

/// A terminal tab and the shell process that runs in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtyRoot {
    pub tab_id: String,
    pub pid: u32,
}

/// The run that owns a dev port, for the run list to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortRun {
    pub id: String,
    pub project_id: String,
    pub name: String,
}

/// One dev port as the views show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevPort {
    pub run: Option<PortRun>,
    pub https: bool,
    pub port: u16,
    pub pid: u32,
    pub name: String,
    pub command: String,
    pub started_at: Option<i64>,
    pub host: ListenHost,
    /// The terminal tab whose process tree holds this port; `None` for a process outside Dawsha.
    pub tab_id: Option<String>,
    pub noise: Option<PortNoise>,
}

/// A session that printed an address-in-use error for a port another process holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortConflict {
    pub port: u16,
    pub tab_id: String,
    pub holder_pid: u32,
}

/// A terminal tab that printed a port-in-use message, and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortWish {
    pub tab_id: String,
    pub port: u16,
    pub at: i64,
}

/// The text a confirmation dialog shows before a process is stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopConfirmation {
    pub title: String,
    pub body: String,
    pub confirm_label: String,
}

/// Joins the sockets of one (port, pid) into one listener: loopback only when every row is, and any-interface wins over the rest.
pub fn merge_listeners(rows: &[Listener]) -> Vec<Listener> {
    let mut merged: Vec<Listener> = Vec::new();
    for row in rows {
        match merged
            .iter_mut()
            .find(|item| item.port == row.port && item.pid == row.pid)
        {
            Some(before) => {
                before.host = if before.host == row.host {
                    row.host
                } else if before.host == ListenHost::Any || row.host == ListenHost::Any {
                    ListenHost::Any
                } else {
                    ListenHost::Other
                };
            }
            None => merged.push(*row),
        }
    }
    merged.sort_by(|a, b| a.port.cmp(&b.port).then(a.pid.cmp(&b.pid)));
    merged
}

/// The host class of a bind address.
pub fn host_of(address: IpAddr) -> ListenHost {
    let mapped = match address {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(address),
        IpAddr::V4(_) => address,
    };
    if mapped.is_unspecified() {
        ListenHost::Any
    } else if mapped.is_loopback() {
        ListenHost::Loopback
    } else {
        ListenHost::Other
    }
}

/// The name without a trailing `.exe`, in any letter case.
fn strip_exe(name: &str) -> &str {
    let cut = name
        .len()
        .checked_sub(4)
        .filter(|cut| name.is_char_boundary(*cut));
    match cut {
        Some(cut) if name[cut..].eq_ignore_ascii_case(".exe") => &name[..cut],
        _ => name,
    }
}

fn is_system_name(name: &str) -> bool {
    SYSTEM_NAMES.contains(&strip_exe(name).to_ascii_lowercase().as_str())
}

/// Why a port is noise, or `None` when it looks like a developer's server. Dawsha's own processes are decided by the caller.
pub fn system_noise(port: u16, name: &str, host: ListenHost) -> Option<PortNoise> {
    if !(FIRST_FREE_PORT..=LAST_REGISTERED_PORT).contains(&port)
        || SYSTEM_PORTS.contains(&port)
        || is_system_name(name)
    {
        return Some(PortNoise::System);
    }
    (host == ListenHost::Other).then_some(PortNoise::OtherHost)
}

/// The command without its first word: a quoted program path, or the first whitespace-separated word.
fn arguments_of(command: &str) -> &str {
    let trimmed = command.trim_start();
    let rest = match trimmed
        .strip_prefix('"')
        .and_then(|quoted| quoted.find('"').map(|end| &quoted[end + 1..]))
    {
        Some(after_quote) => after_quote,
        None => match trimmed.find(char::is_whitespace) {
            Some(index) => &trimmed[index..],
            None => "",
        },
    };
    rest.trim_start()
}

/// The process a port belongs to, named for people: "vite" rather than "node.exe" when the command line says so.
pub fn display_name(proc: Option<&TableRow>) -> String {
    let Some(proc) = proc else {
        return "Unknown".to_string();
    };
    let plain = strip_exe(&proc.name);
    if !DEV_RUNTIMES.contains(&plain.to_ascii_lowercase().as_str()) {
        return if plain.is_empty() {
            "Unknown".to_string()
        } else {
            plain.to_string()
        };
    }
    let arguments = arguments_of(&proc.command);
    let tool = DEV_TOOL_NAME_RE
        .as_ref()
        .and_then(|re| re.captures(arguments))
        .and_then(|captures| captures.get(1))
        .map(|tool| tool.as_str().to_ascii_lowercase());
    tool.unwrap_or_else(|| plain.to_string())
}

/// The first process of the chain from `pid` upward that satisfies `pick`, guarding against cycles and a reused pid (a parent that started after its child is not its parent).
fn ancestor_where<T>(
    pid: u32,
    by_pid: &HashMap<u32, &TableRow>,
    mut pick: impl FnMut(u32) -> Option<T>,
) -> Option<T> {
    let mut seen = HashSet::new();
    let mut current = by_pid.get(&pid).copied();
    for _ in 0..MAX_CHAIN {
        let proc = current?;
        if let Some(own) = pick(proc.pid) {
            return Some(own);
        }
        if seen.contains(&proc.pid) || proc.ppid == 0 {
            return None;
        }
        seen.insert(proc.pid);
        let parent = by_pid.get(&proc.ppid).copied();
        if let (Some(parent_start), Some(child_start)) =
            (parent.and_then(|parent| parent.started_at), proc.started_at)
        {
            if parent_start > child_start + 1000 {
                return None;
            }
        }
        current = parent;
    }
    None
}

/// The terminal tab whose shell is the listener or one of its ancestors.
pub fn owner_tab(pid: u32, by_pid: &HashMap<u32, &TableRow>, roots: &[PtyRoot]) -> Option<String> {
    ancestor_where(pid, by_pid, |ancestor| {
        roots
            .iter()
            .find(|root| root.pid == ancestor)
            .map(|root| root.tab_id.clone())
    })
}

/// `pid` and every ancestor above it in the table, nearest first.
pub fn lineage_of(pid: u32, by_pid: &HashMap<u32, &TableRow>) -> Vec<u32> {
    let mut chain = Vec::new();
    ancestor_where::<()>(pid, by_pid, |ancestor| {
        chain.push(ancestor);
        None
    });
    chain
}

/// True when `pid` is `root` itself or runs under it.
pub fn under_pid(pid: u32, root: u32, by_pid: &HashMap<u32, &TableRow>) -> bool {
    ancestor_where(pid, by_pid, |ancestor| (ancestor == root).then_some(())).is_some()
}

/// Whether the command line binds the port to an https address on this computer.
fn https_address_in(text: &str, port: u16) -> bool {
    let lower = text.to_ascii_lowercase();
    ["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "[::]"]
        .iter()
        .any(|host| {
            let address = format!("https://{host}:{port}");
            lower.match_indices(&address).any(|(index, _)| {
                let next = lower
                    .get(index + address.len()..)
                    .and_then(|rest| rest.chars().next());
                !next.is_some_and(|c| c.is_ascii_digit())
            })
        })
}

/// `ng serve --ssl` turns TLS on unless it is switched off with `--ssl false`.
fn angular_ssl(arguments: &str) -> bool {
    let tokens: Vec<String> = arguments
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    let on = tokens
        .iter()
        .any(|token| token == "--ssl" || token == "--ssl=true");
    on && !tokens
        .windows(2)
        .any(|pair| pair[0] == "--ssl" && pair[1] == "false")
}

/// The run an owner process belongs to, looking up the parent chain.
fn run_for<'a>(
    pid: u32,
    by_pid: &HashMap<u32, &TableRow>,
    runs: &'a [PortRoot],
) -> Option<&'a PortRoot> {
    if runs.is_empty() {
        return None;
    }
    ancestor_where(pid, by_pid, |ancestor| {
        runs.iter().find(|run| run.pid == ancestor)
    })
}

/// Everything the port list is built from: the listeners, the process table, the terminal tabs, the runs and Dawsha's own pid.
pub struct BuildInput<'a> {
    pub listeners: &'a [Listener],
    pub processes: &'a [TableRow],
    pub roots: &'a [PtyRoot],
    pub runs: &'a [PortRoot],
    pub self_pid: u32,
}

/// Joins listeners with the process table into the list the views show. Hidden kinds stay in the list, marked, so the views decide.
pub fn build_dev_ports(input: &BuildInput<'_>) -> Vec<DevPort> {
    let by_pid: HashMap<u32, &TableRow> = input
        .processes
        .iter()
        .map(|proc| (proc.pid, proc))
        .collect();
    input
        .listeners
        .iter()
        .map(|listener| {
            let proc = by_pid.get(&listener.pid).copied();
            let run = run_for(listener.pid, &by_pid, input.runs);
            let tool = display_name(proc);
            let name = match run.and_then(|run| run.framework.clone()) {
                Some(framework) => framework,
                None if tool == "ng" => "Angular".to_string(),
                None if tool.to_ascii_lowercase().contains("blazor") => format!("Blazor · {tool}"),
                None => tool,
            };
            let arguments = proc.map(|proc| proc.command.clone()).unwrap_or_default();
            let https = https_address_in(&arguments, listener.port)
                || run.is_some_and(|run| {
                    https_address_in(&strip(&ANSI_SGR_RE, &run.output), listener.port)
                })
                || (name == "Angular" && angular_ssl(&arguments));
            let tab_id = owner_tab(listener.pid, &by_pid, input.roots);
            let own = run.is_none()
                && tab_id.is_none()
                && (listener.pid == input.self_pid
                    || under_pid(listener.pid, input.self_pid, &by_pid));
            DevPort {
                run: run.map(|run| PortRun {
                    id: run.id.clone(),
                    project_id: run.project_id.clone(),
                    name: run.name.clone(),
                }),
                https,
                port: listener.port,
                pid: listener.pid,
                name,
                command: arguments,
                started_at: proc.and_then(|proc| proc.started_at),
                host: listener.host,
                tab_id,
                noise: if own {
                    Some(PortNoise::Dawsha)
                } else {
                    system_noise(
                        listener.port,
                        proc.map(|proc| proc.name.as_str()).unwrap_or(""),
                        listener.host,
                    )
                },
            }
        })
        .collect()
}

/// The pids under `pid` in the process table, children before parents, for stopping a server and what it started. A row that started before its parent is a reused pid, not a child.
pub fn descendants_of(pid: u32, processes: &[TableRow]) -> Vec<u32> {
    let by_pid: HashMap<u32, &TableRow> = processes.iter().map(|proc| (proc.pid, proc)).collect();
    let mut children: HashMap<u32, Vec<&TableRow>> = HashMap::new();
    for proc in processes {
        children.entry(proc.ppid).or_default().push(proc);
    }
    let mut found = Vec::new();
    walk_children(pid, 0, &by_pid, &children, &mut found);
    found
}

fn walk_children(
    parent: u32,
    depth: usize,
    by_pid: &HashMap<u32, &TableRow>,
    children: &HashMap<u32, Vec<&TableRow>>,
    found: &mut Vec<u32>,
) {
    if depth > MAX_CHAIN {
        return;
    }
    let parent_start = by_pid.get(&parent).and_then(|proc| proc.started_at);
    for proc in children.get(&parent).into_iter().flatten() {
        let child = proc.pid;
        if child == parent || found.contains(&child) {
            continue;
        }
        if let (Some(parent_start), Some(child_start)) = (parent_start, proc.started_at) {
            if child_start < parent_start - 1000 {
                continue;
            }
        }
        walk_children(child, depth + 1, by_pid, children, found);
        found.push(child);
    }
}

pub use crate::dev_port_actions::{
    can_offer_stop, format_uptime, port_url, stop_confirmation, stoppable, visible_ports,
};
pub use crate::dev_port_messages::{conflicts_of, may_report_port, note_wish, port_in_use};
