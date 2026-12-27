//! The window's side of `dawsha-knowledge`, and what a new session is started with. Who calls is proven by the pane's
//! secret, the project is the one its folder belongs to, and nothing a call says changes either.

use super::knowledge::{source_of, KnowledgeMsg};
use super::{session_tools::answer, App, Msg};
use crate::knowledge_settings::KnowledgeSettings;
use crate::knowledge_work::{name_of, place_of, refresh_start};
use crate::mcp_attach;
use crate::pane::{Kind, Pane};
use dawsha_cli::knowledge_mcp::{INSTRUCTIONS, TOOLS};
use dawsha_cli::Reply;
use dawsha_core::ids::SessionId;
use dawsha_knowledge::{
    parse_label,
    place::{self, Place},
    start, Draft, Error, Fact, Hit, Kind as FactKind, Mark, Query, Reader, Saved, Source, State,
    Store,
};
use iced::Task;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

const OFF: &str = "Knowledge is off for this project. The person can turn it on in Dawsha.";
const TOOL_OFF: &str = "This facts tool is off. The person can turn it on under MCP in Dawsha.";
const AGENT_OFF: &str = "Knowledge is off for this agent. The person can turn it on in Dawsha.";
const HOW: &str = "Use the tools of the dawsha-knowledge MCP server.";
const UNREADABLE: &str = "No project by that name can be read from here.";
const NOT_READY: &str = "Dawsha cannot keep facts right now.";

/// Finds the project of a launch before its program runs, keeps it for the pane, and gives the arguments of
/// [`start_args`]. A restored pane brings the project it was first launched in.
pub(super) fn launch_args(app: &mut App, kind: Kind, cwd: &str) -> Vec<String> {
    let restored = app.knowledge.restoring.take();
    if app.knowledge.folder.is_none() || cwd.is_empty() {
        return Vec::new();
    }
    let at = restored.unwrap_or_else(|| resolve(app, cwd));
    app.knowledge.launched.insert(place::key(cwd), at.clone());
    start_args(app, kind, cwd, &at)
}

fn resolve(app: &App, cwd: &str) -> Place {
    let home = app.knowledge.home.as_deref();
    place_of(cwd, &app.settings.project_folders(), home)
}

/// Gives a pane its project once, when it appears; nothing a session does later moves it.
pub(super) fn pin(app: &App, pane: &mut Pane) {
    if pane.place.is_some() || app.knowledge.folder.is_none() {
        return;
    }
    let launched = pane.launch.as_ref().map(|launch| launch.cwd.as_str());
    let Some(cwd) = launched.and_then(crate::recent::clean) else {
        return;
    };
    let held = app.knowledge.launched.get(&place::key(&cwd)).cloned();
    pane.place = Some(held.unwrap_or_else(|| resolve(app, &cwd)));
}

/// Whether Knowledge is on for a session in `cwd`: for its project, and for every added project that holds the folder,
/// so a repository made inside or around one does not switch it back on.
fn on_here(settings: &KnowledgeSettings, at: &Place, cwd: &str, projects: &[String]) -> bool {
    settings.is_on(&at.key)
        && projects
            .iter()
            .filter(|added| {
                let held = std::slice::from_ref(*added);
                crate::agent_control::rules::project_for_folder(held, cwd).is_some()
            })
            .all(|added| settings.is_on(&place::key(added)))
}

/// The arguments a new pane in `cwd` gets for Knowledge: the server, and for Claude the file of facts. A resumed or
/// restored session is started the same way.
fn start_args(app: &App, kind: Kind, cwd: &str, at: &Place) -> Vec<String> {
    let settings = &app.settings.knowledge;
    let wanted = settings.for_agent(kind) && app.settings.session_tools.any_knowledge();
    let (Some(entries), true) = (&app.session_tools.entries, wanted && !cwd.is_empty()) else {
        return Vec::new();
    };
    let project = &at.key;
    let wide = place::too_wide(project, app.knowledge.home.as_deref());
    if wide || !on_here(settings, at, cwd, &app.settings.project_folders()) {
        return Vec::new();
    }
    let mut args = mcp_attach::knowledge_args(&entries.knowledge, kind);
    if kind == Kind::Claude && settings.give_at_start {
        args.extend(
            app.knowledge
                .folder
                .as_deref()
                .and_then(|folder| facts_file(folder, project)),
        );
    }
    args
}

