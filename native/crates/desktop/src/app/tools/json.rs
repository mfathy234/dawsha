//! Background JSON formatting and minification actions.

use super::*;

/// Rewrites every editor that holds text, or only the one at `only`.
pub(super) fn json_rewrite(app: &mut App, minify: bool, only: Option<usize>) -> Task<Msg> {
    let generation = app.tools.next_generation(ToolPage::Json);
    app.tools.json_status = None;
    let state = app.tools.for_page(ToolPage::Json);
    let left = state.left.text();
    let right = state.right.text();
    if only.is_none() && left.trim().is_empty() && right.trim().is_empty() {
        app.tools.json_status = Some("There is nothing to rewrite yet.".into());
        return Task::none();
    }
    crate::work::perform(
        async move {
            let rewrite = |text: String, index: usize| {
                if text.trim().is_empty() || only.is_some_and(|only| only != index) {
                    return Ok(text);
                }
                if text.len() > 20 * 1024 * 1024 {
                    return Err(
                        "This document is larger than 20 MB, so it is not processed.".into(),
                    );
                }
                let result = if minify {
                    dawsha_devtools::minify_json(&text)
                } else {
                    dawsha_devtools::format_json(&text)
                };
                result.map_err(|error| format::located(&error))
            };
            (rewrite(left, 0), rewrite(right, 1))
        },
        move |(left, right)| Msg::Tools(ToolsMsg::JsonRewritten(generation, left, right)),
    )
}

/// Puts the last HTTP response body into Original.
pub(super) fn last_response(app: &mut App) -> Task<Msg> {
    let Some(response) = app.http.response.as_ref() else {
        app.status = "Send a request first.".into();
        app.tools.for_page_mut(ToolPage::Json).result =
            ToolResult::Json(Err("Send a request first.".into()));
        return Task::none();
    };
    let Some(body) = response.get("bodyText").and_then(serde_json::Value::as_str) else {
        let message = "The last response was saved to a file, so it cannot be compared here.";
        app.status = message.into();
        app.tools.for_page_mut(ToolPage::Json).result = ToolResult::Json(Err(message.into()));
        return Task::none();
    };
    let text = dawsha_devtools::format_json(body).unwrap_or_else(|_| body.to_owned());
    let state = app.tools.for_page_mut(ToolPage::Json);
    state.left = iced::widget::text_editor::Content::with_text(&text);
    state.json_errors[0] = None;
    app.tools.json_status = Some(
        "The last response is in Original. Paste the document to compare it with in Modified."
            .into(),
    );
    compute::recompute(app)
}
