//! Tool identifiers and per-tool editor state.

use super::ToolResult;
use iced::widget::text_editor;

/// The page shown in the Tools workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolPage {
    /// JWT decoder.
    #[default]
    Jwt,
    /// JSON formatter and comparison.
    Json,
    /// Text encodings, hashes and key generation.
    Encrypt,
    /// Pattern matching and capture groups.
    Regex,
    /// Side by side text comparison.
    Diff,
    /// Encodings, timestamps and cron schedules.
    Converter,
    /// Leftovers of the added projects.
    Cleanup,
}

/// Editable values and the latest answer for one tool page.
#[derive(Clone)]
pub struct ToolPageState {
    /// Primary editable input for this page.
    pub left: text_editor::Content,
    /// Secondary editable input for this page.
    pub right: text_editor::Content,
    /// Selected operation for this page.
    pub operation: String,
    /// Latest computed output for this page.
    pub result: ToolResult,
    /// Input-side parse or rewrite errors for JSON Original and Modified.
    pub json_errors: [Option<String>; 2],
    /// Converter timestamp input.
    pub converter_timestamp: String,
    /// Converter cron expression.
    pub converter_cron: String,
    /// Converter encoding input.
    pub converter_encoding: text_editor::Content,
    /// Selected converter encoding.
    pub converter_mode: dawsha_devtools::Encoding,
    /// Whether the converter decodes instead of encodes.
    pub converter_decode: bool,
    /// Ignore whitespace when comparing diff lines.
    pub diff_ignore_whitespace: bool,
    /// Ignore case when comparing diff lines.
    pub diff_ignore_case: bool,
    pub(super) generation: u64,
}

impl ToolPageState {
    pub(super) fn new(operation: &str, result: ToolResult) -> Self {
        Self {
            left: text_editor::Content::new(),
            right: text_editor::Content::new(),
            operation: operation.into(),
            result,
            json_errors: [None, None],
            converter_timestamp: String::new(),
            converter_cron: String::new(),
            converter_encoding: text_editor::Content::new(),
            converter_mode: dawsha_devtools::Encoding::Base64,
            converter_decode: false,
            diff_ignore_whitespace: false,
            diff_ignore_case: false,
            generation: 0,
        }
    }
}

impl std::fmt::Debug for ToolPageState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ToolPageState")
            .field("inputs", &"[redacted]")
            .field("operation", &self.operation)
            .field("result", &"[redacted]")
            .finish()
    }
}
