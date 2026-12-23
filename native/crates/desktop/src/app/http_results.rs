//! What happens beside a response: the console, the calls of History and of a request, and reading a long body.

use super::{HttpMsg, HttpPage, HttpState, RequestSection};
use crate::app::http_view_data::ResponseView;
use crate::app::{App, Msg};
use iced::Task;
use serde_json::{json, Value};
use std::time::Instant;

#[path = "http_past_calls.rs"]
mod past;
pub use past::{curl_of, request_from_history};

/// The most lines the console keeps.
const CONSOLE_LINES: usize = 300;

/// The state of the response side of the HTTP workspace.
#[derive(Default)]
pub struct Results {
    /// Console lines, oldest first.
    pub console: Vec<Value>,
    /// When the running send began.
    pub sent_at: Option<Instant>,
    /// The call picked on the request's History tab.
    pub picked_run: Option<String>,
    /// The call shown against the one before it.
    pub compare: Option<String>,
    /// That comparison, or why there is none.
    pub compare_view: Option<(String, Result<super::diff::DiffView, &'static str>)>,
    /// The stored body of the open call, shaped for drawing.
    pub run_view: ResponseView,
    /// The stored body is shown raw.
    pub run_raw: bool,
    /// Every line of a long body is shown.
    pub show_all: bool,
    /// How far the long body is scrolled.
    pub scroll: f32,
    /// The runner's iterations and delay as they are being typed.
    pub iterations: Option<String>,
    pub delay: Option<String>,
}

#[derive(Debug, Clone)]
pub enum ResultMsg {
    ClearConsole,
    PickRun(String),
    OpenRun(String),
    CopyCurl(String),
    CopyRunResponse(String),
    ToggleCompare(String),
    RunRaw(bool),
    ShowAllLines,
    Scrolled(f32),
    CopyBodyPath,
    /// The typed runner numbers are taken as they stand.
    RunnerCommit,
}

/// Who made a call: `you`, `agent` or `runner`.
pub fn who(entry: &Value) -> &'static str {
    if entry["runId"].is_string() {
        "runner"
    } else if entry["caller"]["kind"] == "agent" {
        "agent"
    } else {
        "you"
    }
}

/// Whether the History filters keep this call.
pub fn fits(state: &HttpState, entry: &Value) -> bool {
    let status = entry["status"].as_u64();
    let status_fits = match state.history_status.as_str() {
        "" => true,
        "failed" => status.is_none_or(|code| code >= 400),
        class => status.is_some_and(|code| (code / 100).to_string() == class),
    };
    let method = entry["method"].as_str().unwrap_or("");
    if !status_fits
        || (!state.history_method.is_empty() && method != state.history_method)
        || (!state.history_who.is_empty() && who(entry) != state.history_who)
    {
        return false;
    }
    let needle = state.history_search.trim().to_lowercase();
    needle.is_empty()
        || format!(
            "{method} {} {} {}",
            entry["url"].as_str().unwrap_or(""),
            status.map_or_else(|| "err".to_owned(), |code| code.to_string()),
            who(entry),
        )
        .to_lowercase()
        .contains(&needle)
}

/// The call the History page shows: the picked one, else the newest the filters keep.
pub fn selected_call(state: &HttpState) -> Option<&Value> {
    pick(
        state.history.iter().filter(|entry| fits(state, entry)),
        state.history_selected.as_deref(),
    )
}

/// The calls of the open request, newest first.
pub fn request_runs(state: &HttpState) -> impl Iterator<Item = &Value> + Clone {
    state.history.iter().filter(|entry| {
        !state.request_is_new
            && entry["requestId"].as_str() == state.request_id.as_deref()
            && entry["collectionId"].as_str() == state.collection_id.as_deref()
    })
}

/// The call the request's History tab shows.
pub fn picked_call(state: &HttpState) -> Option<&Value> {
    pick(request_runs(state), state.results.picked_run.as_deref())
}

