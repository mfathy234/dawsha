//! What the caller's project used, at API prices. Read off the window's thread; only that project's logs are counted.

use super::{Answer, Caller};
use crate::app::pages::{CostMsg, PageMsg, UsageMsg};
use crate::app::{App, Msg};
use crate::cost_page::{self, SessionRow};
use crate::usage_page::SharedService;
use dawsha_cli::Reply;
use dawsha_usage::agent::{project_key_for, Project};
use dawsha_usage::ledger::{range_cost, Amount, RangeCost, Release};
use dawsha_usage::scan::Homes;
use dawsha_usage::window::{range_window, UsageRange};
use serde_json::{json, Value};
use std::sync::mpsc::Sender;

/// The most rows of one reply.
const ROWS_MAX: usize = 30;

#[derive(Clone, Copy)]
enum By {
    Day,
    Session,
    Release,
}

struct Asked {
    range: UsageRange,
    range_name: &'static str,
    by: By,
}

fn asked(input: &Value) -> Asked {
    let (range, range_name) = match input["range"].as_str() {
        Some("today") => (UsageRange::Today, "today"),
        Some("30d") => (UsageRange::Days30, "30d"),
        _ => (UsageRange::Days7, "7d"),
    };
    let by = match input["by"].as_str() {
        Some("session") => By::Session,
        Some("release") => By::Release,
        _ => By::Day,
    };
    Asked {
        range,
        range_name,
        by,
    }
}

/// Every folder Dawsha knows as a project, so that one inside another keeps what is its own.
fn known(app: &App) -> Vec<Project> {
    app.settings
        .project_folders()
        .into_iter()
        .map(|folder| Project {
            id: folder.clone(),
            name: folder.clone(),
            folder,
        })
        .collect()
}

pub(super) fn request(
    app: &mut App,
    caller: &Caller,
    input: &Value,
    reply: &Sender<Reply>,
) -> Answer {
    let projects = known(app);
    let Some((service, homes)) = crate::app::pages::usage_service(app) else {
        return Answer::Now(Err("Dawsha's data folder is unknown.".into()));
    };
    let asked = asked(input);
    let project = caller.project.clone();
    let reply = reply.clone();
    let now = crate::services::now_millis();
    Answer::Later(crate::work::perform(
        async move { report(&service, &homes, &projects, &project, &asked, now) },
        move |result| {
            let message = CostMsg::Report(result, reply.clone());
            Msg::Page(PageMsg::Usage(UsageMsg::Cost(message)))
        },
    ))
}

fn money(amount: &Amount) -> Value {
    amount
        .cost()
        .map_or(Value::Null, |usd| json!((usd * 100.0).round() / 100.0))
}

fn tokens(amount: &Amount) -> u64 {
    (amount.tokens + amount.cache_read).round() as u64
}

fn day_rows(cost: &RangeCost) -> Vec<Value> {
    cost.buckets
        .iter()
        .filter(|bucket| !bucket.projects.is_empty())
        .map(|bucket| {
            let day = bucket.projects.values().next().copied().unwrap_or_default();
            json!({ "when": bucket.key, "usd": money(&day), "tokens": tokens(&day) })
        })
        .collect()
}

fn session_values(rows: &[SessionRow]) -> Vec<Value> {
    rows.iter()
        .map(|row| {
            json!({
                "session": row.title,
                "agent": row.used.agent.label(),
                "helpers": row.used.helpers,
                "usd": money(&row.used.total),
                "tokens": tokens(&row.used.total),
            })
        })
        .collect()
}

fn release_values(rows: &[Release]) -> Vec<Value> {
    rows.iter()
        .map(|row| {
            json!({
                "release": row.name,
                "main_chat_usd": money(&row.main),
                "claude_helpers_usd": money(&row.claude),
                "codex_usd": money(&row.codex),
                "usd": money(&row.total),
                "tokens": tokens(&row.total),
                "tokens_with_no_price": row.total.unpriced.round() as u64,
            })
        })
        .collect()
}

fn reply_of(range: &str, total: Option<&RangeCost>, mut rows: Vec<Value>, more: usize) -> Value {
    let cut = rows.len().saturating_sub(ROWS_MAX) + more;
    rows.truncate(ROWS_MAX);
    let mut value = json!({
        "note": format!(
            "What the API would charge, not a bill. Prices checked {}.",
            dawsha_usage::price::CHECKED
        ),
        "rows": rows,
    });
    if let Some(cost) = total {
        value["range"] = json!(range);
        value["usd"] = money(&cost.total);
        value["tokens"] = json!(tokens(&cost.total));
        value["no_price"] = json!({
            "tokens": cost.total.unpriced.round() as u64,
            "models": cost.unpriced_models.iter().take(10).collect::<Vec<_>>(),
        });
    }
    if cut > 0 {
        value["cut"] = json!(format!("{cut} more rows were left out."));
    }
    value
}

fn report(
    service: &SharedService,
    homes: &Homes,
    projects: &[Project],
    project: &str,
    asked: &Asked,
    now: i64,
) -> Result<Value, String> {
    if let By::Release = asked.by {
        let rows = cost_page::project_releases(service, homes, projects, project, now)?;
        return Ok(reply_of("", None, release_values(&rows), 0));
    }
    let window = range_window(asked.range, now);
    let mut files = service
        .lock()
        .map_err(|_| "Could not read the usage history.".to_string())?
        .files(homes, window.start);
    files.retain(|file| project_key_for(file.cwd.as_deref(), projects).as_deref() == Some(project));
    let cost = range_cost(&files, projects, &window);
    let (rows, more) = match asked.by {
        By::Session => {
            let (rows, more) =
                cost_page::session_rows(homes, &files, projects, window.start, window.end);
            (session_values(&rows), more)
        }
        _ => (day_rows(&cost), 0),
    };
    Ok(reply_of(asked.range_name, Some(&cost), rows, more))
}
