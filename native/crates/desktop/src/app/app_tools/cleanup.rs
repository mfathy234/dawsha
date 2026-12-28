//! What the caller's project left behind, and marks on the Clean up tab. Nothing here ticks or deletes.

use super::{Answer, Caller};
use crate::app::tools::cleanup::{in_use, CleanupMsg};
use crate::app::tools::ToolsMsg;
use crate::app::{App, Msg};
use dawsha_cli::Reply;
use dawsha_workspace::leftovers::{list_leftovers, measure, LeftKind, Leftover, Measured};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// The most items one reply names.
const MAX_ITEMS: usize = 100;
/// The most marks kept.
const MAX_MARKS: usize = 200;
/// How long sizes are counted for one reply.
const MEASURING: Duration = Duration::from_secs(8);

fn kind_word(kind: LeftKind) -> &'static str {
    match kind {
        LeftKind::Worktree => "worktree",
        LeftKind::Build => "build folder",
        LeftKind::Branch => "finished branch",
    }
}

fn described(item: &Leftover, measured: Option<Measured>) -> Value {
    let lock = item
        .lock
        .clone()
        .or_else(|| measured.and_then(|found| found.lock().map(str::to_string)));
    json!({
        "id": item.id,
        "kind": kind_word(item.kind),
        "name": item.name,
        "path": item.path,
        "size_bytes": measured.map(|found| found.bytes),
        "locked": lock.is_some(),
        "reason": lock,
    })
}

/// Sizes of the folders not measured yet, for as long as one reply may take.
fn measured(items: &[Leftover], mut known: HashMap<String, Measured>) -> HashMap<String, Measured> {
    dawsha_winsafe::process_cost::background_thread();
    let deadline = Instant::now() + MEASURING;
    for item in items {
        if item.path.is_empty() || known.contains_key(&item.path) {
            continue;
        }
        let own = item.kind == LeftKind::Worktree;
        let late = || Instant::now() >= deadline;
        if let Some(found) = measure(Path::new(&item.path), own, &late) {
            known.insert(item.path.clone(), found);
        }
    }
    known
}

fn list(app: &App, caller: &Caller, reply: &Sender<Reply>) -> Answer {
    let project = caller.project.clone();
    let busy = in_use(app);
    let known = app.tools.cleanup.sizes.clone();
    let reply = reply.clone();
    let asked = project.clone();
    Answer::Later(crate::work::perform(
        async move {
            let found = list_leftovers(&[asked], &busy, false, None);
            let mut items = found.items;
            let more = items.len().saturating_sub(MAX_ITEMS);
            items.truncate(MAX_ITEMS);
            std::thread::spawn(move || {
                let sizes = measured(&items, known);
                (items, sizes, more)
            })
            .join()
            .unwrap_or_default()
        },
        move |(items, sizes, more)| {
            let ids = items.iter().map(|item| item.id.clone()).collect();
            let listed: Vec<Value> = items
                .iter()
                .map(|item| described(item, sizes.get(&item.path).copied()))
                .collect();
            let value = json!({ "items": listed, "not_listed": more });
            Msg::Tools(ToolsMsg::Cleanup(CleanupMsg::Replied(
                reply, project, ids, value,
            )))
        },
    ))
}

fn suggest(app: &mut App, caller: &Caller, input: &Value) -> Result<Value, String> {
    let by = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == caller.session)
        .map_or_else(|| "a session".to_string(), |pane| pane.name.clone());
    let page = &mut app.tools.cleanup;
    let known: HashSet<&String> = page
        .listed_ids
        .get(&caller.project)
        .into_iter()
        .flatten()
        .collect();
    let (marked, unknown): (Vec<&str>, Vec<&str>) = input["ids"]
        .as_str()
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .partition(|id| known.contains(&id.to_string()));
    if marked.is_empty() {
        return Err("Call cleanup_list first. None of those ids is in its list.".into());
    }
    if page.suggested.len() + marked.len() > MAX_MARKS {
        page.suggested.clear();
    }
    for id in marked.iter().take(MAX_MARKS) {
        page.suggested.insert((*id).to_string(), by.clone());
    }
    Ok(json!({
        "marked": marked.len(),
        "unknown": unknown,
        "note": "Marked on the Clean up tab. Nothing is ticked or deleted; the person decides.",
    }))
}

pub(super) fn request(
    app: &mut App,
    caller: &Caller,
    tool: &str,
    input: &Value,
    reply: &Sender<Reply>,
) -> Answer {
    match tool {
        "cleanup_list" => list(app, caller, reply),
        _ => Answer::Now(suggest(app, caller, input)),
    }
}
