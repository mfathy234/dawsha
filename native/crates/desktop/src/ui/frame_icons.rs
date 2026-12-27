//! Icons only the app frame uses, taken from Dawsha 1.

use super::icons::{self, Icon, STROKE};

/// The clipboard history button.
pub const CLIPBOARD: Icon = Icon {
    size: 16,
    body: r#"<path d="M9 5H7a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2M10.2 3h3.6a1.2 1.2 0 0 1 1.2 1.2v1.6a1.2 1.2 0 0 1-1.2 1.2h-3.6a1.2 1.2 0 0 1-1.2-1.2v-1.6a1.2 1.2 0 0 1 1.2-1.2z"/>"#,
    stroke: STROKE,
};
/// The sidebar's sort button.
pub const SORT: Icon = Icon {
    size: 16,
    body: r#"<path d="M7 4v16l-3-3M12 6h8M12 12h6M12 18h4"/>"#,
    stroke: STROKE,
};
/// The Databases view.
pub const DATABASE: Icon = icons::DATABASE;
/// `layoutGrid` in the Dawsha 1 icon set: the Grid layout.
pub const LAYOUT_GRID: Icon = icons::NAV_VIEWS;
/// `layoutBoard` in the Dawsha 1 icon set: the Board layout.
pub const LAYOUT_BOARD: Icon = Icon {
    size: 16,
    body: r#"<path d="M4.2 4h1.6a1.2 1.2 0 0 1 1.2 1.2v13.6a1.2 1.2 0 0 1-1.2 1.2h-1.6a1.2 1.2 0 0 1-1.2-1.2v-13.6a1.2 1.2 0 0 1 1.2-1.2zM11.2 4h1.6a1.2 1.2 0 0 1 1.2 1.2v7.6a1.2 1.2 0 0 1-1.2 1.2h-1.6a1.2 1.2 0 0 1-1.2-1.2v-7.6a1.2 1.2 0 0 1 1.2-1.2zM18.2 4h1.6a1.2 1.2 0 0 1 1.2 1.2v10.6a1.2 1.2 0 0 1-1.2 1.2h-1.6a1.2 1.2 0 0 1-1.2-1.2v-10.6a1.2 1.2 0 0 1 1.2-1.2z"/>"#,
    stroke: STROKE,
};
/// The Chat layout: a speech bubble.
pub const LAYOUT_CHAT: Icon = Icon {
    size: 16,
    body: r#"<path d="M5 3h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-7l-5 4v-4H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z"/>"#,
    stroke: STROKE,
};
