//! Typed, debug-redacted results produced by the Tools workspace.

use super::format;
use super::ToolPage;
use dawsha_devtools::{DecodedJwt, JwtState};

/// Typed output produced by one developer tool.
#[derive(Clone)]
pub enum ToolResult {
    /// Decoded JWT claims or a decode error.
    Jwt(Result<DecodedJwt, String>),
    /// JSON formatting or comparison result.
    Json(Result<JsonToolResult, JsonToolError>),
    /// Encryption, hashing, or encoding result.
    Encrypt(Result<dawsha_devtools::CipherOutput, dawsha_devtools::CipherError>),
    /// Regex matches and replacement preview.
    Regex(Result<dawsha_devtools::RegexEvaluation, String>),
    /// Structured line comparison with counts and side-by-side rows.
    Diff(Result<DiffSummary, String>),
    /// Independent timestamp, cron and encoding outputs.
    Converter(ConverterResult),
}

/// Identifies the JSON editor or action that owns a parse or operation error.
#[derive(Clone)]
pub enum JsonToolError {
    /// The Original editor contains invalid JSON.
    Original(String),
    /// The Modified editor contains invalid JSON.
    Modified(String),
    /// Both editors contain invalid JSON.
    Both(String, String),
    /// The error belongs to a page action rather than either editor.
    General(String),
}

impl std::fmt::Display for JsonToolError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::Original(message) | Self::Modified(message) | Self::General(message) => message,
            Self::Both(original, _) => original,
        };
        formatter.write_str(message)
    }
}

impl std::fmt::Debug for JsonToolError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("JsonToolError([message redacted])")
    }
}

impl From<String> for JsonToolError {
    fn from(message: String) -> Self {
        Self::General(message)
    }
}

impl From<&str> for JsonToolError {
    fn from(message: &str) -> Self {
        Self::General(message.into())
    }
}

/// Typed results from the three independent converter sections.
#[derive(Clone, Default)]
pub struct ConverterResult {
    /// Timestamp conversion, when the timestamp field is not empty.
    pub timestamp: Option<Result<dawsha_devtools::Timestamp, String>>,
    /// Cron schedule, when its expression field is not empty.
    pub cron: Option<Result<dawsha_devtools::CronDescription, String>>,
    /// Encoded or decoded text, when the input field is not empty.
    pub encoding: Option<Result<String, String>>,
}

fn converter_text(result: &ConverterResult) -> String {
    let mut sections = Vec::new();
    if let Some(Ok(timestamp)) = &result.timestamp {
        sections.push(format!(
            "ISO 8601  {}\nUTC        {}\nLocal      {}\nRelative   {}\nUnix sec   {}\nUnix ms    {}",
            timestamp.iso,
            timestamp.utc,
            timestamp.local,
            timestamp.relative,
            timestamp.seconds,
            timestamp.ms
        ));
    }
    if let Some(Ok(cron)) = &result.cron {
        sections.push(format!(
            "{}\n{}",
            cron.description,
            cron.runs_ms
                .iter()
                .map(|run| run.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    if let Some(Ok(encoding)) = &result.encoding {
        sections.push(encoding.clone());
    }
    sections.join("\n\n")
}

impl std::fmt::Debug for ConverterResult {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("ConverterResult([text redacted])")
    }
}

/// Counts and line rows produced by one text comparison.
#[derive(Clone)]
pub struct DiffSummary {
    /// Number of added lines.
    pub added: usize,
    /// Number of removed lines.
    pub removed: usize,
    /// Number of unchanged lines.
    pub unchanged: usize,
    /// Line-numbered rows for the side-by-side output.
    pub rows: Vec<dawsha_editor::SideRow>,
}

/// One line of the unified view of a comparison.
#[derive(Clone, Copy)]
pub struct UnifiedLine<'a> {
    /// One-based number in the left text.
    pub left: Option<usize>,
    /// One-based number in the right text.
    pub right: Option<usize>,
    /// The line itself.
    pub text: &'a str,
}

impl UnifiedLine<'_> {
    /// `-` for a removed line, `+` for an added one, a space otherwise.
    pub fn mark(&self) -> char {
        match (self.left, self.right) {
            (Some(_), None) => '-',
            (None, Some(_)) => '+',
            _ => ' ',
        }
    }
}

impl DiffSummary {
    /// The rows as one column: in every changed block the removed lines come before the added.
    pub fn unified(&self) -> Vec<UnifiedLine<'_>> {
        let mut lines = Vec::new();
        let mut added = Vec::new();
        for row in &self.rows {
            if row.change == dawsha_editor::LineChange::Same {
                lines.append(&mut added);
                if let (Some((left, _)), Some((right, text))) = (&row.left, &row.right) {
                    lines.push(UnifiedLine {
                        left: Some(left + 1),
                        right: Some(right + 1),
                        text,
                    });
                }
                continue;
            }
            if let Some((left, text)) = &row.left {
                lines.push(UnifiedLine {
                    left: Some(left + 1),
                    right: None,
                    text,
                });
            }
            if let Some((right, text)) = &row.right {
                added.push(UnifiedLine {
                    left: None,
                    right: Some(right + 1),
                    text,
                });
            }
        }
        lines.append(&mut added);
        lines
    }
}

impl std::fmt::Debug for DiffSummary {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("DiffSummary([text redacted])")
    }
}

/// A formatted JSON document or a structured path comparison.
#[derive(Clone)]
pub enum JsonToolResult {
    /// Pretty or minified text produced from the Original editor.
    Formatted(String),
    /// Differences between the Original and Modified editors.
    Compared(dawsha_devtools::JsonDiff),
}