/// The flag that adds the project's facts to Claude's system prompt. The file is kept up to date as facts change; a
/// project without one gets the fixed line about searching.
fn facts_file(folder: &Path, project: &str) -> Option<String> {
    let mut file = start::file(folder, project);
    if !file.is_file() {
        file = start::empty_file(folder);
        // Without the file the session starts without the line; the next refresh writes it again.
        if !file.is_file() && start::write(&file, &start::empty().text).is_err() {
            return None;
        }
    }
    let path = file.to_string_lossy();
    // The value passes through `cmd.exe` when the agent is a script.
    (!path.contains(['%', '"'])).then(|| format!("--append-system-prompt-file={path}"))
}

/// One authenticated call, with everything the work off the window's thread needs.
struct Call {
    folder: PathBuf,
    cwd: String,
    at: Place,
    projects: Vec<String>,
    home: Option<PathBuf>,
    settings: KnowledgeSettings,
    source: Source,
    kind: Kind,
    now: i64,
}

/// What a call gave back; `waiting` is set when it changed a fact.
#[derive(Debug, Clone)]
pub struct Answer {
    pub result: Result<Value, String>,
    pub waiting: Option<usize>,
}

fn caller(app: &App, session: SessionId, agent: &str) -> Result<Call, String> {
    let folder = app.knowledge.folder.clone().ok_or(NOT_READY)?;
    let pane = app.panes.iter().find(|p| p.snapshot.session == session);
    let no_project = "This session has no folder, so it has no project.";
    let at = pane.and_then(|pane| pane.place.clone()).ok_or(no_project)?;
    let cwd = pane
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone())
        .unwrap_or_default();
    let source = source_of(app, session).ok_or(HOW)?;
    let kind = super::notebook_links::kind_of(agent).ok_or(HOW)?;
    Ok(Call {
        folder,
        cwd,
        at,
        projects: app.settings.project_folders(),
        home: app.knowledge.home.clone(),
        settings: app.settings.knowledge.clone(),
        source,
        kind,
        now: crate::services::now_millis(),
    })
}

/// Refuses a tool that is switched off. The start words are no tool: a switch only shortens them.
fn allowed(app: &App, word: &str, kind: Kind) -> Result<(), String> {
    let tool = match word {
        "search" => 0,
        "save" => 1,
        "mark" => 2,
        "start" => return Ok(()),
        _ => return Err(HOW.into()),
    };
    debug_assert!(tool < TOOLS.len());
    if !app.settings.knowledge.for_agent(kind) {
        return Err(AGENT_OFF.into());
    }
    match app.settings.session_tools.knowledge_tool(tool) {
        true => Ok(()),
        false => Err(TOOL_OFF.into()),
    }
}

/// Answers one `knowledge` request of an authenticated agent pane. The work is done off the window's thread.
pub(super) fn request(
    app: &mut App,
    words: &[&str],
    session: SessionId,
    agent: &str,
    reply: Sender<Reply>,
) -> Task<Msg> {
    let word = words.first().copied().unwrap_or_default();
    let call = caller(app, session, agent).and_then(|call| {
        allowed(app, word, call.kind)?;
        Ok(call)
    });
    let call = match call {
        Ok(call) => call,
        Err(why) => {
            answer(app, &reply, Err(why));
            return Task::none();
        }
    };
    let word = word.to_owned();
    let input = words.get(1).map(|text| text.to_string());
    crate::work::perform(
        async move { run(&call, &word, input.as_deref()) },
        move |done| Msg::Knowledge(KnowledgeMsg::Answered(reply, Box::new(done))),
    )
}

fn said(error: Error) -> String {
    error.to_string()
}

fn run(call: &Call, word: &str, input: Option<&str>) -> Answer {
    let at = &call.at;
    let wide = place::too_wide(&at.key, call.home.as_deref());
    if word == "start" {
        let result = Ok(json!({ "instructions": instructions(call, at) }));
        return Answer {
            result,
            waiting: None,
        };
    }
    let mut waiting = None;
    let result = (|| {
        if wide {
            return Err(place::NOT_A_PROJECT.to_string());
        }
        if !on_here(&call.settings, at, &call.cwd, &call.projects) {
            return Err(OFF.to_string());
        }
        let input: Value =
            serde_json::from_str(input.unwrap_or_default()).map_err(|_| HOW.to_string())?;
        let mut store = Store::open(&call.folder)
            .map_err(said)?
            .allowing(call.settings.most());
        match word {
            "search" => search(&mut store, call, at, &input),
            "save" => {
                let saved = save(&mut store, call, at, &input)?;
                waiting = Some(store.waiting().map_err(said)?);
                Ok(saved)
            }
            "mark" => {
                let marked = mark(&mut store, call, at, &input)?;
                waiting = Some(store.waiting().map_err(said)?);
                Ok(marked)
            }
            _ => Err(HOW.to_string()),
        }
    })();
    Answer { result, waiting }
}

