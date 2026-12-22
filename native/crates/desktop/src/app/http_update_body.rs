//! Updates structured and multiline HTTP request body forms.

use super::*;

/// Returns whether a message belongs to request body editing.
pub(super) fn handles(message: &HttpMsg) -> bool {
    matches!(
        message,
        HttpMsg::SetBodyText(_)
            | HttpMsg::SetGraphqlQuery(_)
            | HttpMsg::SetGraphqlVariables(_)
            | HttpMsg::BodyTextEdit(_)
            | HttpMsg::GraphqlQueryEdit(_)
            | HttpMsg::GraphqlVariablesEdit(_)
            | HttpMsg::FormatJsonBody
            | HttpMsg::FetchOAuthToken
            | HttpMsg::OAuthTokenFetched(_)
            | HttpMsg::PickFormFile(_)
            | HttpMsg::FormFilePicked(_, _, _)
            | HttpMsg::PickBodyFile
            | HttpMsg::BodyFilePicked(_, _)
    )
}

/// Updates request body editors and confines selected body files through their picker task.
pub(super) fn update(app: &mut crate::app::App, message: HttpMsg) -> Task<crate::app::Msg> {
    match message {
        HttpMsg::SetBodyText(value) => update_body_text(app, "text", value),
        HttpMsg::SetGraphqlQuery(value) => update_body_text(app, "query", value),
        HttpMsg::SetGraphqlVariables(value) => update_body_text(app, "variables", value),
        HttpMsg::BodyTextEdit(action) => {
            let edited = action.is_edit();
            app.http.body_editor.perform(action);
            if !edited {
                return Task::none();
            }
            update_body_text(app, "text", app.http.body_editor.text())
        }
        HttpMsg::GraphqlQueryEdit(action) => {
            let edited = action.is_edit();
            app.http.graphql_editor.perform(action);
            if !edited {
                return Task::none();
            }
            update_body_text(app, "query", app.http.graphql_editor.text())
        }
        HttpMsg::GraphqlVariablesEdit(action) => {
            let edited = action.is_edit();
            app.http.graphql_variables_editor.perform(action);
            if !edited {
                return Task::none();
            }
            update_body_text(app, "variables", app.http.graphql_variables_editor.text())
        }
        HttpMsg::FormatJsonBody => {
            let Ok(mut body) = serde_json::from_str::<Value>(&app.http.section_editor.text())
            else {
                app.http.error =
                    Some("The body must be valid JSON before it can be formatted.".into());
                return Task::none();
            };
            let source = body
                .get("text")
                .or_else(|| body.get("raw"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let Ok(value) = serde_json::from_str::<Value>(source) else {
                app.http.error =
                    Some("The body must be valid JSON before it can be formatted.".into());
                return Task::none();
            };
            let Ok(formatted) = serde_json::to_string_pretty(&value) else {
                app.http.error = Some("The JSON body could not be formatted.".into());
                return Task::none();
            };
            body["text"] = Value::String(formatted);
            if let Some(fields) = body.as_object_mut() {
                fields.remove("raw");
            }
            app.http.section_editor = text_editor::Content::with_text(&body.to_string());
            crate::app::http_editor::sync_body_editors(&mut app.http);
            crate::app::http_editor::commit_section(&mut app.http);
            app.http.request_is_dirty = true;
            app.http.error = None;
            super::persist_tabs(app)
        }
        HttpMsg::FetchOAuthToken => super::http_oauth::fetch_oauth_token(app),
        HttpMsg::OAuthTokenFetched(result) => {
            match result {
                Ok(seconds) => {
                    app.http.error = None;
                    app.http.notice = Some(seconds.map_or_else(
                        || "Access token stored securely.".to_owned(),
                        |seconds| {
                            format!(
                                "Access token stored. Expires in {} min.",
                                seconds.saturating_add(59) / 60
                            )
                        },
                    ));
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::PickFormFile(index) => super::http_file_picker::pick_form_file(app, index),
        HttpMsg::FormFilePicked(tab_id, index, result) => {
            if app.http.request_tab_id.as_deref() != Some(tab_id.as_str()) {
                return Task::none();
            }
            match result {
                Ok(Some(path)) => {
                    let Ok(mut body) =
                        serde_json::from_str::<Value>(&app.http.section_editor.text())
                    else {
                        app.http.error = Some("The form-data fields could not be updated.".into());
                        return Task::none();
                    };
                    let Some(row) = body
                        .get_mut("fields")
                        .and_then(Value::as_array_mut)
                        .and_then(|rows| rows.get_mut(index))
                    else {
                        app.http.error =
                            Some("The selected form-data row no longer exists.".into());
                        return Task::none();
                    };
                    row["value"] = Value::String(path);
                    app.http.section_editor = text_editor::Content::with_text(&body.to_string());
                    crate::app::http_editor::commit_section(&mut app.http);
                    app.http.request_is_dirty = true;
                    persist_tabs(app)
                }
                Ok(None) => Task::none(),
                Err(error) => {
                    app.http.error = Some(error);
                    Task::none()
                }
            }
        }
        HttpMsg::PickBodyFile => super::http_file_picker::pick_body_file(app),
        HttpMsg::BodyFilePicked(tab_id, result) => {
            if app.http.request_tab_id.as_deref() != Some(tab_id.as_str()) {
                return Task::none();
            }
            match result {
                Ok(Some(path)) => {
                    let body = patch_body_field(
                        &app.http.section_editor.text(),
                        "file",
                        Value::String(path),
                    );
                    app.http.section_editor = text_editor::Content::with_text(&body);
                    crate::app::http_editor::commit_section(&mut app.http);
                    app.http.request_is_dirty = true;
                    persist_tabs(app)
                }
                Ok(None) => Task::none(),
                Err(error) => {
                    app.http.error = Some(error);
                    Task::none()
                }
            }
        }
        _ => Task::none(),
    }
}

fn update_body_text(app: &mut crate::app::App, key: &str, value: String) -> Task<crate::app::Msg> {
    let body = patch_body_field(&app.http.section_editor.text(), key, Value::String(value));
    app.http.section_editor = text_editor::Content::with_text(&body);
    app.http.request_is_dirty = true;
    crate::app::http_editor::commit_section(&mut app.http);
    persist_tabs(app)
}

fn patch_body_field(source: &str, key: &str, value: Value) -> String {
    let Ok(mut body) = serde_json::from_str::<Value>(source) else {
        return source.to_owned();
    };
    if let Some(fields) = body.as_object_mut() {
        fields.insert(key.to_owned(), value);
        if key == "text" {
            fields.remove("raw");
        }
    }
    body.to_string()
}
