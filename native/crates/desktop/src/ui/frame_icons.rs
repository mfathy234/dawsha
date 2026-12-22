//! Icons only the app frame uses, taken from the Electron app.

use super::icons::Icon;

/// The clipboard history button.
pub const CLIPBOARD: Icon = Icon {
    size: 16,
    body: r#"<rect x="8" y="2" width="8" height="4" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>"#,
    stroke: 1.75,
};
/// The sidebar's sort button.
pub const SORT: Icon = Icon {
    size: 16,
    body: r#"<path d="M6 4v16M3 17l3 3 3-3M13 6h8M13 12h6M13 18h4"/>"#,
    stroke: 1.75,
};
/// The Databases view.
pub const DATABASE: Icon = Icon {
    size: 16,
    body: r#"<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.7 3.6 3 8 3s8-1.3 8-3V5 M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3"/>"#,
    stroke: 1.75,
};
/// `layoutGrid` in the Electron icon set: the Grid layout.
pub const LAYOUT_GRID: Icon = Icon {
    size: 16,
    body: r#"<rect x="3.5" y="3.5" width="7" height="7" rx="1.8"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.8"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.8"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.8"/>"#,
    stroke: 1.75,
};
/// `layoutBoard` in the Electron icon set: the Board layout.
pub const LAYOUT_BOARD: Icon = Icon {
    size: 16,
    body: r#"<rect x="3.5" y="3.5" width="4.5" height="17" rx="1.5"/><rect x="9.75" y="3.5" width="4.5" height="11" rx="1.5"/><rect x="16" y="3.5" width="4.5" height="14" rx="1.5"/>"#,
    stroke: 1.75,
};
/// The Chat layout: a speech bubble.
pub const LAYOUT_CHAT: Icon = Icon {
    size: 16,
    body: r#"<path d="M5 4h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-8l-5 4v-4H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"/>"#,
    stroke: 1.75,
};
