//! Processor use of what Dawsha's sessions run, from two looks at the processes. Only program names are read.

use dawsha_core::ids::SessionId;
use dawsha_winsafe::process_tree::{process_snapshot, ProcessEntry};
use dawsha_winsafe::{process_cost, TreeProcess};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

/// A program started this long after its agent was started by the work, not with the agent.
const AFTER_AGENT: u64 = 30 * 10_000_000;
const TICKS_A_SECOND: f64 = 10_000_000.0;
/// Shares under this are not listed.
const LEAST: f64 = 1.0;
const AGENTS: [&str; 4] = ["claude.exe", "codex.exe", "agy.exe", "node.exe"];
const WRAPPERS: [&str; 5] = [
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "bash.exe",
    "conhost.exe",
];
const MODEL_SERVERS: [&str; 6] = [
    "ollama.exe",
    "ollama app.exe",
    "ollama_llama_server.exe",
    "llama-server.exe",
    "lm studio.exe",
    "lms.exe",
];

/// A running session and the process its terminal started.
#[derive(Debug, Clone)]
pub struct Root {
    pub session: SessionId,
    pub pid: u32,
    /// A plain terminal, where everything started is a program of its own.
    pub shell: bool,
}

/// The processes of one moment.
#[derive(Debug, Clone)]
pub struct Look {
    pub at: Instant,
    pub processes: Vec<ProcessEntry>,
    pub ticks: HashMap<u32, u64>,
}

/// One line of the processor list.
#[derive(Debug, Clone, PartialEq)]
pub enum Use {
    Session(SessionId, f64),
    Program {
        session: SessionId,
        process: TreeProcess,
        /// The program's name, without its extension.
        name: String,
        /// When it started, in FILETIME ticks.
        started: u64,
        share: f64,
    },
    Models(f64),
    Dawsha(f64),
}

impl Use {
    pub fn share(&self) -> f64 {
        match self {
            Use::Session(_, share) | Use::Models(share) | Use::Dawsha(share) => *share,
            Use::Program { share, .. } => *share,
        }
    }
}

fn is(entry: &ProcessEntry, names: &[&str]) -> bool {
    names.iter().any(|name| {
        // Only Windows programs carry the ending.
        let plain = name.trim_end_matches(".exe");
        entry.image.eq_ignore_ascii_case(name)
            || (!cfg!(windows) && entry.image.eq_ignore_ascii_case(plain))
    })
}

/// `pid` and everything under it, a parent always before its children.
fn tree(processes: &[ProcessEntry], pid: u32) -> Vec<&ProcessEntry> {
    let mut found: Vec<&ProcessEntry> = processes.iter().filter(|p| p.pid == pid).collect();
    let mut seen: HashSet<u32> = found.iter().map(|p| p.pid).collect();
    let mut next = 0;
    while let Some(parent) = found.get(next).copied() {
        next += 1;
        for child in processes.iter().filter(|p| p.parent_pid == parent.pid) {
            // A younger parent means the parent's pid was taken again.
            if child.created >= parent.created && seen.insert(child.pid) {
                found.push(child);
            }
        }
    }
    found
}

/// The processes worth timing: the sessions' trees, Dawsha and its session keeper, and model servers.
fn wanted(processes: &[ProcessEntry], roots: &[Root], me: u32) -> HashSet<u32> {
    let mut wanted: HashSet<u32> = HashSet::from([me]);
    for root in roots {
        wanted.extend(tree(processes, root.pid).iter().map(|p| p.pid));
    }
    wanted.extend(keepers(processes, roots));
    wanted.extend(
        processes
            .iter()
            .filter(|p| is(p, &MODEL_SERVERS))
            .map(|p| p.pid),
    );
    wanted
}

/// Dawsha's own programs that started the sessions' terminals.
fn keepers(processes: &[ProcessEntry], roots: &[Root]) -> HashSet<u32> {
    let parent = |pid: u32| processes.iter().find(|p| p.pid == pid);
    roots
        .iter()
        .filter_map(|root| parent(parent(root.pid)?.parent_pid))
        .filter(|p| p.image.to_ascii_lowercase().starts_with("dawsha"))
        .map(|p| p.pid)
        .collect()
}

/// Looks at the processes now.
pub fn look(roots: &[Root], me: u32) -> Option<Look> {
    let processes = process_snapshot()?;
    let ticks = process_cost::cpu_ticks_of(&wanted(&processes, roots, me));
    Some(Look {
        at: Instant::now(),
        processes,
        ticks,
    })
}

