//! The list of open panes kept across restarts (Dawsha 1's saved workspace): the file, and what of it
//! may be started again. It holds no tokens, environment values, typed text or screen text.

use crate::layouts::safe_id;
use crate::pane::Kind;
use crate::settings_start::{agent_id, agent_of};
use dawsha_agents::scan::{resume_args, Agent};
use dawsha_core::local_path::is_local;
use dawsha_knowledge::place::Place;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

const FILE_MAX: u64 = 1024 * 1024;
const PANES_MAX: usize = 64;
const TEXT_MAX: usize = 4096;
/// After this many restores in a row that did not last, the next start does not restore.
pub const FAILURES_MAX: u32 = 2;

/// One open pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedPane {
    pub kind: Kind,
    pub folder: String,
    /// The supervisor's session and when it started, which together name a session still running.
    pub session: Option<(u64, u64)>,
    /// The agent's own session id.
    pub conversation: Option<String>,
    pub name: Option<String>,
    pub tag: Option<String>,
    pub starred: bool,
    /// The grid place the pane is a tab of, and whether it is the one in front.
    pub tab: Option<(usize, bool)>,
    /// The pane showed its chat.
    pub chat: bool,
    /// It works for an Orchestrator run that is still open. The run starts such a session again
    /// itself, with its tools, so it is not brought back as one of the person's own.
    pub of_run: bool,
    /// Its place in the numbering of names, from one.
    pub rank: Option<u32>,
    /// The project it was launched in.
    pub place: Option<Place>,
    /// As the pane's flags of the same names; a value that cannot be read counts as set.
    pub handed: bool,
    pub capped: bool,
    /// The saved Claude account it ran on by itself.
    pub account: Option<String>,
}

/// A shell drawer of a pane. Each session is named with its start time, so a reused id is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedDrawer {
    /// The pane it hangs under.
    pub owner: (u64, u64),
    /// The drawer's shell.
    pub shell: (u64, u64),
    pub folder: String,
    pub open: bool,
}

/// The index of the running session that was this drawer's shell, when its pane still runs too.
pub fn drawer_shell(drawer: &SavedDrawer, running: &[Option<(u64, u64)>]) -> Option<usize> {
    running.contains(&Some(drawer.owner)).then_some(())?;
    running.iter().position(|each| *each == Some(drawer.shell))
}

/// The saved panes in their order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    pub panes: Vec<SavedPane>,
    pub focus: usize,
    /// "focus" for one maximised pane, "chat" for the chat of the focused one.
    pub view: Option<String>,
    pub failures: u32,
    pub drawers: Vec<SavedDrawer>,
    /// The pane picked for Calm focus's large spot.
    pub large: Option<usize>,
}

/// What reading the file found.
#[derive(Debug)]
pub enum Loaded {
    Saved(Saved),
    Nothing,
    /// The file could not be understood and was renamed to this.
    SetAside(PathBuf),
    /// The file is still there and must not be written over.
    Unreadable(io::Error),
}

pub fn load(file: &Path) -> Loaded {
    let length = match std::fs::metadata(file) {
        Ok(found) => found.len(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Loaded::Nothing,
        Err(error) => return Loaded::Unreadable(error),
    };
    let parsed = if length > FILE_MAX {
        None
    } else {
        match std::fs::read(file) {
            Ok(bytes) => parse(&bytes),
            Err(error) => return Loaded::Unreadable(error),
        }
    };
    if let Some(saved) = parsed {
        return Loaded::Saved(saved);
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis());
    let mut kept = file.as_os_str().to_owned();
    kept.push(format!(".unreadable-{stamp}"));
    let kept = PathBuf::from(kept);
    match std::fs::rename(file, &kept) {
        Ok(()) => Loaded::SetAside(kept),
        Err(error) => Loaded::Unreadable(error),
    }
}

/// A limit on access that was saved: only an absent or plainly false one is none.
fn held(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false))
}

