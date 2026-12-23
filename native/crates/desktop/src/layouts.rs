//! Layouts as data: what a saved layout or an automatic snapshot holds (projects, agents, conversation ids
//! and names, never tokens, environment values or typed text), and what restoring one would start.

use crate::frame::project::Project;
use crate::pane::Kind;
use dawsha_core::local_path::is_local;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::path::Path;

/// The longest layout name, in characters.
pub const NAME_MAX: usize = 40;
/// How many named layouts are kept.
pub const MAX_LAYOUTS: usize = 50;
/// The most sessions one layout starts.
const MAX_SESSIONS: usize = 32;
const ID_MAX: usize = 128;

/// One session a saved layout names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The project's id.
    pub project: String,
    /// The folder saved with the pane; saved layouts leave it to the project.
    pub folder: Option<String>,
    /// What ran there.
    pub agent: Kind,
    /// The agent's conversation id, when it was known.
    pub session: Option<String>,
    /// The saved pane it is a tab of, and whether it was the one in front; None for a pane of its own.
    pub tab: Option<(usize, bool)>,
}

/// A running pane, as far as restoring cares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    /// The folder it runs in.
    pub folder: String,
    /// What runs in it.
    pub agent: Kind,
    /// The conversation it was matched to.
    pub session: Option<String>,
    /// The command it was started with.
    pub command: String,
}

/// A running pane to be saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The folder it runs in.
    pub folder: String,
    /// What runs in it.
    pub agent: Kind,
    /// The conversation it was matched to.
    pub session: Option<String>,
    /// The pane's name.
    pub name: String,
    /// Whether it has the focus.
    pub focused: bool,
    /// Which pane it is a tab of: tabs of one pane share this.
    pub pane: u64,
    /// Whether it is the tab in front.
    pub front: bool,
}

/// An entry with its folder checked on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// How the entry is named in a report, such as "Codex in api".
    pub label: String,
    /// What to start.
    pub agent: Kind,
    /// The conversation to resume.
    pub session: Option<String>,
    /// The folder to start in, or why it cannot be used.
    pub folder: Result<String, String>,
    /// The folder as it was saved, before short names and folder links were resolved.
    pub named: String,
    /// The saved pane it is a tab of, and whether it was the one in front.
    pub tab: Option<(usize, bool)>,
}

/// A program to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// What to start.
    pub agent: Kind,
    /// Where.
    pub folder: String,
    /// The arguments after the program.
    pub args: Vec<String>,
    /// The saved pane it is a tab of, and whether it was the one in front.
    pub tab: Option<(usize, bool)>,
}

/// What restoring does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// The sessions to start.
    pub start: Vec<Start>,
    /// The entries that are not started, each with its reason.
    pub skipped: Vec<String>,
}

fn agent_id(agent: Kind) -> &'static str {
    agent.agent().unwrap_or("shell")
}

fn agent_of(id: &str) -> Option<Kind> {
    [Kind::Shell, Kind::Claude, Kind::Codex, Kind::Antigravity]
        .into_iter()
        .find(|kind| agent_id(*kind) == id)
}

/// A conversation id that is safe on a command line: a saved file must not add arguments or commands.
pub(crate) fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ID_MAX
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// The saved layout's id.
pub fn id(layout: &Value) -> &str {
    text(layout, "id").unwrap_or_default()
}

/// The saved layout's name.
pub fn name(layout: &Value) -> &str {
    text(layout, "name").unwrap_or_default()
}

/// "3 panes", as Dawsha 1 words it.
pub fn pane_count_text(count: usize) -> String {
    format!("{count} pane{}", if count == 1 { "" } else { "s" })
}

/// How many panes a layout or workspace has.
pub fn pane_count(workspace: &Value) -> usize {
    list(workspace, "panes").len()
}

/// A layout's name as `dawsha open` takes it without quotes.
pub fn slug(name: &str) -> String {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// The saved layout `query` names: by id, by name in any case, or by its slug.
pub fn find<'a>(saved: &'a [Value], query: &str) -> Option<&'a Value> {
    let wanted = query.trim();
    if wanted.is_empty() {
        return None;
    }
    let lower = wanted.to_lowercase();
    let short = slug(wanted);
    saved
        .iter()
        .find(|layout| id(layout) == wanted)
        .or_else(|| {
            saved
                .iter()
                .find(|layout| name(layout).to_lowercase() == lower)
        })
        .or_else(|| {
            saved
                .iter()
                .find(|layout| !short.is_empty() && slug(name(layout)) == short)
        })
}