/// What the session is told as it starts. Claude has the facts in its system prompt already, so it gets them once.
fn instructions(call: &Call, at: &Place) -> String {
    let settings = &call.settings;
    let gives = call.kind != Kind::Claude
        && settings.for_agent(call.kind)
        && settings.give_at_start
        && on_here(settings, at, &call.cwd, &call.projects)
        && !place::too_wide(&at.key, call.home.as_deref());
    let facts = gives
        .then(|| Store::open(&call.folder).and_then(|s| s.start(&at.key, &at.root, call.now)))
        .and_then(Result::ok);
    match facts {
        // The facts come first: an agent may keep only the start of these words.
        Some(given) => format!("{}\n\n{INSTRUCTIONS}", given.text),
        None => INSTRUCTIONS.to_string(),
    }
}

/// The projects this one may read, by the name an agent asks for them with.
fn readable(call: &Call, key: &str) -> Vec<(String, Place)> {
    let mut found: Vec<(String, Place)> = Vec::new();
    for folder in &call.projects {
        let other = place_of(folder, &call.projects, call.home.as_deref());
        let held = found.iter().any(|(_, held)| held.key == other.key);
        let allowed = other.key != key
            && !place::too_wide(&other.key, call.home.as_deref())
            && call.settings.may_read(key, &other.key)
            && call.settings.is_on(&other.key);
        if held || !allowed {
            continue;
        }
        let base = name_of(folder);
        let same = found
            .iter()
            .filter(|(name, _)| {
                name.split(" (")
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&base))
            })
            .count();
        let name = match same {
            0 => base,
            n => format!("{base} ({})", n + 1),
        };
        found.push((name, other));
    }
    found
}

fn date(at: i64) -> Option<String> {
    chrono::DateTime::from_timestamp_millis(at)
        .filter(|_| at > 0)
        .map(|at| at.format("%Y-%m-%d").to_string())
}

fn from(fact: &Fact) -> String {
    match date(fact.created_at) {
        Some(day) if fact.source.agent != "you" => format!("{}, {day}", fact.source.name()),
        _ => fact.source.name().to_string(),
    }
}

fn hit_json(hit: &Hit, titles: bool) -> Value {
    let fact = &hit.fact;
    let mut row = json!({
        "id": fact.label(),
        "kind": fact.kind.word(),
        "title": fact.title,
        "reviewed": fact.state == State::Kept,
        "from": from(fact),
    });
    if let Some(doubt) = &hit.doubt {
        row["doubt"] = doubt.as_str().into();
    }
    if titles {
        return row;
    }
    let files: Vec<&str> = fact.files.iter().map(|file| file.path.as_str()).collect();
    for (key, value) in [("body", &fact.body), ("why", &fact.why)] {
        if !value.is_empty() {
            row[key] = value.as_str().into();
        }
    }
    if !files.is_empty() {
        row["files"] = json!(files);
    }
    if let Some(day) = date(fact.confirmed_at) {
        row["confirmed"] = day.into();
    }
    if !hit.changed.is_empty() {
        let changed = hit.changed.join(", ");
        row["check"] = format!("{changed} changed since this was confirmed").into();
    }
    row
}

