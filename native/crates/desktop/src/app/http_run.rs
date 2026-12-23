//! Runs HTTP requests and collections away from the window event loop.

use super::http::{HttpMsg, TrustAsk};
use super::{App, Msg};
use dawsha_http::ScriptTrust;
use iced::Task;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Sends the currently edited request on a worker thread.
pub(super) fn send(app: &mut App) -> Task<Msg> {
    let completed = match with_scheme(&app.http.request_url) {
        Some(url) => super::update(
            app,
            Msg::Http(crate::app::http::HttpMsg::SetRequestUrl(url)),
        ),
        None => Task::none(),
    };
    Task::batch([completed, send_trusting(app, false)])
}

/// An address typed without a scheme, such as `localhost:3000/orders`, with `http://` before it. An address that
/// starts with a variable is left alone, since the variable may hold the scheme.
fn with_scheme(url: &str) -> Option<String> {
    let url = url.trim();
    let host = url.starts_with(|first: char| first.is_alphanumeric() || first == '[');
    (host && !url.contains("://")).then(|| format!("http://{url}"))
}

/// Sends, asking first when the scripts are not trusted; `skip` sends without them.
pub(super) fn send_trusting(app: &mut App, skip: bool) -> Task<Msg> {
    // Enter in the address and the Ctrl+Enter shortcut can both ask for the same send.
    if app.http.sending {
        return Task::none();
    }
    let request = match super::http_editor::edited_request(&app.http) {
        Ok(request) => request,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    if request
        .get("url")
        .and_then(Value::as_str)
        .is_none_or(|url| url.trim().is_empty())
    {
        app.http.error = Some("Enter a URL before sending the request.".to_owned());
        return Task::none();
    }
    let cancel = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&cancel);
    let project_dir = app.http.owner.clone();
    let workspace = app.http.workspace.clone().unwrap_or(Value::Null);
    let mut cookies = jar(&app.http);
    let collection_id = app.http.collection_id.clone();
    let scripts = match dawsha_http::script_trust(&workspace, collection_id.as_deref(), &request) {
        ScriptTrust::Run => true,
        ScriptTrust::Ask { entry, name } if !skip => {
            app.http.trust_ask = Some(TrustAsk {
                entry,
                name,
                run: false,
            });
            return Task::none();
        }
        _ => false,
    };
    let environment_id = active_environment(&workspace);
    app.http.send_seq = app.http.send_seq.wrapping_add(1);
    let seq = app.http.send_seq;
    app.http.sent_request_id = request
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| app.http.request_id.clone());
    app.http.sent_tab_id = app.http.request_tab_id.clone();
    app.http.sent_collection_id = collection_id.clone();
    app.http.sent_secrets = dawsha_http::send_secrets(
        &request,
        &workspace,
        collection_id.as_deref(),
        environment_id.as_deref(),
    );
    app.http.sent_request = Some(dawsha_http::mask_secrets(&request, &app.http.sent_secrets));
    app.http.sending = true;
    app.http.results.sent_at = Some(std::time::Instant::now());
    app.http.send_cancel = Some(cancel);
    let body_cap = app.settings.http.body_cap;
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let mut after = workspace.clone();
                let done = dawsha_http::run_exchange(
                    &dawsha_http::Exchange {
                        request: &request,
                        collection_id: collection_id.as_deref(),
                        environment_id: environment_id.as_deref(),
                        variables: &Default::default(),
                        scripts,
                        body_cap_bytes: body_cap,
                        project_dir: project_dir.as_deref(),
                        cancelled: Some(&signal),
                    },
                    &mut after,
                    &mut cookies,
                );
                Box::new(super::http::SendDone {
                    seq,
                    response: done.response,
                    request: done.request,
                    secrets: done.secrets,
                    effects: super::http::Effects {
                        owner: project_dir,
                        before: workspace,
                        after,
                        collection_id,
                        environment_id,
                    },
                    cookies: cookies.iter().map(cookie_value).collect(),
                })
            })
            .join()
            .ok()
        },
        move |done| {
            Msg::Http(done.map_or_else(
                || HttpMsg::Sent(Err("The request worker stopped unexpectedly.".to_owned())),
                HttpMsg::Exchanged,
            ))
        },
    )
}

/// The id of the environment the screen has chosen.
pub(super) fn active_environment(workspace: &Value) -> Option<String> {
    workspace["activeEnvironmentId"].as_str().map(str::to_owned)
}

/// The cookie jar as the transport reads it.
pub(super) fn jar(state: &super::http::HttpState) -> Vec<dawsha_http::Cookie> {
    state
        .cookies
        .iter()
        .filter_map(super::http::cookie_from_value)
        .collect()
}

pub(super) fn cookie_value(cookie: &dawsha_http::Cookie) -> Value {
    serde_json::json!({
        "name": cookie.name,
        "value": cookie.value,
        "domain": cookie.domain,
        "path": cookie.path,
        "expires": cookie.expires,
        "httpOnly": cookie.http_only,
        "secure": cookie.secure,
    })
}
