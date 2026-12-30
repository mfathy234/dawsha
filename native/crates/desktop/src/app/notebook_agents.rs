//! The window's side of `dawsha-notes`. A session sees the items of its own project and the general ones, never a hidden
//! one; it changes the words only of items its agent added, and deletes nothing.

use super::{notebook, notebook_links as links, App, Msg};
use crate::home_todos::{self as todos, HomeTodo};
use crate::note_blocks as blocks;
use crate::notebook::{self as data, Link, Linked};
use dawsha_cli::notes_mcp::{BODY_MAX, TITLE_MAX, TOOLS};
use dawsha_core::ids::SessionId;
use iced::Task;
use serde_json::{json, Value};

const PREVIEW: usize = 500;
const DONE_SHOWN: usize = 30;
const NONE: &str = "No such item. Read them with notes_list.";
const OFF: &str = "This notes tool is off. The person can turn it on under MCP in Dawsha.";
const HOW: &str = "Use the tools of the dawsha-notes MCP server.";

/// Who an item added by the agent of a pane is from.
pub(crate) fn author(agent: &str) -> &'static str {
    match agent {
        "claude" => "Claude",
        "codex" => "Codex",
        "agy" => "Antigravity",
        _ => "An agent",
    }
}

/// The calling pane, as the window knows it.
struct Caller<'a> {
    session: SessionId,
    folder: &'a str,
    author: &'static str,
}

impl Caller<'_> {
    fn sees<'a>(&self, app: &'a App, id: &str) -> Result<&'a HomeTodo, String> {
        notebook::find(app, id)
            .filter(|item| data::visible_to(item, self.folder))
            .ok_or_else(|| NONE.to_string())
    }

    /// The open agent sessions of this project.
    fn sessions(&self, app: &App) -> Vec<(usize, Linked)> {
        app.panes
            .iter()
            .enumerate()
            .filter(|(_, pane)| !pane.ended())
            .filter(|(_, pane)| {
                links::pane_project(app, pane.snapshot.session)
                    .is_some_and(|project| crate::recent::same(&project, self.folder))
            })
            .filter_map(|(index, _)| Some((index, links::session_link(app, index)?)))
            .collect()
    }
}

/// Only links to this project's sessions, so that nothing is learned of another one.
fn links_json(app: &App, caller: &Caller, item: &HomeTodo) -> Value {
    let sessions = caller.sessions(app);
    Value::Array(
        item.links
            .iter()
            .filter_map(|link| match &link.to {
                Link::Session { id } => {
                    let index = links::pane_of(app, id)?;
                    let (_, held) = sessions.iter().find(|(at, _)| *at == index)?;
                    let Link::Session { id } = &held.to else {
                        return None;
                    };
                    Some(json!({ "session": id, "name": held.name }))
                }
                Link::Task { run, task } => Some(json!({ "run": run, "task": task })),
            })
            .collect(),
    )
}

fn item_json(app: &App, caller: &Caller, item: &HomeTodo, whole: bool) -> Value {
    let text = blocks::for_agents(&item.body);
    let body: String = if whole {
        text.clone()
    } else {
        text.chars().take(PREVIEW).collect()
    };
    let mut row = json!({
        "id": item.id,
        "kind": if item.note { "note" } else { "task" },
        "title": item.text,
        "project": if item.project.is_some() { "this" } else { "general" },
        "addedBy": item.author.as_deref().unwrap_or("the person"),
        "yours": item.author.as_deref() == Some(caller.author),
        "links": links_json(app, caller, item),
    });
    if !item.note {
        row["done"] = item.done.into();
    }
    if !body.is_empty() {
        row["cut"] = (body.len() < text.len()).into();
        row["body"] = body.into();
    }
    row
}

fn list(app: &App, caller: &Caller, id: Option<&str>) -> Result<Value, String> {
    if let Some(id) = id {
        let item = caller.sees(app, id)?;
        return Ok(item_json(app, caller, item, true));
    }
    let mut done = 0;
    let items: Vec<Value> = app
        .settings
        .home_todos
        .iter()
        .filter(|item| data::visible_to(item, caller.folder))
        .filter(|item| {
            done += usize::from(item.done);
            !item.done || done <= DONE_SHOWN
        })
        .map(|item| item_json(app, caller, item, false))
        .collect();
    let sessions: Vec<Value> = caller
        .sessions(app)
        .into_iter()
        .filter_map(|(index, link)| {
            let Link::Session { id } = link.to else {
                return None;
            };
            let this = app.panes[index].snapshot.session == caller.session;
            Some(json!({ "id": id, "name": link.name, "agent": link.agent, "this": this }))
        })
        .collect();
    Ok(json!({ "items": items, "sessions": sessions }))
}

fn title(value: &Value) -> Result<Option<String>, String> {
    match value.get("title") {
        None => Ok(None),
        Some(title) => title
            .as_str()
            .filter(|title| title.chars().count() <= TITLE_MAX)
            .and_then(data::clean_title)
            .map(Some)
            .ok_or_else(|| format!("Give a title of 1 to {TITLE_MAX} characters.")),
    }
}

fn body(value: &Value) -> Result<Option<String>, String> {
    match value.get("body") {
        None => Ok(None),
        Some(body) => body
            .as_str()
            .filter(|body| body.chars().count() <= BODY_MAX)
            .map(|body| Some(data::clean_body(body)))
            .ok_or_else(|| format!("Give a text of at most {BODY_MAX} characters.")),
    }
}

fn parsed(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|_| HOW.to_string())
}

