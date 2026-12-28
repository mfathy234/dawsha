//! The approved mockup of a check beside the built screen: an agent suggests one and reads what differs. Only the
//! person makes a picture the mockup, sends places back or says it looks right.

use super::{Answer, Caller};
use crate::app::turns::{folder_of, tried_on, MockupMsg, TurnMsg, TRIED_OFF};
use crate::app::{App, Msg};
use crate::mockup::{self, By, Compared, PLACES_MAX};
use crate::tried::{self, Tried};
use dawsha_cli::Reply;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::mpsc::Sender;

const NO_CHECK: &str =
    "No check of this session has that title. Show one with checks_show, then use its title.";
const NO_MOCKUP: &str = "No mockup is approved for this check. Suggest one with mockup_suggest.";
const LOOKING: &str = "The places are still being found. Ask again in a moment.";

pub(super) fn request(
    app: &mut App,
    caller: &Caller,
    tool: &str,
    input: &Value,
    reply: &Sender<Reply>,
) -> Answer {
    if !app.settings.session_tools.checks || !tried_on(app, caller.session) {
        return Answer::Now(Err(TRIED_OFF.into()));
    }
    let title = input["check"].as_str().unwrap_or_default().to_owned();
    if app.turns.tries.get(caller.session, &title).is_none() {
        return Answer::Now(Err(NO_CHECK.into()));
    }
    if tool == "mockup_suggest" {
        let path = input["path"].as_str().unwrap_or_default().to_owned();
        return suggest(app, caller, title, path, reply);
    }
    let names = input["names"].as_str().unwrap_or_default();
    Answer::Now(compare(app, caller, &title, names))
}

/// Reads the picture off the window's thread; the reply goes out once it is read.
fn suggest(
    app: &App,
    caller: &Caller,
    title: String,
    path: String,
    reply: &Sender<Reply>,
) -> Answer {
    let session = caller.session;
    let Some(folder) = folder_of(app, session).map(PathBuf::from) else {
        return Answer::Now(Err("Pictures cannot be read from this folder.".into()));
    };
    let reply = reply.clone();
    Answer::Later(crate::work::perform(
        async move {
            let shot = tried::shot(&path, &folder, &std::env::temp_dir())?;
            Ok((shot, path))
        },
        move |result| {
            Msg::Turn(TurnMsg::Mockup(MockupMsg::Suggested(
                session,
                title.clone(),
                Box::new(result),
                reply.clone(),
            )))
        },
    ))
}

/// Takes the agent's names for the places, then says where they are.
fn compare(app: &mut App, caller: &Caller, title: &str, names: &str) -> Result<Value, String> {
    let tried = app.turns.tries.get_mut(caller.session, title);
    let tried = tried.ok_or(NO_CHECK)?;
    let right = tried.right;
    let comments = crate::markup::listed(&tried.asked);
    let Some(mockup) = tried.mockup.as_mut() else {
        // What the person wrote on the picture can be read without a mockup.
        if comments.is_empty() {
            return Err(NO_MOCKUP.into());
        }
        return Ok(json!({ "check": title, "approved": false, "comments": comments }));
    };
    let sent = mockup.sent.clone();
    let compared = match mockup.compared.as_mut() {
        Some(Ok(compared)) => compared,
        Some(Err(why)) => return Err(why.clone()),
        None => return Err(LOOKING.into()),
    };
    let names = mockup::names(names, compared.places.len())?;
    mockup::name_places(compared, names);
    Ok(json!({
        "check": title,
        "picture": { "width": compared.width, "height": compared.height },
        "different_shapes": compared.shapes_differ,
        "places": listed(compared),
        "sent_back": sent,
        "comments": comments,
        "looks_right": right,
        "suggestion_waiting": waiting(app.turns.tries.get(caller.session, title)),
    }))
}

fn waiting(tried: Option<&Tried>) -> bool {
    tried.is_some_and(|tried| tried.suggested.is_some())
}

fn listed(compared: &Compared) -> Vec<Value> {
    compared
        .places
        .iter()
        .enumerate()
        .take(PLACES_MAX)
        .map(|(at, place)| {
            let named_by = match place.name {
                Some((_, By::Agent)) => "agent",
                Some((_, By::Person)) => "person",
                None => "dawsha",
            };
            json!({
                "number": at + 1,
                "name": mockup::called(compared, at),
                "named_by": named_by,
                "ticked": place.ticked,
                "left": place.area.x,
                "top": place.area.y,
                "width": place.area.w,
                "height": place.area.h,
            })
        })
        .collect()
}
