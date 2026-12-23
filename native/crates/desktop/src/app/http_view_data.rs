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
    all: bool,
    /// Where the block each line opens ends.
    pub ends: Vec<Option<usize>>,
    /// The body as JSON, for `$.path` queries.
    pub json: Option<Value>,
    /// The drawn lines, each in coloured pieces.
    pub lines: Vec<Vec<Piece>>,
    /// Lines that were left out to keep the screen quick.
    pub hidden: usize,
    /// The characters of the longest drawn line.
    pub longest: usize,
    /// What the search was last counted for, the lines that hold it and how often.
    pub needle: String,
    pub found: Vec<bool>,
    pub hits: usize,
}

impl ResponseView {
    /// Shapes the lines when the body, the pretty/raw choice or `all` changed. True for another body or
    /// another choice.
    pub(super) fn shape(&mut self, body: &str, raw: bool, all: bool) -> bool {
        let same = self.source == body && self.raw == raw;
        if same && self.all == all {
            return false;
        }
        let source = body.to_owned();
        let pretty = (!raw)
            .then(|| {
                serde_json::from_str::<Value>(&source)
                    .and_then(|value| serde_json::to_string_pretty(&value))
                    .ok()
            })
            .flatten();
        let is_json = pretty.is_some();
        let text = pretty.as_deref().unwrap_or(&source);
        let shown = if all { usize::MAX } else { SHOWN_LINES };
        let mut longest = 0;
        let lines = text
            .lines()
            // A plain line too long for one row goes on in the next; indented JSON is cut.
            .flat_map(|line| pieces_of(line, is_json))
            .take(shown)
            .map(|line| {
                longest = longest.max(line.chars().count());
                if is_json {
                    json_line(line)
                } else {
                    vec![Piece::plain(line)]
                }
            })
            .collect();
        let total: usize = text
            .lines()
            .map(|line| pieces_of(line, is_json).count())
            .sum();
        let hidden = total.saturating_sub(shown);
        let ends = if is_json {
            let kept: Vec<&str> = text.lines().take(shown).collect();
            super::http::response_tools::fold_ends(&kept)
        } else {
            Vec::new()
        };
        let json = serde_json::from_str::<Value>(&source).ok();
        *self = Self {
            source,
            raw,
            all,
            ends,
            json,
            lines,
            hidden,
            longest,
            ..Self::default()
        };
        !same
    }

    /// Marks the lines that hold `needle`, once for each new text.
    pub(super) fn search(&mut self, needle: &str) {
        if self.needle == needle && self.found.len() == self.lines.len() {
            return;
        }
        let mut hits = 0;
        self.found = self
            .lines
            .iter()
            .map(|pieces| {
                if needle.is_empty() {
                    return false;
                }
                let text: String = pieces.iter().map(|p| p.text.as_str()).collect();
                let count = text.to_lowercase().matches(needle).count();
                hits += count;
                count > 0
            })
            .collect();
        self.hits = hits;
        needle.clone_into(&mut self.needle);
    }
}

/// The rows one line of the body takes.
fn pieces_of(line: &str, cut: bool) -> impl Iterator<Item = &str> {
    let mut rest = Some(line);
    std::iter::from_fn(move || {
        let line = rest?;
        let end = line.char_indices().nth(SHOWN_CHARS).map(|(end, _)| end);
        rest = end.filter(|_| !cut).map(|end| &line[end..]);
        Some(&line[..end.unwrap_or(line.len())])
    })
}

/// Rebuilds the drawn lines when the body or the pretty/raw choice changed.
pub(super) fn refresh(state: &mut HttpState) {
    refresh_code(state);
    super::http::diff::refresh(state);
    super::http::results::refresh(state);
    super::http::response_tools::refresh(state);
    state.request_variables = super::http::response_tools::request_variables(state);
    let body = state
        .response
        .as_ref()
        .and_then(|response| response.get("bodyText"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let view = &mut state.response_view;
    if view.shape(body, state.response_raw, state.results.show_all) {
        state.tools.folds.clear();
        state.results.scroll = 0.0;
        if state.results.show_all {
            state.results.show_all = false;
            view.shape(body, state.response_raw, false);
        }
    }
    let search = state.tools.search.trim();
    let needle = if search.starts_with('$') {
        String::new()
    } else {
        search.to_lowercase()
    };
    view.search(&needle);
}

/// A request written as code.
pub(super) struct Snippet<'a> {
    pub request: &'a Value,
    pub workspace: &'a Value,
    pub collection: Option<&'a str>,
    pub environment: Option<&'a str>,
    pub language: &'a str,
    /// Real secrets instead of dots.
    pub secrets: bool,
}

impl Snippet<'_> {
    pub(super) fn text(&self) -> Result<String, String> {
        // Masking the text afterwards leaves short values readable, so the dots go in first.
        let hidden = (!self.secrets).then(|| hide_secret_variables(self.workspace));
        let mut resolved = dawsha_http::resolve_request(
            self.request,
            hidden.as_ref().unwrap_or(self.workspace),
            self.collection,
            self.environment,
            &Default::default(),
        );
        if !self.secrets {
            hide_auth(&mut resolved.request["auth"]);
        }
        let code = dawsha_http::generate_snippet(&resolved.request, self.language)?;
        if self.secrets {
            return Ok(code);
        }
        // The encoded and header forms are secrets too.
        let mut secrets = resolved.secrets;
        secrets.extend(dawsha_http::request_secrets(&resolved.request));
        // A dotted value in a query comes out percent encoded.
        Ok(dawsha_http::mask_text(&code, &secrets).replace("%E2%80%A2", "\u{2022}"))
    }
}

const HIDDEN: &str = "\u{2022}\u{2022}\u{2022}\u{2022}";

/// The workspace with the value of every secret variable replaced by dots.
fn hide_secret_variables(workspace: &Value) -> Value {
    fn hide(value: &mut Value) {
        match value {
            Value::Object(map) => {
                if map.get("type").and_then(Value::as_str) == Some("secret") {
                    for key in ["currentValue", "sharedValue", "value"] {
                        if let Some(value) = map.get_mut(key) {
                            if value.as_str().is_some_and(|text| !text.is_empty()) {
                                *value = HIDDEN.into();
                            }
                        }
                    }
                }
                if let Some(stored) = map.get_mut("storedSecrets").and_then(Value::as_object_mut) {
                    stored.values_mut().for_each(|value| *value = HIDDEN.into());
                }
                map.values_mut().for_each(hide);
            }
            Value::Array(items) => items.iter_mut().for_each(hide),
            _ => {}
        }
    }
    let mut hidden = workspace.clone();
    hide(&mut hidden);
    hidden
}

/// Dots for every credential typed into the Authorization tab, however short.
fn hide_auth(auth: &mut Value) {
    for key in [
        "token",
        "password",
        "clientSecret",
        "secretKey",
        "sessionToken",
        "accessKey",
        "value",
    ] {
        let Some(value) = auth.get_mut(key) else {
            continue;
        };
        if value
            .as_str()
            .is_some_and(|text| !text.is_empty() && !text.starts_with("{{"))
        {
            *value = HIDDEN.into();
        }
    }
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
    let language = match state.code_language.as_str() {
        "" => "curl",
        other => other,
    };
    state.code_text = Snippet {
        request: &request,
        workspace,
        collection: state.collection_id.as_deref(),
        environment: workspace["activeEnvironmentId"].as_str(),
        language,
        secrets: state.include_secrets,
    }
    .text()
    .unwrap_or_else(|error| error);
}