fn search(store: &mut Store, call: &Call, at: &Place, input: &Value) -> Result<Value, String> {
    let others = readable(call, &at.key);
    let asked = input["project"].as_str().filter(|name| !name.is_empty());
    let other = match asked {
        Some(name) => Some(
            others
                .iter()
                .find(|(held, _)| held.eq_ignore_ascii_case(name))
                .map(|(_, place)| place)
                .ok_or(UNREADABLE)?,
        ),
        None => None,
    };
    let (project, root) = match other {
        Some(place) => (&place.key, &place.root),
        None => (&at.key, &at.checkout),
    };
    let reader = Reader {
        project,
        root,
        source: &call.source,
        other: other.is_some(),
    };
    let query = Query {
        words: input["query"].as_str().unwrap_or_default().to_string(),
        kind: input["kind"].as_str().and_then(FactKind::parse),
        file: input["file"]
            .as_str()
            .filter(|_| other.is_none())
            .map(str::to_string),
    };
    let found = store.search(reader, &query, call.now).map_err(said)?;
    let facts: Vec<Value> = found
        .facts
        .iter()
        .map(|hit| hit_json(hit, found.titles))
        .collect();
    let names: Vec<&str> = others.iter().map(|(name, _)| name.as_str()).collect();
    Ok(json!({ "facts": facts, "more": found.more, "others": names }))
}

fn draft(input: &Value) -> Result<Draft, String> {
    let text = |key: &str| input[key].as_str().unwrap_or_default().to_string();
    let kind = FactKind::parse(&text("kind")).ok_or(HOW)?;
    let replaces = match input["replaces"].as_str().filter(|id| !id.is_empty()) {
        Some(id) => Some(parse_label(id).ok_or("Give the id of the fact to replace.")?),
        None => None,
    };
    Ok(Draft {
        body: text("body"),
        why: text("why"),
        files: input["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        replaces,
        ..Draft::new(kind, text("title"))
    })
}

fn save(store: &mut Store, call: &Call, at: &Place, input: &Value) -> Result<Value, String> {
    let draft = draft(input)?;
    let mask = &crate::ask_mask::mask_secrets;
    let saved = store
        .propose(&at.key, &at.checkout, &draft, &call.source, mask, call.now)
        .map_err(said)?;
    Ok(match saved {
        Saved::Waiting(fact) => json!({ "id": fact.label(), "state": "waiting for the person" }),
        Saved::Similar(facts) => {
            let similar: Vec<Value> = facts
                .iter()
                .map(|fact| json!({ "id": fact.label(), "title": fact.title }))
                .collect();
            json!({
                "saved": false,
                "similar": similar,
                "next": "Confirm one with knowledge_mark, or save again with replaces to change it.",
            })
        }
    })
}

fn mark(store: &mut Store, call: &Call, at: &Place, input: &Value) -> Result<Value, String> {
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    let how = Mark::parse(text("as")).ok_or(HOW)?;
    let mask = &crate::ask_mask::mask_secrets;
    let fact = store
        .mark(
            &at.key,
            &at.checkout,
            text("id"),
            how,
            text("note"),
            &call.source,
            mask,
            call.now,
        )
        .map_err(said)?;
    refresh_start(
        store,
        &call.folder,
        &at.key,
        &at.root,
        &call.settings,
        call.now,
    )?;
    Ok(json!({ "id": fact.label(), "noted": text("as") }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn a_new_session_gets_knowledge_only_when_the_project_and_agent_have_it_on() {
        let base = std::env::temp_dir().join(format!("dawsha-start-args-{}", std::process::id()));
        let project = base.join("shop");
        std::fs::create_dir_all(&project).expect("folder");
        let program = base.join("dawsha.exe");
        std::fs::write(&program, b"x").expect("program");
        let mut app = App::new(None, String::new(), Settings::default());
        app.session_tools.entries = mcp_attach::prepare_session(&base, program).ok();
        app.knowledge.folder = Some(base.join("data"));
        let cwd = project.display().to_string();
        let prompt = "--append-system-prompt-file=";
        let claude = launch_args(&mut app, Kind::Claude, &cwd);
        assert!(claude.iter().any(|arg| arg.starts_with(prompt)));
        let codex = launch_args(&mut app, Kind::Codex, &cwd);
        assert!(codex.iter().any(|arg| arg.contains("dawsha-knowledge")));
        assert!(!codex.iter().any(|arg| arg.starts_with(prompt)));
        assert!(launch_args(&mut app, Kind::Antigravity, &cwd).is_empty());
        let key = place_of(&cwd, &[], None).key;
        app.settings.knowledge = app.settings.knowledge.with_project(&key, false);
        assert!(launch_args(&mut app, Kind::Claude, &cwd).is_empty());
        assert!(launch_args(&mut app, Kind::Codex, &cwd).is_empty());
        // What is left of a temp folder does not fail a test.
        let _ = std::fs::remove_dir_all(&base);
    }
}