fn pick<'a>(
    mut calls: impl Iterator<Item = &'a Value> + Clone,
    id: Option<&str>,
) -> Option<&'a Value> {
    let newest = calls.clone().next();
    calls
        .find(|entry| entry["id"].as_str() == id && id.is_some())
        .or(newest)
}

fn open_call(state: &HttpState) -> Option<&Value> {
    match state.page {
        HttpPage::History => selected_call(state),
        HttpPage::Collections if state.request_tab == RequestSection::History => picked_call(state),
        _ => None,
    }
}

/// The call before this one: of the same saved request, else of the same method and address.
pub fn previous_run<'a>(history: &'a [Value], entry: &Value) -> Option<&'a Value> {
    let saved = entry["requestId"].is_string() && entry["collectionId"].is_string();
    let same = |other: &Value| {
        let keys: [&str; 2] = if saved {
            ["requestId", "collectionId"]
        } else {
            ["method", "url"]
        };
        keys.iter().all(|key| other[*key] == entry[*key])
    };
    // History is newest first, so the first earlier match is the closest one.
    history
        .iter()
        .skip_while(|other| other["id"] != entry["id"])
        .skip(1)
        .find(|other| same(other))
}

fn compared(state: &HttpState, entry: &Value) -> Result<super::diff::DiffView, &'static str> {
    let previous = previous_run(&state.history, entry)
        .ok_or("There is no earlier run of this request to compare with.")?;
    let before = &previous["response"];
    if before.is_null() || before["error"].is_string() {
        return Err("The earlier run kept no response to compare with.");
    }
    let view = super::diff::compare(before, &entry["response"], true);
    if view.comparable {
        Ok(view)
    } else {
        Err("One of the two bodies is too large to compare.")
    }
}

/// Shapes the open call's body and its comparison, so drawing a frame never parses them.
pub(in crate::app) fn refresh(state: &mut HttpState) {
    let (body, compare) = match open_call(state) {
        Some(entry) => {
            let id = entry["id"].as_str().unwrap_or("");
            let wanted = state.results.compare.as_deref() == Some(id);
            let cached = state
                .results
                .compare_view
                .as_ref()
                .is_some_and(|(of, _)| of == id);
            (
                entry["response"]["bodyText"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned(),
                (wanted && !cached).then(|| (id.to_owned(), compared(state, entry))),
            )
        }
        None => (String::new(), None),
    };
    state
        .results
        .run_view
        .shape(&body, state.results.run_raw, false);
    if compare.is_some() {
        state.results.compare_view = compare;
    }
}

/// Keeps a line for every request sent from this window, and its script logs.
pub(in crate::app) fn log_send(
    state: &mut HttpState,
    response: &Value,
    request: Option<&Value>,
    secrets: &[String],
) {
    let shown = dawsha_http::mask_secrets(response, secrets);
    let at = super::now_millis();
    let method = shown["sent"]["method"]
        .as_str()
        .filter(|method| !method.is_empty())
        .or_else(|| request.and_then(|request| request["method"].as_str()))
        .unwrap_or("GET")
        .to_owned();
    let lines = &mut state.results.console;
    if let Some(error) = shown["error"].as_str() {
        let ms = state
            .results
            .sent_at
            .map(|sent| sent.elapsed().as_secs_f64() * 1000.0);
        lines.push(
            json!({"at": at, "kind": "error", "method": method, "text": error,
            "status": Value::Null, "ms": ms}),
        );
    } else {
        lines.push(json!({"at": at, "kind": "request", "method": method,
            "text": shown["sent"]["url"], "status": shown["status"],
            "ms": shown["timing"]["totalMs"]}));
        for log in shown["logs"].as_array().into_iter().flatten() {
            lines.push(json!({"at": at, "kind": log["level"], "text": log["text"]}));
        }
    }
    let extra = lines.len().saturating_sub(CONSOLE_LINES);
    lines.drain(..extra);
}

fn call<'a>(state: &'a HttpState, id: &str) -> Option<&'a Value> {
    state.history.iter().find(|entry| entry["id"] == id)
}

