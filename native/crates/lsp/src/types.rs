//! The language, state and position types shared by the language host, its service and code navigation.

use serde_json::{json, Value};

/// The language servers Dawsha starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    TypeScript,
    CSharp,
    Python,
}

impl Language {
    /// The name used in state events and server keys.
    pub fn as_str(self) -> &'static str {
        match self {
            Language::TypeScript => "typescript",
            Language::CSharp => "csharp",
            Language::Python => "python",
        }
    }

    /// The language server family that serves a file, or None when none does.
    pub fn for_path(path: &str) -> Option<Language> {
        match extension_of(path).as_str() {
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => {
                Some(Language::TypeScript)
            }
            "cs" | "csx" => Some(Language::CSharp),
            "py" | "pyi" => Some(Language::Python),
            _ => None,
        }
    }
}

/// The LSP languageId sent with didOpen for a file.
pub fn language_id_for(path: &str) -> &'static str {
    match extension_of(path).as_str() {
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "typescriptreact",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "javascriptreact",
        "cs" | "csx" => "csharp",
        "py" | "pyi" => "python",
        _ => "plaintext",
    }
}

/// The lower-cased extension after the last dot, or an empty text when there is none (a dot-file has none).
pub fn extension_of(path: &str) -> String {
    match path.rfind('.') {
        Some(index) => {
            let ext = &path[index + 1..];
            if ext.is_empty() || ext.contains(['/', '\\']) {
                String::new()
            } else {
                ext.to_ascii_lowercase()
            }
        }
        None => String::new(),
    }
}

/// The state of one language server as the editor shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerState {
    Idle,
    Starting,
    Loading,
    Ready,
    Missing,
    Stopped,
    Error,
}

impl ServerState {
    /// The name used on the wire and in messages.
    pub fn as_str(self) -> &'static str {
        match self {
            ServerState::Idle => "idle",
            ServerState::Starting => "starting",
            ServerState::Loading => "loading",
            ServerState::Ready => "ready",
            ServerState::Missing => "missing",
            ServerState::Stopped => "stopped",
            ServerState::Error => "error",
        }
    }
}

/// A zero-based LSP position: line, and UTF-16 code units within the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub character: usize,
}

impl Position {
    /// The LSP JSON shape of the position.
    pub fn to_json(self) -> Value {
        json!({ "line": self.line, "character": self.character })
    }

    /// Reads a position from LSP JSON; None when a field is missing or not a whole number.
    pub fn from_json(value: &Value) -> Option<Position> {
        Some(Position {
            line: usize::try_from(value.get("line")?.as_u64()?).ok()?,
            character: usize::try_from(value.get("character")?.as_u64()?).ok()?,
        })
    }
}

/// A range between two positions, the end exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: Position,
    pub end: Position,
}

impl Range {
    /// The LSP JSON shape of the range.
    pub fn to_json(self) -> Value {
        json!({ "start": self.start.to_json(), "end": self.end.to_json() })
    }
}

/// One edit of a document: the replaced range (absent for a full replacement) and the new text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentChange {
    pub range: Option<Range>,
    pub text: String,
}

impl ContentChange {
    /// The LSP JSON shape of the change.
    pub fn to_json(&self) -> Value {
        match self.range {
            Some(range) => json!({ "range": range.to_json(), "text": self.text }),
            None => json!({ "text": self.text }),
        }
    }
}
