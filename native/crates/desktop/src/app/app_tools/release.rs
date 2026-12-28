//! Where the next release of the caller's project stands, and a draft of its notes for the person. It reads and
//! suggests; no message from here starts, confirms or continues a release.

use super::{session_tools, Answer, Caller, Msg};
use crate::app::App;
use crate::release_load::{Read, Unsupported};
use crate::release_store::Project;
use crate::release_ui::{AgentAsk, ReleaseMsg, Want};
use dawsha_cli::Reply;
use dawsha_devops::release::{check_counts, Version, NOTES_LIMIT};
use dawsha_devops::watch::Bucket;
use iced::Task;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;

const NAMES: usize = 12;

fn draft_of(app: &App, caller: &Caller, input: &Value) -> Result<Want, String> {
    let notes = input["notes"].as_str().unwrap_or_default();
    let version = match input["version"].as_str().filter(|v| !v.is_empty()) {
        Some(text) => Some(
            Version::parse(text)
                .ok_or("Give the version as three numbers, such as 1.4.0.")?
                .words(),
        ),
        None => None,
    };
    let by = app
        .panes
        .iter()
        .find(|pane| pane.snapshot.session == caller.session)
        .map_or_else(|| "a session".to_owned(), |pane| pane.name.clone());
    Ok(Want::Draft {
        by,
        version,
        notes: notes.to_owned(),
    })
}

pub(super) fn request(
    app: &mut App,
    caller: &Caller,
    tool: &str,
    input: &Value,
    reply: &Sender<Reply>,
) -> Answer {
    let want = match tool {
        "release_draft" => match draft_of(app, caller, input) {
            Ok(want) => want,
            Err(why) => return Answer::Now(Err(why)),
        },
        _ => Want::Status,
    };
    let ask = AgentAsk {
        folder: caller.project.clone(),
        want,
        reply: reply.clone(),
    };
    Answer::Later(Task::done(Msg::Releases(ReleaseMsg::Agent(Box::new(ask)))))
}

/// What `release_status` says, from one read of the project and what is kept for it.
pub(crate) fn status_of(kept: &Project, load: &Result<Read, Unsupported>) -> Result<Value, String> {
    let page = match load {
        Ok(read) => &read.page,
        Err(why) => return Err(format!("{}. {}", why.title, why.words)),
    };
    let pull = page.pull.as_ref().map(|pull| {
        let (passed, running, failed) = check_counts(&pull.checks);
        let failing: Vec<&str> = pull
            .checks
            .iter()
            .filter(|check| check.bucket == Bucket::Fail)
            .take(NAMES)
            .map(|check| check.name.as_str())
            .collect();
        json!({
            "number": pull.number,
            "title": pull.title,
            "checks": { "passed": passed, "running": running, "failed": failed, "failing": failing },
        })
    });
    let notes = kept.notes.as_deref().unwrap_or(&page.drafted);
    let run = kept.run.as_ref().map(|run| {
        let stopped = run.failed.as_ref().map(|failed| failed.message.as_str());
        json!({ "version": run.version, "finished": run.next().is_none(), "so_far": run.so_far(), "stopped": stopped })
    });
    Ok(json!({
        "pull_request": pull,
        "newest_tag": page.newest_tag,
        "chosen_version": kept.version,
        "manifest_versions": page.manifests,
        "notes": notes.chars().take(NOTES_LIMIT).collect::<String>(),
        "suggestion_waiting": kept.suggestion.is_some(),
        "last_run": run,
    }))
}

pub(crate) fn answer(app: &App, reply: &Sender<Reply>, result: Result<Value, String>) {
    session_tools::answer(app, reply, result);
}
