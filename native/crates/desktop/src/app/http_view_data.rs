//! Shapes the response body once, so drawing a frame never parses it.

use super::http::HttpState;
use super::http_json::{json_line, Piece};
use serde_json::Value;

const SHOWN_LINES: usize = 1500;
const SHOWN_CHARS: usize = 2000;

/// The response body as the screen draws it.
#[derive(Debug, Clone, Default)]
pub struct ResponseView {
    source: String,
    raw: bool,
    /// Where the block each line opens ends.
    pub ends: Vec<Option<usize>>,
    /// The body as JSON, for `$.path` queries.
    pub json: Option<Value>,
    /// The drawn lines, each in coloured pieces.
    pub lines: Vec<Vec<Piece>>,
    /// Lines that were left out to keep the screen quick.
    pub hidden: usize,
}

/// Rebuilds the drawn lines when the body or the pretty/raw choice changed.
pub(super) fn refresh(state: &mut HttpState) {
    refresh_code(state);
    super::http::diff::refresh(state);
    super::http::response_tools::refresh(state);
    state.request_variables = super::http::response_tools::request_variables(state);
    let body = state
        .response
        .as_ref()
        .and_then(|response| response.get("bodyText"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let view = &state.response_view;
    if view.source == body && view.raw == state.response_raw {
        return;
    }
    let source = body.to_owned();
    let pretty = (!state.response_raw)
        .then(|| {
            serde_json::from_str::<Value>(&source)
                .and_then(|value| serde_json::to_string_pretty(&value))
                .ok()
        })
        .flatten();
    let json = pretty.is_some();
    let text = pretty.as_deref().unwrap_or(&source);
    let lines = text
        .lines()
        .take(SHOWN_LINES)
        .map(|line| {
            let line: String = line.chars().take(SHOWN_CHARS).collect();
            if json {
                json_line(&line)
            } else {
                vec![Piece::plain(line)]
            }
        })
        .collect();
    let hidden = text.lines().count().saturating_sub(SHOWN_LINES);
    let ends = if json {
        let shown: Vec<&str> = text.lines().take(SHOWN_LINES).collect();
        super::http::response_tools::fold_ends(&shown)
    } else {
        Vec::new()
    };
    let json = serde_json::from_str::<Value>(&source).ok();
    state.tools.folds.clear();
    state.response_view = ResponseView {
        ends,
        json,
        raw: state.response_raw,
        source,
        lines,
        hidden,
    };
}

/// Rebuilds the code drawer's text from the request as it would be sent.
fn refresh_code(state: &mut HttpState) {
    if !state.code_open {
        state.code_text.clear();
        return;
    }
    let (Ok(request), Some(workspace)) = (
        super::http_editor::edited_request(state),
        state.workspace.as_ref(),
    ) else {
        state.code_text.clear();
        return;
    };
    let resolved = dawsha_http::resolve_request(
        &request,
        workspace,
        state.collection_id.as_deref(),
        workspace["activeEnvironmentId"].as_str(),
        &Default::default(),
    );
    let language = match state.code_language.as_str() {
        "" => "curl",
        other => other,
    };
    state.code_text = match dawsha_http::generate_snippet(&resolved.request, language) {
        Ok(code) if state.include_secrets => code,
        // The encoded and header forms are secrets too.
        Ok(code) => {
            let mut secrets = resolved.secrets;
            secrets.extend(dawsha_http::request_secrets(&resolved.request));
            dawsha_http::mask_text(&code, &secrets)
        }
        Err(error) => error,
    };
}
