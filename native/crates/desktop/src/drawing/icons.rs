//! The drawing tools' icons, in the app's stroke style.

use crate::ui::icons::{self, Icon, STROKE};

const fn icon(body: &'static str) -> Icon {
    Icon {
        size: 16,
        body,
        stroke: STROKE,
    }
}

pub const CURSOR: Icon = icon(r#"<path d="M6 5l12.5 6.5-5.5 2-2 5.5z"/>"#);
pub const PEN: Icon = icon(icons::TOOL_EDIT.body);
pub const LINE: Icon = icon(r#"<path d="M5 19L19 5"/>"#);
pub const ARROW: Icon = icon(r#"<path d="M5 19L19 5M11 5h8v8"/>"#);
pub const BOX: Icon = icon(icons::BOX.body);
pub const WORDS: Icon = icon(r#"<path d="M6 5h12M12 5v14M9.5 19h5"/>"#);
pub const UNDO: Icon = icon(r#"<path d="M9 5l-5 5 5 5M4 10h10.5a4.5 4.5 0 0 1 0 9H11"/>"#);
pub const REDO: Icon = icon(r#"<path d="M15 5l5 5-5 5M20 10H9.5a4.5 4.5 0 0 0 0 9H13"/>"#);
/// A round mark in the colour it is tinted with.
pub const DOT: Icon = icon(r#"<circle cx="12" cy="12" r="11" fill="white" stroke="none"/>"#);
