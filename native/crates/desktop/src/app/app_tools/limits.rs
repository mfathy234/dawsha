//! The order agents take over at a usage limit, and another order for the person to accept.

use super::{Answer, Caller};
use crate::app::limit_switch::{has_room, Suggestion};
use crate::app::App;
use crate::limit_switch::{ids_of, How};
use dawsha_cli::Reply;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;

const SUGGESTED: &str =
    "Suggested. The person sees it under Switch order on the Orchestrator page; nothing changed.";

pub(super) fn request(
    app: &mut App,
    caller: &Caller,
    tool: &str,
    input: &Value,
    _reply: &Sender<Reply>,
) -> Answer {
    if tool == "limits_order" {
        return Answer::Now(Ok(order(app)));
    }
    Answer::Now(suggest(app, caller, input))
}

fn order(app: &App) -> Value {
    let settings = &app.settings.limit_switch;
    let order: Vec<Value> = settings
        .order
        .iter()
        .map(|item| {
            let known = item.about();
            json!({
                "id": known.id,
                "name": known.name,
                "kindOfWork": known.does,
                "on": item.on,
                "hasRoom": has_room(app, known),
            })
        })
        .collect();
    let how = match settings.how {
        How::Switch => "switch",
        How::Ask => "ask",
    };
    json!({
        "order": order,
        "orchestratorTasks": how,
        "sessionsThePersonStarted": "ask",
    })
}

fn suggest(app: &mut App, caller: &Caller, input: &Value) -> Result<Value, String> {
    let order = ids_of(input["order"].as_str().unwrap_or_default())?;
    app.limit_switch.suggestion = Some(Suggestion {
        order,
        why: input["why"].as_str().unwrap_or_default().to_owned(),
        project: caller.project.clone(),
    });
    app.status = "A session suggests another switch order. Open Switch order to see it.".into();
    Ok(json!({ "said": SUGGESTED }))
}
