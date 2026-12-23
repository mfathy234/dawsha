//! JWT request-token resolution and input helpers.

use super::*;
use iced::widget::text_editor;

pub(super) fn set_jwt_token(app: &mut App, token: Option<String>, missing: &str) -> Task<Msg> {
    match token {
        Some(token) => {
            let jwt = app.tools.for_page_mut(ToolPage::Jwt);
            jwt.left = text_editor::Content::with_text(&token);
            app.tools.jwt_source_error = None;
            app.tools.jwt_verdict = None;
            app.tools.jwt_verify_generation = app.tools.jwt_verify_generation.wrapping_add(1);
            compute::recompute(app)
        }
        None => {
            app.status = missing.into();
            app.tools.for_page_mut(ToolPage::Jwt).result = ToolResult::Jwt(Err(missing.into()));
            Task::none()
        }
    }
}

/// Fills the token from the selected request, on a worker.
pub(super) fn from_request(app: &mut App) -> Task<Msg> {
    let text = app.http.editor.text();
    let workspace = app.http.workspace.clone();
    let collection_id = app.http.collection_id.clone();
    let generation = app.tools.next_generation(ToolPage::Jwt);
    crate::work::perform(
        async move {
            let token =
                request_bearer_from_parts(&text, workspace.as_ref(), collection_id.as_deref())
                    .ok_or_else(|| "This request has no Bearer token.".to_owned())?;
            resolve_request_token(&token, workspace.as_ref(), collection_id.as_deref())
        },
        move |result| Msg::Tools(ToolsMsg::JwtTokenLoaded(generation, result)),
    )
}

/// Fills the token from the latest response, on a worker.
pub(super) fn from_response(app: &mut App) -> Task<Msg> {
    let response = app.http.response.clone();
    let generation = app.tools.next_generation(ToolPage::Jwt);
    crate::work::perform(
        async move {
            let response = response.ok_or_else(|| "Send a request first.".to_owned())?;
            dawsha_devtools::find_jwt_in_text(&response.to_string())
                .ok_or_else(|| "No token was found in this response.".to_owned())
        },
        move |result| Msg::Tools(ToolsMsg::JwtTokenLoaded(generation, result)),
    )
}

/// Reads a Bearer token from the selected HTTP request or its collection.
pub fn request_bearer(http: &crate::app::http::HttpState) -> Option<String> {
    request_bearer_from_parts(
        &http.editor.text(),
        http.workspace.as_ref(),
        http.collection_id.as_deref(),
    )
}

/// Resolves the selected Bearer token against the active HTTP workspace environment.
pub fn resolve_request_token(
    token: &str,
    workspace: Option<&serde_json::Value>,
    collection_id: Option<&str>,
) -> Result<String, String> {
    let Some(name) = token
        .trim()
        .strip_prefix("{{")
        .and_then(|value| value.strip_suffix("}}"))
        .map(str::trim)
        .filter(|name| {
            !name.is_empty() && !name.chars().any(|character| matches!(character, '{' | '}'))
        })
    else {
        return Ok(token.to_owned());
    };
    let workspace =
        workspace.ok_or_else(|| format!("{{{{{name}}}}} has no value in this environment."))?;
    let environment_id = workspace
        .get("activeEnvironmentId")
        .and_then(serde_json::Value::as_str);
    if let Some(value) =
        dawsha_http::resolve_variable(workspace, collection_id, environment_id, name)
    {
        return Ok(value);
    }
    let description = dawsha_http::describe_variables(
        workspace,
        collection_id,
        environment_id,
        &[name.to_owned()],
    );
    let info = description.first();
    if info
        .and_then(|item| item.get("secret"))
        .and_then(serde_json::Value::as_bool)
        == Some(true)
    {
        Err(format!(
            "{{{{{name}}}}} is a secret that could not be read. Paste the token here instead."
        ))
    } else {
        Err(format!("{{{{{name}}}}} has no value in this environment."))
    }
}

pub(super) fn request_bearer_from_parts(
    text: &str,
    workspace: Option<&serde_json::Value>,
    collection_id: Option<&str>,
) -> Option<String> {
    let request: serde_json::Value = serde_json::from_str(text).ok()?;
    let inherited = workspace.and_then(|workspace| {
        workspace
            .get("collections")
            .and_then(serde_json::Value::as_array)
            .and_then(|collections| {
                collections.iter().find(|collection| {
                    collection.get("id").and_then(serde_json::Value::as_str) == collection_id
                })
            })
            .and_then(|collection| collection.get("auth"))
    });
    let mut auth = request.get("auth");
    if auth
        .and_then(|value| value.get("type"))
        .and_then(serde_json::Value::as_str)
        == Some("inherit")
    {
        auth = inherited;
    }
    if auth
        .and_then(|value| value.get("type"))
        .and_then(serde_json::Value::as_str)
        == Some("bearer")
    {
        if let Some(token) = auth
            .and_then(|value| value.get("token"))
            .and_then(serde_json::Value::as_str)
            .filter(|token| !token.trim().is_empty())
        {
            return Some(token.to_owned());
        }
    }
    request
        .get("headers")?
        .as_array()?
        .iter()
        .find(|header| {
            header.get("enabled").and_then(serde_json::Value::as_bool) == Some(true)
                && header
                    .get("key")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|key| key.eq_ignore_ascii_case("authorization"))
                && header
                    .get("value")
                    .and_then(serde_json::Value::as_str)
                    .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with("bearer "))
        })
        .and_then(|header| header.get("value"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}