fn parse(bytes: &[u8]) -> Option<Saved> {
    let value: Value = serde_json::from_slice(bytes).ok()?;
    // Version 1 had no tabs.
    if !matches!(value["version"].as_u64(), Some(1 | 2)) {
        return None;
    }
    let panes = value["panes"].as_array()?;
    let small = |value: &Value| {
        value
            .as_str()
            .filter(|text| text.len() <= TEXT_MAX)
            .map(str::to_string)
    };
    Some(Saved {
        panes: panes
            .iter()
            .take(PANES_MAX)
            .filter_map(|pane| {
                let kind = agent_of(pane["agent"].as_str()?)?;
                Some(SavedPane {
                    kind,
                    folder: small(&pane["folder"])?,
                    session: pane["session"].as_u64().zip(pane["startedAt"].as_u64()),
                    conversation: small(&pane["conversation"])
                        .filter(|id| kind != Kind::Shell && safe_id(id)),
                    name: small(&pane["name"]),
                    tag: small(&pane["tag"]),
                    starred: pane["starred"].as_bool() == Some(true),
                    chat: pane["chat"].as_bool() == Some(true),
                    of_run: pane["ofRun"].as_bool() == Some(true),
                    handed: held(&pane["handed"]),
                    capped: held(&pane["capped"]),
                    account: small(&pane["account"]).filter(|_| kind == Kind::Claude),
                    tab: pane["place"]
                        .as_u64()
                        .and_then(|at| usize::try_from(at).ok())
                        .map(|at| (at, pane["front"].as_bool() == Some(true))),
                    rank: pane["rank"]
                        .as_u64()
                        .and_then(|rank| u32::try_from(rank).ok()),
                    place: small(&pane["project"]["key"])
                        .zip(small(&pane["project"]["root"]))
                        .zip(small(&pane["project"]["checkout"]))
                        .map(|((key, root), checkout)| Place {
                            key,
                            root: root.into(),
                            checkout: checkout.into(),
                        }),
                })
            })
            .collect(),
        focus: value["focus"]
            .as_u64()
            .and_then(|at| usize::try_from(at).ok())
            .unwrap_or(0),
        view: small(&value["view"]),
        large: value["large"]
            .as_u64()
            .and_then(|at| usize::try_from(at).ok()),
        failures: value["failures"]
            .as_u64()
            .and_then(|count| u32::try_from(count).ok())
            .unwrap_or(0),
        drawers: value["drawers"]
            .as_array()
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .take(PANES_MAX)
            .filter_map(|drawer| {
                let pair = |id: &str, at: &str| drawer[id].as_u64().zip(drawer[at].as_u64());
                Some(SavedDrawer {
                    owner: pair("owner", "ownerStartedAt")?,
                    shell: pair("session", "startedAt")?,
                    folder: small(&drawer["folder"]).unwrap_or_default(),
                    open: drawer["open"].as_bool() == Some(true),
                })
            })
            .collect(),
    })
}

pub fn encode(saved: &Saved) -> String {
    let panes: Vec<Value> = saved
        .panes
        .iter()
        .take(PANES_MAX)
        .map(|pane| {
            json!({
                "agent": agent_id(pane.kind),
                "folder": pane.folder,
                "session": pane.session.map(|(id, _)| id),
                "startedAt": pane.session.map(|(_, at)| at),
                "conversation": pane.conversation,
                "name": pane.name,
                "tag": pane.tag,
                "starred": pane.starred,
                "chat": pane.chat,
                "ofRun": pane.of_run,
                "handed": pane.handed,
                "capped": pane.capped,
                "account": pane.account,
                "place": pane.tab.map(|(at, _)| at),
                "front": pane.tab.map(|(_, front)| front),
                "rank": pane.rank,
                "project": pane.place.as_ref().map(|at| json!({
                    "key": at.key,
                    "root": at.root,
                    "checkout": at.checkout,
                })),
            })
        })
        .collect();
    let drawers: Vec<Value> = saved
        .drawers
        .iter()
        .take(PANES_MAX)
        .map(|drawer| {
            json!({
                "owner": drawer.owner.0,
                "ownerStartedAt": drawer.owner.1,
                "session": drawer.shell.0,
                "startedAt": drawer.shell.1,
                "folder": drawer.folder,
                "open": drawer.open,
            })
        })
        .collect();
    json!({
        "version": 2,
        "drawers": drawers,
        "focus": saved.focus,
        "view": saved.view,
        "large": saved.large,
        "failures": saved.failures,
        "panes": panes,
    })
    .to_string()
}

/// A pane the supervisor holds now.
#[derive(Debug, Clone)]
pub struct Live {
    pub kind: Kind,
    pub folder: String,
    pub session: Option<(u64, u64)>,
    pub conversation: Option<String>,
    pub command: String,
}

fn folder_key(folder: &str) -> String {
    crate::recent::clean(folder)
        .unwrap_or_default()
        .to_lowercase()
}

type Rule = dyn Fn(&SavedPane, &Live) -> bool;

