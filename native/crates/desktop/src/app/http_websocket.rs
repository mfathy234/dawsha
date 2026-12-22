//! Connects and sends messages for request WebSocket tabs.

use super::*;
use dawsha_http::SecretProvider;
use std::sync::Arc;

pub(in crate::app) fn connect_websocket(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    let Some(mut request) = crate::app::http_editor::edited_request(&app.http).ok() else {
        app.http.error = Some("The WebSocket request is invalid.".to_owned());
        return Task::none();
    };
    let Some(workspace) = app.http.workspace.as_ref() else {
        return Task::none();
    };
    let collection = workspace
        .get("collections")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str) == app.http.collection_id.as_deref()
            })
        });
    if request
        .get("auth")
        .and_then(|auth| auth.get("type"))
        .and_then(Value::as_str)
        == Some("inherit")
    {
        let folder = request
            .get("parentId")
            .and_then(Value::as_str)
            .and_then(|id| {
                collection
                    .and_then(|item| item.get("folders"))
                    .and_then(Value::as_object)
                    .and_then(|folders| folders.get(id))
            });
        request["auth"] = dawsha_http::resolve_auth(&request, folder, collection).clone();
    }
    let mut values = Vec::<(String, String)>::new();
    append_variables(&mut values, workspace.get("globals"));
    if let Some(collection) = collection {
        append_variables(&mut values, collection.get("variables"));
    }
    let environment = workspace
        .get("environments")
        .and_then(Value::as_array)
        .and_then(|items| {
            items.iter().find(|item| {
                item.get("id").and_then(Value::as_str)
                    == workspace.get("activeEnvironmentId").and_then(Value::as_str)
            })
        });
    if let Some(environment) = environment {
        append_variables(&mut values, environment.get("variables"));
    }
    request = resolve_ws_value(request, &values);
    let Some(mut url) = request
        .get("url")
        .and_then(Value::as_str)
        .map(str::to_owned)
    else {
        app.http.error = Some("The WebSocket URL is missing.".to_owned());
        return Task::none();
    };
    let params = request
        .get("params")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    url = match dawsha_http::ws_url_with_params(&url, &params) {
        Ok(value) => value,
        Err(error) => {
            app.http.error = Some(error);
            return Task::none();
        }
    };
    let mut headers = std::collections::BTreeMap::<String, String>::new();
    for header in request
        .get("headers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|header| header.get("enabled").and_then(Value::as_bool) != Some(false))
    {
        if let (Some(key), Some(value)) = (
            header.get("key").and_then(Value::as_str),
            header.get("value").and_then(Value::as_str),
        ) {
            headers.insert(key.to_ascii_lowercase(), value.to_owned());
        }
    }
    let mut auth = request
        .get("auth")
        .cloned()
        .unwrap_or_else(|| json!({"type":"none"}));
    if auth.get("type").and_then(Value::as_str) == Some("oauth2") {
        let Some(token_name) = auth.get("tokenVariable").and_then(Value::as_str) else {
            app.http.error = Some("The OAuth token variable is missing.".to_owned());
            return Task::none();
        };
        let environment_id = environment
            .and_then(|item| item.get("id"))
            .and_then(Value::as_str)
            .unwrap_or("globals");
        let (_, _, secret_path) = paths(app);
        let store = crate::secrets::WindowsSecretStore::new(secret_path);
        let token = store
            .get(environment_id, token_name)
            .ok()
            .flatten()
            .or_else(|| store.get("globals", token_name).ok().flatten());
        let Some(token) = token else {
            app.http.error =
                Some("Fetch the OAuth access token before connecting the WebSocket.".to_owned());
            return Task::none();
        };
        auth = json!({"type":"bearer","token":token});
    }
    if let Err(error) = dawsha_http::apply_auth(&auth, &mut url, &mut headers) {
        app.http.error = Some(error);
        return Task::none();
    }
    if request
        .get("settings")
        .and_then(|settings| settings.get("useCookieJar"))
        .and_then(Value::as_bool)
        != Some(false)
        && !headers.contains_key("cookie")
    {
        let jar = app
            .http
            .cookies
            .iter()
            .filter_map(cookie_from_value)
            .collect::<Vec<_>>();
        let cookie_url = url
            .replacen("ws://", "http://", 1)
            .replacen("wss://", "https://", 1);
        let cookie = dawsha_http::cookies_for(&cookie_url, &jar, now_millis());
        if !cookie.is_empty() {
            headers.insert("cookie".into(), cookie);
        }
    }
    let headers = headers.into_iter().collect::<Vec<_>>();
    let mut secrets = values
        .iter()
        .map(|(_, value)| value.clone())
        .collect::<Vec<_>>();
    secrets.extend(app.http.cookies.iter().filter_map(|cookie| {
        cookie
            .get("value")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }));
    for key in [
        "token",
        "password",
        "clientSecret",
        "secretKey",
        "sessionToken",
    ] {
        if let Some(value) = request
            .get("auth")
            .and_then(|auth| auth.get(key))
            .and_then(Value::as_str)
        {
            secrets.push(value.to_owned());
        }
    }
    if let Some(token) = auth.get("token").and_then(Value::as_str) {
        secrets.push(token.to_owned());
    }
    let id = request
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("websocket")
        .to_owned();
    Task::perform(
        async move {
            let (session, _opened) =
                dawsha_http::ws_connect_with_headers(&url, id, &headers, &secrets).await?;
            Ok::<_, String>(Arc::new(session))
        },
        |result| match result {
            Ok(session) => crate::app::Msg::Http(HttpMsg::WebSocketConnected(Ok(session))),
            Err(error) => crate::app::Msg::Http(HttpMsg::WebSocketConnected(Err(error))),
        },
    )
}

fn append_variables(values: &mut Vec<(String, String)>, variables: Option<&Value>) {
    for variable in variables.and_then(Value::as_array).into_iter().flatten() {
        if variable.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let Some(key) = variable.get("key").and_then(Value::as_str) else {
            continue;
        };
        let value = variable
            .get("currentValue")
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .or_else(|| variable.get("sharedValue").and_then(Value::as_str))
            .or_else(|| variable.get("value").and_then(Value::as_str))
            .unwrap_or("");
        values.retain(|(existing, _)| existing != key);
        values.push((key.to_owned(), value.to_owned()));
    }
}

fn resolve_ws_value(value: Value, values: &[(String, String)]) -> Value {
    match value {
        Value::String(text) => {
            let refs = values
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect::<Vec<_>>();
            Value::String(dawsha_http::replace_variables(&text, &refs))
        }
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| resolve_ws_value(item, values))
                .collect(),
        ),
        Value::Object(items) => Value::Object(
            items
                .into_iter()
                .map(|(key, item)| (key, resolve_ws_value(item, values)))
                .collect(),
        ),
        other => other,
    }
}
