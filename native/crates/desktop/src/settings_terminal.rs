//! How the terminal shows text, under the names Electron saves it with.

use serde_json::{Map, Value};

/// The most columns a full-screen terminal gets while line length is limited.
pub const COLUMN_CAP: u16 = 120;

/// Both are off unless turned on, as in Electron.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TerminalText {
    pub limit_line_length: bool,
    pub ligatures: bool,
}

pub(crate) fn parse(obj: &Map<String, Value>) -> TerminalText {
    let on = |key: &str| obj.get(key).and_then(Value::as_bool) == Some(true);
    TerminalText {
        limit_line_length: on("limitLineLength"),
        ligatures: on("fontLigatures"),
    }
}

pub(crate) fn write(text: TerminalText, obj: &mut Map<String, Value>) {
    obj.insert("limitLineLength".into(), text.limit_line_length.into());
    obj.insert("fontLigatures".into(), text.ligatures.into());
}
