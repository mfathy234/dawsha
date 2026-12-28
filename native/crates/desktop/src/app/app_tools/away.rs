//! What happened in the caller's project while the person was away: the card's rows of that project, never a command or
//! a screen.

use super::{Answer, Caller};
use crate::agent_control::rules::project_for_folder;
use crate::app::away_card::{asks_in_words, shown, Row};
use crate::app::App;
use crate::away_card::{project_name, Target};
use dawsha_cli::Reply;
use serde_json::{json, Value};
use std::sync::mpsc::Sender;

/// The most rows of each kind one reply holds.
const ROWS_MAX: usize = 10;

pub(super) fn request(app: &mut App, caller: &Caller, _reply: &Sender<Reply>) -> Answer {
    Answer::Now(Ok(summary(app, &caller.project)))
}

fn summary(app: &App, project: &str) -> Value {
    let Some(card) = &app.settings.away_card else {
        return json!({ "away": false });
    };
    let own = [project.to_string()];
    let ours = |folder: &str| project_for_folder(&own, folder).is_some();
    let mine = |target: &Target, name: &str| {
        card.events
            .iter()
            .any(|event| event.target == *target && ours(&event.project) && event.name == name)
    };
    let rows = |rows: Vec<Row>| -> (Vec<Value>, usize) {
        let held: Vec<Value> = rows
            .iter()
            .filter(|row| mine(&row.target, &row.title))
            .map(|row| json!({ "title": row.title, "about": row.about }))
            .collect();
        let more = held.len().saturating_sub(ROWS_MAX);
        (held.into_iter().take(ROWS_MAX).collect(), more)
    };
    let now = shown(app);
    let waiting: Vec<Value> = now
        .needs
        .iter()
        .filter(|row| row.answered.is_none())
        .filter(|row| {
            card.events
                .iter()
                .any(|event| event.target == row.target && ours(&event.project))
        })
        .map(|row| {
            json!({
                "session": row.name,
                "waitsMinutes": row.waited / 60_000,
                "asks": asks_in_words(app, &row.target),
            })
        })
        .collect();
    let needs_more = waiting.len().saturating_sub(ROWS_MAX);
    let (wrong, wrong_more) = rows(now.wrong);
    let (done, done_more) = rows(now.done);
    json!({
        "away": true,
        "project": project_name(project),
        "awayMinutes": (card.until - card.from) / 60_000,
        "needsYou": waiting.into_iter().take(ROWS_MAX).collect::<Vec<_>>(),
        "wentWrong": wrong,
        "gotDone": done,
        "more": { "needsYou": needs_more, "wentWrong": wrong_more, "gotDone": done_more },
    })
}
