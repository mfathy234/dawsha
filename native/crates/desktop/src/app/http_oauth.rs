//! Fetches OAuth tokens and stores them in the Windows secret store.

use super::*;

pub(super) fn fetch_oauth_token(app: &crate::app::App) -> Task<crate::app::Msg> {
    let auth = serde_json::from_str::<Value>(&app.http.section_editor.text())
        .ok()
        .filter(|value| value.get("type").and_then(Value::as_str) == Some("oauth2"));
    let Some(mut auth) = auth else {
        return Task::done(crate::app::Msg::Http(HttpMsg::OAuthTokenFetched(Err(
            "Select OAuth 2.0 before requesting an access token.".to_owned(),
        ))));
    };
    let Some(workspace) = app.http.workspace.clone() else {
        return Task::done(crate::app::Msg::Http(HttpMsg::OAuthTokenFetched(Err(
            "Load the HTTP workspace before requesting an access token.".to_owned(),
        ))));
    };
    let collection_id = app.http.collection_id.clone();
    let environment_id = workspace
        .get("activeEnvironmentId")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let (_, _, secrets) = paths(app);
    Task::perform(
        async move {
            let store = crate::secrets::WindowsSecretStore::new(secrets);
            let variables = oauth_variables(
                &workspace,
                collection_id.as_deref(),
                environment_id.as_deref(),
            );
            let variable_refs: Vec<(&str, &str)> = variables
                .iter()
                .map(|(key, value)| (key.as_str(), value.as_str()))
                .collect();
            for key in [
                "tokenUrl",
                "authUrl",
                "clientId",
                "clientSecret",
                "username",
                "password",
                "scope",
                "tokenVariable",
            ] {
                if let Some(value) = auth.get(key).and_then(Value::as_str) {
                    auth[key] =
                        Value::String(dawsha_http::replace_variables(value, &variable_refs));
                }
            }
            let saved = workspace
                .get("environments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|entry| entry.get("id").and_then(Value::as_str) == environment_id.as_deref())
                .and_then(|entry| entry.get("variables"))
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let fields = dawsha_http::oauth_fields(&auth, &saved)?;
            let url = auth
                .get("tokenUrl")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let token_variable = auth
                .get("tokenVariable")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let scope = environment_id
                .as_deref()
                .or(collection_id.as_deref())
                .unwrap_or("workspace")
                .to_owned();
            std::thread::spawn(move || {
                dawsha_http::fetch_oauth_token(&url, &fields, &scope, &token_variable, &store)
                    .map(|info| info.expires_in_sec)
            })
            .join()
            .unwrap_or_else(|_| Err("The OAuth token worker stopped unexpectedly.".to_owned()))
        },
        |result| crate::app::Msg::Http(HttpMsg::OAuthTokenFetched(result)),
    )
}

fn oauth_variables(
    workspace: &Value,
    collection_id: Option<&str>,
    environment_id: Option<&str>,
) -> Vec<(String, String)> {
    let environment = workspace
        .get("environments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|entry| entry.get("id").and_then(Value::as_str) == environment_id);
    let collection = workspace
        .get("collections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|entry| entry.get("id").and_then(Value::as_str) == collection_id);
    let rows = environment
        .and_then(|entry| entry.get("variables"))
        .into_iter()
        .chain(collection.and_then(|entry| entry.get("variables")))
        .chain(workspace.get("globals"));
    let mut output = Vec::new();
    for row in rows.flat_map(|rows| rows.as_array().into_iter().flatten()) {
        if row.get("enabled").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let Some(key) = row.get("key").and_then(Value::as_str) else {
            continue;
        };
        let value = row
            .get("currentValue")
            .or_else(|| row.get("value"))
            .or_else(|| row.get("sharedValue"))
            .and_then(Value::as_str);
        if let Some(value) = value {
            if !output.iter().any(|(existing, _)| existing == key) {
                output.push((key.to_owned(), value.to_owned()));
            }
        }
    }
    output
}