fn this_link(app: &App, caller: &Caller) -> Option<Linked> {
    let index = app
        .panes
        .iter()
        .position(|pane| pane.snapshot.session == caller.session)?;
    links::session_link(app, index)
}

fn add(app: &mut App, caller: &Caller, words: &str) -> Result<(String, Task<Msg>), String> {
    let value = parsed(words)?;
    let title = title(&value)?.ok_or(HOW)?;
    let link = value["link"]
        .as_bool()
        .unwrap_or(false)
        .then(|| this_link(app, caller))
        .flatten();
    let project = Some(caller.folder.to_string())
        .filter(|folder| !folder.is_empty() && value["general"].as_bool() != Some(true));
    let item = HomeTodo {
        text: title,
        note: value["kind"].as_str() == Some("note"),
        body: body(&value)?
            .map(|text| blocks::from_agent("", &text))
            .unwrap_or_default(),
        project,
        links: link.into_iter().collect(),
        author: Some(caller.author.to_string()),
        created_at: crate::services::now_millis(),
        ..HomeTodo::default()
    };
    let next = todos::put(&app.settings.home_todos, item);
    if next.len() <= app.settings.home_todos.len() {
        return Err("The list is full. The person can delete or clear items.".into());
    }
    let id = next[0].id.clone();
    // The workshop shows it: the worker writes a note and hangs it up.
    *app.notes_by.entry(caller.session).or_insert(0) += 1;
    Ok((id, notebook::commit(app, next)))
}

fn set(app: &mut App, id: &str, how: impl Fn(&HomeTodo) -> HomeTodo) -> Task<Msg> {
    let now = crate::services::now_millis();
    let next = data::changed(&app.settings.home_todos, id, now, how);
    let saved = notebook::commit(app, next);
    notebook::reread(app, id);
    saved
}

fn edit(app: &mut App, caller: &Caller, id: &str, words: &str) -> Result<Task<Msg>, String> {
    let item = caller.sees(app, id)?;
    if item.author.as_deref() != Some(caller.author) {
        return Err("You can only change the words of items you added.".into());
    }
    let value = parsed(words)?;
    let title = title(&value)?;
    let body = body(&value)?.map(|text| blocks::from_agent(&item.body, &text));
    if body.as_ref().is_some_and(|b| b.chars().count() > BODY_MAX) {
        return Err(
            "This text and the person's drawings do not fit in the note. Shorten it.".into(),
        );
    }
    Ok(set(app, id, |item| HomeTodo {
        text: title.clone().unwrap_or_else(|| item.text.clone()),
        body: body.clone().unwrap_or_else(|| item.body.clone()),
        ..item.clone()
    }))
}

fn check(app: &mut App, caller: &Caller, id: &str, done: bool) -> Result<Task<Msg>, String> {
    if caller.sees(app, id)?.note {
        return Err("Only a task can be checked off.".into());
    }
    Ok(set(app, id, |item| HomeTodo {
        done,
        ..item.clone()
    }))
}

fn link(app: &mut App, caller: &Caller, id: &str, words: &str) -> Result<Task<Msg>, String> {
    let item = caller.sees(app, id)?;
    if item.links.len() >= data::LINKS_MAX {
        return Err("This item has no room for another link.".into());
    }
    let value = parsed(words)?;
    let link = match value["session"].as_str() {
        Some("this") => this_link(app, caller),
        Some(wanted) => caller
            .sessions(app)
            .into_iter()
            .map(|(_, link)| link)
            .find(|link| link.to == Link::Session { id: wanted.into() }),
        None => {
            let (run, task) = (value["run"].as_str(), value["task"].as_str());
            let to = run.zip(task).map(|(run, task)| Link::Task {
                run: run.to_string(),
                task: task.to_string(),
            });
            links::targets(app)
                .into_iter()
                .map(|target| target.link)
                .find(|link| Some(&link.to) == to.as_ref())
        }
    }
    .ok_or("No such session or task. Read the sessions with notes_list.")?;
    Ok(set(app, id, |item| data::linked(item, link.clone())))
}

/// Answers one `notes` request of an authenticated agent pane.
pub(super) fn request(
    app: &mut App,
    words: &[&str],
    session: SessionId,
    folder: &str,
    agent: &str,
) -> (Result<Value, String>, Task<Msg>) {
    let tool = match words {
        ["list", ..] => 0,
        ["add", _] => 1,
        ["edit", _, _] => 2,
        ["check", _, _] => 3,
        ["link", _, _] => 4,
        _ => return (Err(HOW.into()), Task::none()),
    };
    debug_assert!(tool < TOOLS.len());
    if !app.settings.session_tools.note_tool(tool) {
        return (Err(OFF.into()), Task::none());
    }
    let caller = Caller {
        session,
        folder,
        author: author(agent),
    };
    let done = match words {
        ["list"] => return (list(app, &caller, None), Task::none()),
        ["list", id] => return (list(app, &caller, Some(id)), Task::none()),
        ["add", item] => add(app, &caller, item),
        ["edit", id, change] => edit(app, &caller, id, change).map(|task| (id.to_string(), task)),
        ["check", id, done] => {
            check(app, &caller, id, *done == "true").map(|task| (id.to_string(), task))
        }
        ["link", id, to] => link(app, &caller, id, to).map(|task| (id.to_string(), task)),
        _ => Err(HOW.into()),
    };
    match done {
        Ok((id, task)) => {
            notebook::settle(app);
            (list(app, &caller, Some(&id)), task)
        }
        Err(error) => (Err(error), Task::none()),
    }
}
