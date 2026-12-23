//! How the terminal shows text, under the names Dawsha 1 saves it with.

use serde_json::{Map, Value};

/// The most columns a full-screen terminal gets while line length is limited.
pub const COLUMN_CAP: u16 = 120;

/// Images are shown unless turned off; the rest is off unless turned on, as in Dawsha 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalText {
    pub limit_line_length: bool,
    pub ligatures: bool,
    pub images: bool,
    pub reading_on_scroll: bool,
}

impl Default for TerminalText {
    fn default() -> Self {
        Self {
            limit_line_length: false,
            ligatures: false,
            images: true,
            reading_on_scroll: false,
        }
    }
}

pub(crate) fn parse(obj: &Map<String, Value>) -> TerminalText {
    let on = |key: &str| obj.get(key).and_then(Value::as_bool) == Some(true);
    TerminalText {
        limit_line_length: on("limitLineLength"),
        ligatures: on("fontLigatures"),
        images: obj.get("showTerminalImages").and_then(Value::as_bool) != Some(false),
        reading_on_scroll: on("readingOnScroll"),
    }
}

pub(crate) fn write(text: TerminalText, obj: &mut Map<String, Value>) {
    obj.insert("limitLineLength".into(), text.limit_line_length.into());
    obj.insert("fontLigatures".into(), text.ligatures.into());
    obj.insert("showTerminalImages".into(), text.images.into());
    obj.insert("readingOnScroll".into(), text.reading_on_scroll.into());
}