/// Which saved panes are already running. Each running pane answers for one saved pane at most, and
/// when in doubt a pane counts as running, so that nothing is ever started twice.
pub fn running(panes: &[SavedPane], live: &[Live]) -> Vec<bool> {
    matched(panes, live, true)
        .iter()
        .map(Option::is_some)
        .collect()
}

/// The running pane each saved one is. `by_place` also takes one of the same agent in the same
/// folder, which is right only for what ran before the window looked.
pub fn matched(panes: &[SavedPane], live: &[Live], by_place: bool) -> Vec<Option<usize>> {
    let mut used = vec![false; live.len()];
    let mut held = vec![None; panes.len()];
    let same_session =
        |pane: &SavedPane, other: &Live| pane.session.is_some() && pane.session == other.session;
    let same_conversation = |pane: &SavedPane, other: &Live| {
        pane.conversation.as_deref().is_some_and(|id| {
            other.conversation.as_deref() == Some(id)
                || other.command.split_whitespace().any(|word| word == id)
        })
    };
    let same_place = |pane: &SavedPane, other: &Live| {
        pane.kind == other.kind
            && folder_key(&pane.folder) == folder_key(&other.folder)
            && other
                .conversation
                .as_ref()
                .is_none_or(|id| pane.conversation.as_ref() == Some(id))
    };
    let rules: [&Rule; 3] = [&same_session, &same_conversation, &same_place];
    for rule in rules.iter().take(if by_place { 3 } else { 2 }) {
        for (i, pane) in panes.iter().enumerate() {
            if held[i].is_some() {
                continue;
            }
            let found = (0..live.len()).find(|&at| !used[at] && rule(pane, &live[at]));
            if let Some(at) = found {
                used[at] = true;
                held[i] = Some(at);
            }
        }
    }
    held
}

/// The arguments each pane to start gets, as Dawsha 1 restores them: a known conversation is resumed
/// once; without one, at most one Claude pane per folder continues the latest, and none where another
/// pane already has a conversation by id. Everything else starts fresh.
pub fn arguments(panes: &[SavedPane], live: &[Live]) -> Vec<Vec<String>> {
    let mut continued: HashSet<String> = panes
        .iter()
        .filter(|pane| pane.kind == Kind::Claude && pane.conversation.is_some())
        .map(|pane| folder_key(&pane.folder))
        .chain(
            live.iter()
                .filter(|pane| pane.kind == Kind::Claude)
                .map(|pane| folder_key(&pane.folder)),
        )
        .collect();
    let mut resumed = HashSet::new();
    panes
        .iter()
        .map(|pane| match (pane.kind, pane.conversation.as_deref()) {
            (Kind::Shell, _) => Vec::new(),
            (kind, Some(id)) if safe_id(id) && resumed.insert(id.to_string()) => {
                let agent = match kind {
                    Kind::Codex => Agent::Codex,
                    Kind::Antigravity => Agent::Agy,
                    _ => Agent::Claude,
                };
                resume_args(agent, id)
            }
            // The latest conversation of the folder can be another account's.
            (Kind::Claude, None)
                if pane.account.is_none() && continued.insert(folder_key(&pane.folder)) =>
            {
                vec!["--continue".into()]
            }
            _ => Vec::new(),
        })
        .collect()
}

/// Whether a pane's Claude conversation was never written down, because nothing was said in it. Claude refuses to
/// resume it, so the pane starts fresh. Only when every project folder was read and none has it.
pub fn never_used(pane: &SavedPane, projects: &Path) -> bool {
    let Some(id) = pane.conversation.as_deref().filter(|id| safe_id(id)) else {
        return false;
    };
    let Ok(folders) = std::fs::read_dir(projects) else {
        return false;
    };
    let log = format!("{id}.jsonl");
    let absent = |folder: std::io::Result<std::fs::DirEntry>| {
        folder.is_ok_and(|folder| matches!(folder.path().join(&log).try_exists(), Ok(false)))
    };
    pane.kind == Kind::Claude && folders.into_iter().all(absent)
}

/// The folder a pane may start in: on this PC and there. An empty one is the supervisor's own.
pub fn usable_folder(folder: &str) -> Option<String> {
    if folder.is_empty() {
        return Some(String::new());
    }
    if !is_local(Path::new(folder)) {
        return None;
    }
    let resolved = crate::app::resume::checked_folder(folder).ok()?;
    is_local(Path::new(&resolved)).then_some(resolved)
}