/// The agent's process in a session's tree, with everything between it and the terminal's process.
fn agent<'a>(members: &[&'a ProcessEntry]) -> Option<&'a ProcessEntry> {
    members.iter().copied().find(|p| is(p, &AGENTS))
}

/// The heads of the programs a session started itself.
fn started<'a>(members: &[&'a ProcessEntry], root: &Root) -> Vec<&'a ProcessEntry> {
    let head = if root.shell {
        members.first().copied()
    } else {
        agent(members)
    };
    let Some(head) = head else {
        return Vec::new();
    };
    members
        .iter()
        .copied()
        .filter(|p| p.parent_pid == head.pid && p.pid != head.pid && !is(p, &["conhost.exe"]))
        .filter(|p| {
            root.shell
                || p.created
                    .zip(head.created)
                    .is_some_and(|(child, agent)| child > agent + AFTER_AGENT)
        })
        .collect()
}

/// The share of the whole processor each thing used between two looks.
pub fn uses(before: &Look, now: &Look, roots: &[Root], me: u32, processors: usize) -> Vec<Use> {
    let seconds = now.at.saturating_duration_since(before.at).as_secs_f64();
    if seconds <= 0.0 {
        return Vec::new();
    }
    let room = seconds * TICKS_A_SECOND * processors.max(1) as f64;
    let share = |pid: u32| match (before.ticks.get(&pid), now.ticks.get(&pid)) {
        (Some(then), Some(now)) => now.saturating_sub(*then) as f64 * 100.0 / room,
        _ => 0.0,
    };
    let mut list = Vec::new();
    let mut counted: HashSet<u32> = HashSet::new();
    for root in roots {
        let members = tree(&now.processes, root.pid);
        let mut programs: HashSet<u32> = HashSet::new();
        for head in started(&members, root) {
            let below = tree(&now.processes, head.pid);
            let total: f64 = below.iter().map(|p| share(p.pid)).sum();
            programs.extend(below.iter().map(|p| p.pid));
            let Some(created) = head.created.filter(|_| total >= LEAST) else {
                continue;
            };
            let busiest = below
                .iter()
                .filter(|p| !is(p, &WRAPPERS))
                .max_by(|a, b| share(a.pid).total_cmp(&share(b.pid)))
                .copied()
                .unwrap_or(head);
            list.push(Use::Program {
                session: root.session,
                process: TreeProcess {
                    pid: head.pid,
                    created,
                },
                name: busiest
                    .image
                    .trim_end_matches(".exe")
                    .trim_end_matches(".EXE")
                    .to_string(),
                started: created,
                share: total,
            });
        }
        let own: f64 = members
            .iter()
            .filter(|p| !programs.contains(&p.pid))
            .map(|p| share(p.pid))
            .sum();
        counted.extend(members.iter().map(|p| p.pid));
        if own >= LEAST {
            list.push(Use::Session(root.session, own));
        }
    }
    let models: f64 = now
        .processes
        .iter()
        .filter(|p| is(p, &MODEL_SERVERS) && !counted.contains(&p.pid))
        .map(|p| share(p.pid))
        .sum();
    if models >= LEAST {
        list.push(Use::Models(models));
    }
    list.sort_by(|a, b| b.share().total_cmp(&a.share()));
    let mut dawsha = keepers(&now.processes, roots);
    dawsha.insert(me);
    list.push(Use::Dawsha(dawsha.into_iter().map(share).sum()));
    list
}

/// Ends a program and everything under it, only while it is still the same process under its session.
pub fn stop(root: u32, program: TreeProcess) -> Result<(), String> {
    let under = dawsha_winsafe::process_tree(root).contains(&program);
    if !under {
        return Err("That program has already ended.".into());
    }
    #[cfg(unix)]
    return dawsha_winsafe::end_tree_of(&program)
        .then_some(())
        .ok_or_else(|| "macOS did not let that program be stopped.".into());
    #[cfg(windows)]
    {
        let members = dawsha_winsafe::process_tree(program.pid);
        let mut ended = false;
        for process in members.iter().rev() {
            ended |= process_cost::terminate(process);
        }
        ended
            .then_some(())
            .ok_or_else(|| "Windows did not let that program be stopped.".into())
    }
}
