//! How the terminal shows text, under the names Dawsha 1 saves it with.

use serde_json::{Map, Value};

/// The most columns a full-screen terminal gets while line length is limited.
pub const COLUMN_CAP: u16 = 120;

/// How much room each terminal row gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowSpace {
    Compact,
    #[default]
    Normal,
    Roomy,
}

impl RowSpace {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Normal, Self::Roomy];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Normal => "Normal",
            Self::Roomy => "Roomy",
        }
    }

    /// A row's height against its text size, on lined paper and elsewhere.
    pub const fn height(self, lined: bool) -> f32 {
        match (self, lined) {
            (Self::Compact, false) => 1.15,
            (Self::Normal, false) => 1.3,
            (Self::Roomy, false) => 1.57,
            (Self::Compact, true) => 1.29,
            (Self::Normal, true) => 1.43,
            (Self::Roomy, true) => 1.85,
        }
    }
}

/// Images are shown unless turned off; the rest is off unless turned on, as in Dawsha 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalText {
    pub limit_line_length: bool,
    pub ligatures: bool,
    pub images: bool,
    pub reading_on_scroll: bool,
    pub rows: RowSpace,
}

impl Default for TerminalText {
    fn default() -> Self {
        Self {
            limit_line_length: false,
            ligatures: false,
            images: true,
            reading_on_scroll: false,
            rows: RowSpace::Normal,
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
        rows: obj
            .get("terminalSpacing")
            .and_then(Value::as_str)
            .and_then(|name| RowSpace::ALL.into_iter().find(|space| space.name() == name))
            .unwrap_or_default(),
    }
}

pub(crate) fn write(text: TerminalText, obj: &mut Map<String, Value>) {
    obj.insert("limitLineLength".into(), text.limit_line_length.into());
    obj.insert("fontLigatures".into(), text.ligatures.into());
    obj.insert("showTerminalImages".into(), text.images.into());
    obj.insert("readingOnScroll".into(), text.reading_on_scroll.into());
    obj.insert("terminalSpacing".into(), text.rows.name().into());
}