/// Reads the settings' `layouts`: entries without a name or panes are dropped, ids stay unique.
pub fn read_saved(value: Option<&Value>) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut layouts = Vec::new();
    let items = value
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    for item in items {
        let Some(object) = item.as_object() else {
            continue;
        };
        let name: String = name(item).trim().chars().take(NAME_MAX).collect();
        if name.is_empty() || list(item, "panes").is_empty() {
            continue;
        }
        let mut unique = match id(item) {
            "" => "layout".to_string(),
            id => id.to_string(),
        };
        while !seen.insert(unique.clone()) {
            unique.push('-');
        }
        let mut object: Map<String, Value> = object.clone();
        object.insert("id".into(), Value::String(unique));
        object.insert("name".into(), Value::String(name));
        layouts.push(Value::Object(object));
        if layouts.len() == MAX_LAYOUTS {
            break;
        }
    }
    layouts
}

/// Why `name` cannot be used, in Dawsha 1's words; `except` is the layout being renamed.
pub fn name_error(name: &str, layouts: &[Value], except: Option<&str>) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Some("Enter a name.".into());
    }
    if trimmed.chars().count() > NAME_MAX {
        return Some(format!("Use at most {NAME_MAX} characters."));
    }
    let wanted = trimmed.to_lowercase();
    if let Some(taken) = layouts
        .iter()
        .find(|layout| Some(id(layout)) != except && self::name(layout).to_lowercase() == wanted)
    {
        return Some(format!(
            "A layout named '{}' already exists.",
            self::name(taken)
        ));
    }
    (except.is_none() && layouts.len() >= MAX_LAYOUTS)
        .then(|| format!("You can keep at most {MAX_LAYOUTS} layouts."))
}

/// The sessions a layout or workspace names, one per tab.
pub fn entries(workspace: &Value) -> Vec<Entry> {
    let mut found = Vec::new();
    for (place, pane) in list(workspace, "panes").iter().enumerate() {
        let tabs = list(pane, "tabs");
        let front = pane.get("activeIndex").and_then(Value::as_u64).unwrap_or(0);
        for (at, tab) in tabs.iter().enumerate() {
            let Some(agent) = text(tab, "agent").and_then(agent_of) else {
                continue;
            };
            let own = |key| text(tab, key).or_else(|| text(pane, key));
            found.push(Entry {
                project: own("projectId").unwrap_or_default().to_string(),
                folder: own("folder").filter(|f| !f.is_empty()).map(str::to_string),
                agent,
                session: text(tab, "sessionId")
                    .filter(|id| agent != Kind::Shell && safe_id(id))
                    .map(str::to_string),
                tab: (tabs.len() > 1).then_some((place, at as u64 == front)),
            });
        }
    }
    found.truncate(MAX_SESSIONS);
    found
}

fn project_of<'a>(projects: &'a [Project], folder: &str) -> Option<&'a Project> {
    projects
        .iter()
        .find(|project| crate::recent::same(&project.folder, folder))
}

/// The workspace to save for the running panes. A `portable` one (a named layout) holds only panes of saved
/// projects and leaves their folder to the project; a snapshot keeps each folder.
pub fn workspace(shown: &[Shown], projects: &[Project], font_size: f32, portable: bool) -> Value {
    let mut panes: Vec<Value> = Vec::new();
    let mut keys = Vec::new();
    let mut focused = 0;
    for pane in shown {
        let project = project_of(projects, &pane.folder);
        if pane.folder.is_empty() || (portable && project.is_none()) {
            continue;
        }
        let mut tab =
            json!({"agent": agent_id(pane.agent), "label": pane.agent.label(), "name": pane.name});
        if let Some(session) = pane.session.as_deref().filter(|id| safe_id(id)) {
            if pane.agent != Kind::Shell {
                tab["sessionId"] = json!(session);
            }
        }
        let project_id = project.map_or_else(|| pane.folder.to_lowercase(), |p| p.id.clone());
        let at = keys
            .iter()
            .position(|key| *key == pane.pane)
            .unwrap_or_else(|| {
                keys.push(pane.pane);
                let mut saved = json!({
                    "projectId": project_id.clone(),
                    "fontSize": font_size,
                    "activeIndex": 0,
                    "tabs": [],
                });
                if !portable {
                    saved["folder"] = json!(pane.folder);
                }
                panes.push(saved);
                panes.len() - 1
            });
        if pane.focused {
            focused = at;
        }
        let saved = &mut panes[at];
        // A tab elsewhere than its pane says where it belongs.
        if saved["projectId"] != json!(project_id) {
            tab["projectId"] = json!(project_id);
        }
        if !portable && saved["folder"] != json!(pane.folder) {
            tab["folder"] = json!(pane.folder);
        }
        let count = list(saved, "tabs").len();
        if pane.front {
            saved["activeIndex"] = json!(count);
        }
        if let Some(tabs) = saved["tabs"].as_array_mut() {
            tabs.push(tab);
        }
    }
    json!({"focusedIndex": focused, "panes": panes})
}