pub(super) fn update(app: &mut App, message: ResultMsg) -> Task<Msg> {
    let state = &mut app.http;
    match message {
        ResultMsg::ClearConsole => state.results.console.clear(),
        ResultMsg::PickRun(id) => {
            state.results.picked_run = Some(id);
            state.results.compare = None;
        }
        ResultMsg::OpenRun(id) => {
            let Some(request) = call(state, &id).map(|entry| request_from_history(state, entry))
            else {
                return Task::none();
            };
            state.page = HttpPage::Collections;
            let opened = super::edit_first::open_draft(app, &request);
            app.http.notice = Some("Opened as a new request.".to_owned());
            return opened;
        }
        ResultMsg::CopyCurl(id) => {
            if let Some(text) = call(state, &id).and_then(|entry| curl_of(state, entry)) {
                state.notice = Some("Copied as cURL. Secrets are shown as dots.".to_owned());
                return iced::clipboard::write(text);
            }
            state.error = Some("Could not copy that call as cURL.".to_owned());
        }
        ResultMsg::CopyRunResponse(id) => {
            let body = call(state, &id)
                .and_then(|entry| entry["response"]["bodyText"].as_str())
                .map(str::to_owned);
            if let Some(body) = body {
                state.notice = Some("Response copied.".to_owned());
                return iced::clipboard::write(body);
            }
        }
        ResultMsg::ToggleCompare(id) => {
            state.results.compare = (state.results.compare.as_ref() != Some(&id)).then_some(id);
            state.results.compare_view = None;
        }
        ResultMsg::RunRaw(raw) => state.results.run_raw = raw,
        ResultMsg::ShowAllLines => {
            state.results.show_all = true;
            state.results.scroll = 0.0;
        }
        ResultMsg::Scrolled(offset) => state.results.scroll = offset,
        ResultMsg::CopyBodyPath => {
            let path = state
                .response
                .as_ref()
                .and_then(|response| response["bodyFile"].as_str());
            match path.filter(|path| super::body_file::owned(path).is_some()) {
                Some(path) => {
                    let path = path.to_owned();
                    state.notice = Some("Path copied.".to_owned());
                    return iced::clipboard::write(path);
                }
                None => state.error = Some("That response file is not available.".to_owned()),
            }
        }
        ResultMsg::RunnerCommit => {
            state.results.iterations = None;
            state.results.delay = None;
        }
    }
    Task::none()
}

/// Whether a message only moves the view, so nothing has to be shaped again.
pub(super) fn only_scrolls(message: &HttpMsg) -> Option<f32> {
    match message {
        HttpMsg::Results(ResultMsg::Scrolled(offset)) => Some(*offset),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_console_and_curl_keep_secrets_as_dots() {
        let secret = "secret-token-123".to_owned();
        let mut state = HttpState::default();
        let response = json!({"status": 200,
            "sent": {"method": "GET", "url": format!("https://a.test/{secret}")},
            "logs": [{"level": "log", "text": format!("token {secret}")}]});
        log_send(&mut state, &response, None, std::slice::from_ref(&secret));
        assert_eq!(state.results.console.len(), 2);
        assert!(!json!(state.results.console).to_string().contains(&secret));

        state.workspace = Some(json!({"collections": [{"id": "c", "name": "C",
            "requests": {"r": {"id": "r", "method": "GET", "url": "https://a.test/",
                "auth": {"type": "bearer", "token": secret}, "headers": [], "params": [],
                "body": {"type": "none"}}}}]}));
        let entry = json!({"collectionId": "c", "requestId": "r", "response": {"sent": {}}});
        let curl = curl_of(&state, &entry).expect("a curl command");
        assert!(!curl.contains(&secret));
    }
}
