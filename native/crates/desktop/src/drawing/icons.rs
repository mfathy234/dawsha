//! The drawing tools' icons, in the app's stroke style.

use crate::ui::icons::Icon;

const fn icon(body: &'static str) -> Icon {
    Icon {
        size: 16,
        body,
        stroke: 1.75,
    }
}

pub const CURSOR: Icon = icon(r#"<path d="M6 3.5l13 7-5.8 1.8L11.4 18z"/>"#);
pub const PEN: Icon = icon(r#"<path d="M4 20l1.2-5L16 4.2 19.8 8 9 18.8z"/><path d="M14 6l4 4"/>"#);
pub const LINE: Icon = icon(r#"<path d="M5 19L19 5"/>"#);
pub const ARROW: Icon = icon(r#"<path d="M5 19L19 5M11 5h8v8"/>"#);
pub const BOX: Icon = icon(r#"<rect x="4" y="5.5" width="16" height="13" rx="1.5"/>"#);
pub const WORDS: Icon = icon(r#"<path d="M6 6h12M12 6v13M9.5 19h5"/>"#);
pub const UNDO: Icon = icon(r#"<path d="M9 6l-5 5 5 5M4 11h10a5 5 0 0 1 0 10h-3"/>"#);
pub const REDO: Icon = icon(r#"<path d="M15 6l5 5-5 5M20 11H10a5 5 0 0 0 0 10h3"/>"#);
/// A round mark in the colour it is tinted with.
pub const DOT: Icon = icon(r#"<circle cx="12" cy="12" r="11" fill="white" stroke="none"/>"#);