fn usable(folder: &str) -> Result<String, String> {
    let refused = || "network and device folders are not opened".to_string();
    if !is_local(Path::new(folder)) {
        return Err(refused());
    }
    let resolved = crate::app::resume::checked_folder(folder)
        .map_err(|_| format!("its folder is missing: {folder}"))?;
    if !is_local(Path::new(&resolved)) {
        return Err(refused());
    }
    Ok(resolved)
}

/// Looks at each entry's folder on disk. Call it off the window's thread.
pub fn check(entries: &[Entry], projects: &[Project]) -> Vec<Checked> {
    entries
        .iter()
        .map(|entry| {
            let project = projects.iter().find(|p| p.id == entry.project);
            let folder = entry
                .folder
                .clone()
                .or_else(|| project.map(|p| p.folder.clone()));
            let place = project
                .map(|p| p.name.clone())
                .or_else(|| folder.as_deref().map(crate::recent::label));
            let label = match place {
                Some(place) => format!("{} in {place}", entry.agent.label()),
                None => entry.agent.label().to_string(),
            };
            Checked {
                label,
                agent: entry.agent,
                session: entry.session.clone(),
                named: folder.clone().unwrap_or_default(),
                tab: entry.tab,
                folder: folder
                    .map_or_else(|| Err("its project was removed".into()), |f| usable(&f)),
            }
        })
        .collect()
}

fn folder_key(folder: &str) -> String {
    crate::recent::clean(folder)
        .unwrap_or_default()
        .to_lowercase()
}

fn holds(open: &Open, session: &str) -> bool {
    open.session.as_deref() == Some(session)
        || open.command.split_whitespace().any(|word| word == session)
}

/// Whether no Claude session has continued in this folder yet, by either of its names; from now on one has.
fn first_here(continued: &mut HashSet<String>, folder: &str, named: &str) -> bool {
    let resolved = continued.insert(folder_key(folder));
    let saved = continued.insert(folder_key(named)) || folder_key(folder) == folder_key(named);
    resolved && saved
}

/// What to start beside the running panes. Nothing that is already open is started twice, and only one
/// Claude session per folder continues the latest conversation.
pub fn plan(checked: &[Checked], open: &[Open]) -> Plan {
    let mut used = vec![false; open.len()];
    let mut skipped: Vec<Option<String>> = vec![None; checked.len()];
    let mut named = HashSet::new();
    let mut continued: HashSet<String> = open
        .iter()
        .filter(|pane| pane.agent == Kind::Claude)
        .map(|pane| folder_key(&pane.folder))
        .collect();
    // Entries that name a conversation claim their open pane first.
    for (i, entry) in checked.iter().enumerate() {
        let (Ok(folder), Some(session)) = (&entry.folder, entry.session.as_deref()) else {
            continue;
        };
        if entry.agent == Kind::Claude {
            continued.insert(folder_key(folder));
            continued.insert(folder_key(&entry.named));
        }
        let held = open
            .iter()
            .position(|pane| pane.agent == entry.agent && holds(pane, session));
        if let Some(at) = held {
            used[at] = true;
        }
        if held.is_some() || !named.insert(session.to_string()) {
            skipped[i] = Some("already open".into());
        }
    }
    let mut plan = Plan::default();
    for (i, entry) in checked.iter().enumerate() {
        let folder = match &entry.folder {
            Ok(folder) => folder,
            Err(why) => {
                plan.skipped.push(format!("{} ({why})", entry.label));
                continue;
            }
        };
        if entry.session.is_none() {
            let same = (0..open.len()).find(|&at| {
                !used[at]
                    && open[at].agent == entry.agent
                    && [folder, &entry.named]
                        .into_iter()
                        .any(|name| crate::recent::same(&open[at].folder, name))
            });
            if let Some(at) = same {
                used[at] = true;
                skipped[i] = Some("already open".into());
            }
        }
        if let Some(why) = &skipped[i] {
            plan.skipped.push(format!("{} ({why})", entry.label));
            continue;
        }
        let args = match (entry.agent, entry.session.as_deref()) {
            (Kind::Claude, Some(id)) | (Kind::Antigravity, Some(id)) => {
                vec!["-r".into(), id.into()]
            }
            (Kind::Codex, Some(id)) => vec!["resume".into(), id.into()],
            (Kind::Claude, None) if first_here(&mut continued, folder, &entry.named) => {
                vec!["--continue".into()]
            }
            _ => Vec::new(),
        };
        plan.start.push(Start {
            agent: entry.agent,
            folder: folder.clone(),
            args,
            tab: entry.tab,
        });
    }
    plan
}
