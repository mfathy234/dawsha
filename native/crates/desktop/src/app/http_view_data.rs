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
    /// The drawn lines, each in coloured pieces.
    pub lines: Vec<Vec<Piece>>,
    /// Lines that were left out to keep the screen quick.
    pub hidden: usize,
}

/// Rebuilds the drawn lines when the body or the pretty/raw choice changed.
pub(super) fn refresh(state: &mut HttpState) {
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
    state.response_view = ResponseView {
        raw: state.response_raw,
        source,
        lines,
        hidden,
    };
}