impl std::fmt::Debug for JsonToolResult {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Formatted(_) => formatter.write_str("Formatted([redacted])"),
            Self::Compared(_) => formatter.write_str("Compared([redacted])"),
        }
    }
}

/// Result data for one saved-key action. Debug output never includes stored secrets.
#[derive(Clone)]
pub enum KeyActionOutcome {
    /// The save operation completed and returned the refreshed key list.
    Saved(Vec<(String, String)>),
    /// A saved key was opened and decoded into its stored fields.
    Loaded {
        /// Saved key name.
        name: String,
        /// Saved algorithm identifier.
        algorithm: String,
        /// Secret payload fields.
        value: serde_json::Value,
    },
    /// A key was deleted and the remaining keys were listed.
    Deleted {
        /// Deleted key name.
        name: String,
        /// Remaining key list.
        keys: Vec<(String, String)>,
    },
}

impl std::fmt::Debug for KeyActionOutcome {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Saved(_) => "Saved",
            Self::Loaded { .. } => "Loaded",
            Self::Deleted { .. } => "Deleted",
        };
        formatter.write_str(name)
    }
}

impl ToolResult {
    /// Reports whether the computation ended in a user-facing error.
    pub fn is_error(&self) -> bool {
        match self {
            Self::Jwt(result) => result.is_err(),
            Self::Json(result) => result.is_err(),
            Self::Encrypt(result) => result.is_err(),
            Self::Converter(result) => {
                result.timestamp.as_ref().is_some_and(Result::is_err)
                    || result.cron.as_ref().is_some_and(Result::is_err)
                    || result.encoding.as_ref().is_some_and(Result::is_err)
            }
            Self::Regex(result) => result.is_err(),
            Self::Diff(result) => result.is_err(),
        }
    }

    /// Converts a typed result to the plain text used by copy and accessibility output.
    pub fn display_text(&self) -> String {
        match self {
            Self::Json(result) => result.as_ref().map_or_else(
                |error| error.to_string(),
                |value| match value {
                    JsonToolResult::Formatted(text) => text.clone(),
                    JsonToolResult::Compared(diff) if diff.changes.is_empty() => {
                        "The documents match.".into()
                    }
                    JsonToolResult::Compared(diff) => diff
                        .changes
                        .iter()
                        .map(|change| {
                            format!(
                                "{}  {}  {} to {}",
                                change.path,
                                match change.kind {
                                    dawsha_devtools::JsonChangeKind::Added => "added",
                                    dawsha_devtools::JsonChangeKind::Removed => "removed",
                                    dawsha_devtools::JsonChangeKind::Changed => "changed",
                                },
                                change
                                    .before
                                    .as_ref()
                                    .map_or_else(String::new, serde_json::Value::to_string),
                                change
                                    .after
                                    .as_ref()
                                    .map_or_else(String::new, serde_json::Value::to_string)
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                },
            ),
            Self::Encrypt(result) => result
                .as_ref()
                .map_or_else(|error| error.message.clone(), |done| done.output.clone()),
            Self::Converter(result) => converter_text(result),
            Self::Diff(result) => result.as_ref().map_or_else(Clone::clone, |diff| {
                diff.unified()
                    .iter()
                    .map(|line| format!("{}{}", line.mark(), line.text))
                    .collect::<Vec<_>>()
                    .join("\n")
            }),
            Self::Regex(result) => result.as_ref().map_or_else(Clone::clone, |evaluation| {
                format!(
                    "{} match(es){}",
                    evaluation.matches.len(),
                    if evaluation.truncated { "+" } else { "" }
                )
            }),
            Self::Jwt(result) => {
                result.as_ref().map_or_else(Clone::clone, |jwt| {
                    let state = match jwt.state {
                        JwtState::Expired => "Expired",
                        JwtState::Valid => "Valid",
                        JwtState::NotYetValid => "Not valid yet",
                        JwtState::NoExpiry => "No expiry claim",
                    };
                    let times = jwt
                        .times
                        .iter()
                        .map(|time| format!("{}: {} ({})", time.claim, time.iso, time.relative))
                        .collect::<Vec<_>>()
                        .join("\n");
                    format!(
                    "{state}\nAlgorithm: {}\n{times}\n\nHeader\n{}\n\nPayload\n{}\n\nSignature\n{}",
                    jwt.header.get("alg").and_then(serde_json::Value::as_str).unwrap_or(""),
                    format::pretty(&jwt.header),
                    format::pretty(&jwt.payload),
                    jwt.signature
                )
                })
            }
        }
    }

    pub(super) fn belongs_to(&self, page: ToolPage) -> bool {
        matches!(
            (page, self),
            (ToolPage::Jwt, Self::Jwt(_))
                | (ToolPage::Json, Self::Json(_))
                | (ToolPage::Encrypt, Self::Encrypt(_))
                | (ToolPage::Regex, Self::Regex(_))
                | (ToolPage::Diff, Self::Diff(_))
                | (ToolPage::Converter, Self::Converter(_))
        )
    }
}

impl std::fmt::Debug for ToolResult {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Jwt(_) => "Jwt",
            Self::Json(_) => "Json",
            Self::Encrypt(_) => "Encrypt",
            Self::Regex(_) => "Regex",
            Self::Diff(_) => "Diff",
            Self::Converter(_) => "Converter",
        };
        formatter.write_str(name)
    }
}
