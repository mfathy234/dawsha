//! Dawsha's icon set, 24-unit stroke icons drawn in the current text colour.

use iced::widget::svg;

/// One icon: its default size in pixels, its SVG body and its stroke width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Icon {
    /// Default size in pixels.
    pub size: u16,
    /// The SVG elements inside the 24x24 view box.
    pub body: &'static str,
    /// Stroke width in view-box units.
    pub stroke: f32,
}

impl Icon {
    /// The complete SVG document, stroked in white so a style colour can tint it.
    pub fn document(&self) -> String {
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{s}\" height=\"{s}\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"white\" stroke-width=\"{w}\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{b}</svg>",
            s = self.size,
            w = self.stroke,
            b = self.body
        )
    }

    /// The icon as an svg handle for an iced `svg` widget.
    pub fn handle(&self) -> svg::Handle {
        svg::Handle::from_memory(self.document().into_bytes())
    }
}

/// The line every icon is drawn with, in view-box units.
pub const STROKE: f32 = 1.6;
/// The line of icons drawn at 12 px, which the thin one would lose.
pub const STROKE_SMALL: f32 = 1.8;
/// The line of the tick and of the 10 px close mark.
pub const STROKE_BOLD: f32 = 2.0;

const fn line(size: u16, body: &'static str) -> Icon {
    Icon {
        size,
        body,
        stroke: STROKE,
    }
}

/// `code` in the icon set.
pub const CODE: Icon = line(16, r#"<path d="M8 7l-5 5 5 5M16 7l5 5-5 5"/>"#);
/// `database` in the Services icon set.
pub const DATABASE: Icon = line(
    16,
    r#"<ellipse cx="12" cy="6" rx="7" ry="3"/><path d="M5 6v12c0 1.7 3.1 3 7 3s7-1.3 7-3V6M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3"/>"#,
);
/// `cpu` in the Services icon set.
pub const CPU: Icon = line(
    16,
    r#"<path d="M8 6h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2zM9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3"/>"#,
);
/// `memory` in the Services icon set.
pub const MEMORY: Icon = line(
    16,
    r#"<path d="M5 6h14a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-14a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2zM7 15v3M12 15v3M17 15v3M7 10.5h.01M12 10.5h.01M17 10.5h.01"/>"#,
);
/// `table` in the Services icon set.
pub const TABLE: Icon = line(
    16,
    r#"<path d="M6 5h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2zM4 10h16M10 5v14"/>"#,
);
/// `key` in the Services icon set.
pub const KEY: Icon = line(
    16,
    r#"<circle cx="8" cy="16" r="4"/><path d="M10.8 13.2L20 4M16 8l3 3"/>"#,
);
/// `column` in the Services icon set.
pub const COLUMN: Icon = line(16, r#"<circle cx="12" cy="12" r="3"/>"#);
/// `trash` in the Services icon set.
pub const TRASH: Icon = line(
    16,
    r#"<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v5M14 11v5"/>"#,
);
/// A pencil for changing a row.
pub const PENCIL: Icon = line(
    16,
    r#"<path d="M4 20l4-.8L19 8a2.1 2.1 0 0 0-3-3L5 16l-1 4zM14.5 6.5l3 3"/>"#,
);
/// `solution` in the icon set.
pub const SOLUTION: Icon = line(16, r#"<path d="M17 3l4 2v14l-4 2-10-8zM7 13l-4 3V8l4 3"/>"#);
/// `terminal` in the icon set.
pub const TERMINAL: Icon = line(16, r#"<path d="M4 16l6-5-6-5M12 18h8"/>"#);
/// `diff` in the icon set.
pub const DIFF: Icon = line(16, r#"<path d="M12 4v10M7 9h10M7 19h10"/>"#);
/// `commit` in the icon set.
pub const COMMIT: Icon = line(
    16,
    r#"<circle cx="12" cy="12" r="3"/><path d="M3 12h6M15 12h6"/>"#,
);
/// `download` in the icon set.
pub const DOWNLOAD: Icon = line(16, r#"<path d="M12 4v11M7 10l5 5 5-5M5 20h14"/>"#);
/// `copy` in the icon set.
pub const COPY: Icon = line(
    16,
    r#"<path d="M11 9h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2zM5 15V6a2 2 0 0 1 2-2h9"/>"#,
);
/// `check` in the icon set.
pub const CHECK: Icon = Icon {
    size: 16,
    body: r#"<path d="M5 12l5 5 9-10"/>"#,
    stroke: STROKE_BOLD,
};
/// `refresh` in the icon set.
pub const REFRESH: Icon = line(16, r#"<path d="M20 12a8 8 0 1 1-2.6-5.9L20 8M20 4v4h-4"/>"#);
/// `eraser` in the icon set.
pub const ERASER: Icon = line(16, r#"<path d="M4 14l9-9 6 6-8 8H9zM11 19h9"/>"#);
/// `info` in the icon set.
pub const INFO: Icon = line(
    16,
    r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v5.5M12 7.5h.01"/>"#,
);
/// `file` in the icon set.
pub const FILE: Icon = line(
    16,
    r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5"/>"#,
);
/// `folder` in the icon set.
pub const FOLDER: Icon = line(
    16,
    r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#,
);
/// `folderLarge` in the icon set.
pub const FOLDER_LARGE: Icon = Icon { size: 18, ..FOLDER };
/// `plus` in the icon set.
pub const PLUS: Icon = line(14, r#"<path d="M12 5v14M5 12h14"/>"#);
/// `minus` in the icon set.
pub const MINUS: Icon = line(14, r#"<path d="M5 12h14"/>"#);
/// `close` in the icon set.
pub const CLOSE: Icon = line(16, r#"<path d="M6 6l12 12M18 6L6 18"/>"#);
/// `reading` in the icon set.
pub const READING: Icon = line(
    16,
    r#"<path d="M5 18V6a2 2 0 0 1 2-2h12v16H7a2 2 0 0 1 0-4h12M9.5 8h5.5"/>"#,
);
/// `inventory` in the icon set.
pub const INVENTORY: Icon = line(
    16,
    r#"<path d="M3 7l2 2 3-4M3 17l2 2 3-4M12 7h9M12 17h9"/>"#,
);
/// `closeSmall` in the icon set.
pub const CLOSE_SMALL: Icon = Icon {
    size: 10,
    stroke: STROKE_BOLD,
    ..CLOSE
};
/// `prev` in the icon set.
pub const PREV: Icon = Icon {
    size: 16,
    ..CHEVRON_LEFT
};
/// `next` in the icon set.
pub const NEXT: Icon = Icon {
    size: 16,
    ..CHEVRON_RIGHT
};
/// `maximize` in the icon set.
pub const MAXIMIZE: Icon = line(16, r#"<path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7"/>"#);
/// `restore` in the icon set.
pub const RESTORE: Icon = line(
    16,
    r#"<path d="M20 10h-6V4M4 14h6v6M14 10l6-6M10 14l-6 6"/>"#,
);
/// `windowMinimize` in the icon set: the window's own buttons, as Windows draws them.
pub const WINDOW_MINIMIZE: Icon = line(16, r#"<path d="M5 12h14"/>"#);
/// `windowMaximize` in the icon set.
pub const WINDOW_MAXIMIZE: Icon = line(16, r#"<rect x="5" y="5" width="14" height="14" rx="2"/>"#);
/// `windowRestore` in the icon set.
pub const WINDOW_RESTORE: Icon = line(
    16,
    r#"<rect x="5" y="8" width="11" height="11" rx="2"/><path d="M9 5h7a3 3 0 0 1 3 3v7"/>"#,
);
/// `windowClose` in the icon set.
pub const WINDOW_CLOSE: Icon = line(16, r#"<path d="M5 5l14 14M19 5L5 19"/>"#);
/// `panelRight` in the icon set.
pub const PANEL_RIGHT: Icon = line(
    16,
    r#"<path d="M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-12a2 2 0 0 1 2-2zM14 4v16"/>"#,
);
/// `panelLeft` in the icon set.
pub const PANEL_LEFT: Icon = line(
    16,
    r#"<path d="M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-12a2 2 0 0 1 2-2zM10 4v16"/>"#,
);
/// `collapse` in the icon set.
pub const COLLAPSE: Icon = line(16, r#"<path d="M11 7l-5 5 5 5M18 7l-5 5 5 5"/>"#);
/// `expand` in the icon set.
pub const EXPAND: Icon = line(16, r#"<path d="M13 7l5 5-5 5M6 7l5 5-5 5"/>"#);
/// `search` in the icon set.
pub const SEARCH: Icon = line(
    16,
    r#"<circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/>"#,
);
/// `key` icon used by the JWT tool tab.
pub const KEY_SMALL: Icon = KEY;
/// `braces` icon used by the JSON tool tab.
pub const BRACES: Icon = line(
    16,
    r#"<path d="M9 4c-2 0-3 1-3 3v2.5c0 1.5-1 2.5-2.5 2.5C5 12 6 13 6 14.5V17c0 2 1 3 3 3M15 4c2 0 3 1 3 3v2.5c0 1.5 1 2.5 2.5 2.5-1.5 0-2.5 1-2.5 2.5V17c0 2-1 3-3 3"/>"#,
);
/// `lock` icon used by the encryption tool tab.
pub const LOCK: Icon = line(
    16,
    r#"<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#,
);
/// `swap` icon used by the Text diff tool tab.
pub const SWAP: Icon = Icon {
    size: 14,
    ..NAV_HTTP
};
/// `term` icon used by the converter tool tab.
pub const TERM: Icon = Icon {
    size: 14,
    ..TERMINAL
};
/// `external-link` in the icon set.
pub const OPEN_OUT: Icon = line(
    16,
    r#"<path d="M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/>"#,
);
/// `prOpen` in the icon set.
pub const PR_OPEN: Icon = line(
    14,
    r#"<circle cx="6" cy="6" r="2.5"/><circle cx="6" cy="18" r="2.5"/><circle cx="18" cy="18" r="2.5"/><path d="M6 8.5v7M18 15.5V10a3 3 0 0 0-3-3h-3l2-2"/>"#,
);
/// `prMerged` in the icon set.
pub const PR_MERGED: Icon = line(
    14,
    r#"<circle cx="6" cy="6" r="2.5"/><circle cx="6" cy="18" r="2.5"/><circle cx="18" cy="12" r="2.5"/><path d="M6 8.5v7M6 8.5c0 2.5 3 3.5 9.5 3.5"/>"#,
);
/// `prClosed` in the icon set.
pub const PR_CLOSED: Icon = line(
    14,
    r#"<circle cx="6" cy="6" r="2.5"/><circle cx="6" cy="18" r="2.5"/><path d="M6 8.5v7M15 15l5 5M20 15l-5 5"/>"#,
);
/// `circleCheck` in the icon set.
pub const CIRCLE_CHECK: Icon = line(
    14,
    r#"<circle cx="12" cy="12" r="9"/><path d="M8 12l3 3 5-6"/>"#,
);
/// `circleAlert` in the icon set.
pub const CIRCLE_ALERT: Icon = line(
    14,
    r#"<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5.5M12 16.5h.01"/>"#,
);
/// `branch` in the icon set.
pub const BRANCH: Icon = Icon {
    size: 12,
    body: r#"<circle cx="6" cy="5" r="2.5"/><circle cx="6" cy="19" r="2.5"/><circle cx="18" cy="8" r="2.5"/><path d="M6 7.5v9M18 10.5a6 6 0 0 1-6 6H8.5"/>"#,
    stroke: STROKE_SMALL,
};
/// `pin` in the icon set.
pub const PIN: Icon = Icon {
    size: 12,
    body: r#"<path d="M9 3h6l-1 6 3 3H7l3-3zM12 12v9"/>"#,
    stroke: STROKE_SMALL,
};
/// The pin crossed out: takes a pin away.
pub const PIN_OFF: Icon = Icon {
    size: 12,
    body: r#"<path d="M9 3h6l-1 6 3 3H7l3-3zM12 12v9M4 4l16 16"/>"#,
    stroke: STROKE_SMALL,
};
/// `tag` in the icon set.
pub const TAG: Icon = line(
    16,
    r#"<path d="M4 4h8l7.6 7.6a2 2 0 0 1 0 2.8l-5.2 5.2a2 2 0 0 1-2.8 0L4 12z"/><circle cx="8" cy="8" r="1.1" fill="white" stroke="none"/>"#,
);
/// `tabList` in the icon set.
pub const TAB_LIST: Icon = line(
    16,
    r#"<path d="M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01"/>"#,
);
/// `tabStack` in the icon set.
pub const TAB_STACK: Icon = line(
    16,
    r#"<path d="M12 5l9 4.5-9 4.5-9-4.5zM3 14.5l9 4.5 9-4.5"/>"#,
);
/// `grip` in the icon set.
pub const GRIP: Icon = line(
    16,
    r#"<circle cx="9" cy="6" r="1.5" fill="white" stroke="none"/><circle cx="15" cy="6" r="1.5" fill="white" stroke="none"/><circle cx="9" cy="12" r="1.5" fill="white" stroke="none"/><circle cx="15" cy="12" r="1.5" fill="white" stroke="none"/><circle cx="9" cy="18" r="1.5" fill="white" stroke="none"/><circle cx="15" cy="18" r="1.5" fill="white" stroke="none"/>"#,
);
/// `plug` in the icon set.
pub const PLUG: Icon = line(
    16,
    r#"<path d="M8.5 2.5v5M15.5 2.5v5M6 7.5h12V11a6 6 0 0 1-12 0zM12 17v4.5"/>"#,
);
/// `more` in the icon set.
pub const MORE: Icon = line(
    16,
    r#"<circle cx="5" cy="12" r="1.5" fill="white" stroke="none"/><circle cx="12" cy="12" r="1.5" fill="white" stroke="none"/><circle cx="19" cy="12" r="1.5" fill="white" stroke="none"/>"#,
);
/// `history` in the icon set.
pub const HISTORY: Icon = line(
    14,
    r#"<path d="M4 12a8 8 0 1 0 2.6-5.9L4 8M4 4v4h4M12 8v4l3 2"/>"#,
);
/// A clock face.
pub const CLOCK: Icon = line(
    16,
    r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/>"#,
);
/// `chevronRight` in the icon set.
pub const CHEVRON_RIGHT: Icon = line(14, r#"<path d="M9 6l6 6-6 6"/>"#);
/// `chevronLeft` in the icon set.
pub const CHEVRON_LEFT: Icon = line(14, r#"<path d="M15 6l-6 6 6 6"/>"#);
/// `bell` in the icon set.
pub const BELL: Icon = line(
    14,
    r#"<path d="M5 16v-6a7 7 0 0 1 14 0v6l2 2H3zM10 21h4"/>"#,
);
/// A bell to press on a desk.
pub const DESK_BELL: Icon = line(
    16,
    r#"<path d="M5 17h14M6.5 17a5.5 5.5 0 0 1 11 0M12 11.5V9M10 9h4M4 20h16"/>"#,
);
/// `chevronUp` in the icon set.
pub const CHEVRON_UP: Icon = line(14, r#"<path d="M6 15l6-6 6 6"/>"#);
/// `chevronDown` in the icon set.
pub const CHEVRON_DOWN: Icon = line(14, r#"<path d="M6 9l6 6 6-6"/>"#);
/// `relay` in the icon set.
pub const RELAY: Icon = line(
    14,
    r#"<path d="M4 10a4 4 0 0 1 4-4h10l-3-3M20 14a4 4 0 0 1-4 4H6l3 3"/>"#,
);
/// `compare` in the icon set.
pub const COMPARE: Icon = line(
    14,
    r#"<path d="M5.2 4h3.6a1.2 1.2 0 0 1 1.2 1.2v13.6a1.2 1.2 0 0 1-1.2 1.2h-3.6a1.2 1.2 0 0 1-1.2-1.2v-13.6a1.2 1.2 0 0 1 1.2-1.2zM15.2 4h3.6a1.2 1.2 0 0 1 1.2 1.2v13.6a1.2 1.2 0 0 1-1.2 1.2h-3.6a1.2 1.2 0 0 1-1.2-1.2v-13.6a1.2 1.2 0 0 1 1.2-1.2z"/>"#,
);
/// A half-filled ring: a step held while nothing works on it.
pub const CIRCLE_HALF: Icon = line(
    16,
    r#"<circle cx="12" cy="12" r="9"/><path d="M12 3a9 9 0 0 1 0 18z" fill="white" stroke="none"/>"#,
);
/// A hollow ring: a step not started.
pub const CIRCLE: Icon = line(16, r#"<circle cx="12" cy="12" r="9"/>"#);

/// `dim` in the icon set.
pub const DIM: Icon = CIRCLE_HALF;
/// `eye` icon for quick environment previews.
pub const EYE: Icon = line(
    16,
    r#"<path d="M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6z"/><circle cx="12" cy="12" r="3"/>"#,
);
/// Takes a page off the bar.
pub const EYE_OFF: Icon = line(
    16,
    r#"<path d="M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6z"/><circle cx="12" cy="12" r="3"/><path d="M4 4l16 16"/>"#,
);
/// The icon for environments.
pub const ENV: Icon = line(
    16,
    r#"<path d="M6 5h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2zM8 10h8M8 14h5"/>"#,
);
/// The icon for mock servers.
pub const SERVER: Icon = line(
    16,
    r#"<path d="M5.2 4h13.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-13.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2zM5.2 14h13.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-13.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2zM8 7h.01M8 17h.01"/>"#,
);
/// The icon for this PC.
pub const MONITOR: Icon = line(
    16,
    r#"<path d="M5 4h14a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-14a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2zM8 20h8M12 16v4"/>"#,
);
/// The icon for saving a request.
pub const SAVE: Icon = line(
    16,
    r#"<path d="M6 4h10l4 4v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM8 4v5h6V4"/>"#,
);
/// The icon for the response below the request.
pub const SPLIT_STACK: Icon = line(
    16,
    r#"<path d="M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-12a2 2 0 0 1 2-2zM4 12h16"/>"#,
);
/// `bolt` in the icon set.
pub const BOLT: Icon = line(14, r#"<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>"#);
/// `layout` in the icon set.
pub const LAYOUT: Icon = line(
    14,
    r#"<path d="M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-12a2 2 0 0 1 2-2zM4 10h16M10 10v10"/>"#,
);
/// `palette` in the icon set.
pub const PALETTE: Icon = line(
    16,
    r#"<path d="M12 3a9 9 0 0 0 0 18c1.4 0 2-1 2-2 0-1.5-1-1.5-1-3a2 2 0 0 1 2-2h2a4 4 0 0 0 4-4c0-4-4-7-9-7z"/><circle cx="7.5" cy="11" r="1.1" fill="white" stroke="none"/><circle cx="10.5" cy="7.5" r="1.1" fill="white" stroke="none"/><circle cx="15" cy="7.5" r="1.1" fill="white" stroke="none"/>"#,
);
/// `play` in the icon set.
pub const PLAY: Icon = line(16, r#"<path d="M8 4l12 8-12 8z" fill="white"/>"#);
/// `replay` in the icon set.
pub const REPLAY: Icon = line(
    14,
    r#"<circle cx="12" cy="12" r="9"/><path d="M10 8.5l5.5 3.5-5.5 3.5z" fill="white"/>"#,
);
/// `pause` in the icon set.
pub const PAUSE: Icon = line(
    16,
    r#"<path d="M6.5 5h3v14h-3zM14.5 5h3v14h-3z" fill="white"/>"#,
);
/// `skipBack` in the icon set.
pub const SKIP_BACK: Icon = line(
    16,
    r#"<path d="M19 5v14L9 12z" fill="white"/><path d="M5 5v14"/>"#,
);
/// `skipForward` in the icon set.
pub const SKIP_FORWARD: Icon = line(
    16,
    r#"<path d="M5 5v14l10-7z" fill="white"/><path d="M19 5v14"/>"#,
);
/// `settings` in the icon set.
pub const SETTINGS: Icon = line(
    16,
    r#"<circle cx="12" cy="12" r="3"/><circle cx="12" cy="12" r="7.5"/><path d="M12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M4.9 4.9l1.8 1.8M17.3 17.3l1.8 1.8M4.9 19.1l1.8-1.8M17.3 6.7l1.8-1.8"/>"#,
);
/// A note: a sheet with a turned corner.
pub const NAV_NOTES: Icon = line(
    16,
    r#"<path d="M7 3h10a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-10a2 2 0 0 1-2-2v-14a2 2 0 0 1 2-2zM9 8h6M9 12h6M9 16h3"/>"#,
);
/// Two links of a chain.
pub const LINK: Icon = line(
    16,
    r#"<path d="M10 14l4-4M11 7l2-2a4.243 4.243 0 0 1 6 6l-2 2M13 17l-2 2a4.243 4.243 0 0 1-6-6l2-2"/>"#,
);
/// `linkOn` in the icon set.
pub const LINK_ON: Icon = Icon {
    size: 18,
    ..CIRCLE_CHECK
};
/// `linkDropped` in the icon set.
pub const LINK_DROPPED: Icon = line(18, r#"<path d="M12 4l9 16H3zM12 10v4M12 17h.01"/>"#);
/// `linkOff` in the icon set.
pub const LINK_OFF: Icon = line(18, r#"<path d="M12 3v9M7 6.8a8 8 0 1 0 10 0"/>"#);
/// `phone` in the icon set.
pub const PHONE: Icon = line(
    16,
    r#"<rect x="7" y="3" width="10" height="18" rx="2"/><path d="M11 17.5h2"/>"#,
);
/// `navViews` in the icon set.
pub const NAV_VIEWS: Icon = line(
    16,
    r#"<path d="M5.2 4h3.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-3.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2zM15.2 4h3.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-3.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2zM5.2 14h3.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-3.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2zM15.2 14h3.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-3.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2z"/>"#,
);
/// `navMissions` in the icon set.
pub const NAV_MISSIONS: Icon = line(16, r#"<path d="M6 21V4h12l-2.5 4 2.5 4H6"/>"#);
/// `navWork` in the icon set.
pub const NAV_WORK: Icon = line(
    16,
    r#"<path d="M5 7h14a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-14a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2zM9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2M3 13h18"/>"#,
);
/// `chart` in the icon set.
pub const CHART: Icon = line(16, r#"<path d="M4 20h16M8 20v-8M12 20V5M16 20v-11"/>"#);
/// `timer` in the icon set.
pub const TIMER: Icon = line(
    16,
    r#"<circle cx="12" cy="13.5" r="7.5"/><path d="M12 9.5v4l2.5 2M10 3h4"/>"#,
);
/// `calendar` in the icon set.
pub const CALENDAR: Icon = line(
    16,
    r#"<path d="M6 6h12a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-10a2 2 0 0 1 2-2zM4 11h16M8 4v4M16 4v4"/>"#,
);
/// `navHome` in the icon set.
pub const NAV_HOME: Icon = line(
    16,
    r#"<path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"/>"#,
);
/// `navBrief` in the icon set.
pub const NAV_BRIEF: Icon = line(
    16,
    r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M9 13h6M9 17h6"/>"#,
);
/// `navTools` in the icon set.
pub const NAV_TOOLS: Icon = line(
    16,
    r#"<path d="M15 7l3-3a5 5 0 0 0-6.6 6.6l-6.9 6.9a2.121 2.121 0 0 0 3 3l6.9-6.9a5 5 0 0 0 6.6-6.6l-3 3h-3z"/>"#,
);
/// `navHttp` in the icon set.
pub const NAV_HTTP: Icon = line(16, r#"<path d="M4 8h15l-3-3M20 16H5l3 3"/>"#);
/// `navSkills` in the icon set.
pub const NAV_SKILLS: Icon = line(
    16,
    r#"<path d="M11 3l1.9 5.1L18 10l-5.1 1.9L11 17l-1.9-5.1L4 10l5.1-1.9zM19 15v5M16.5 17.5h5"/>"#,
);
/// `toolAgent` in the icon set.
pub const TOOL_AGENT: Icon = line(
    14,
    r#"<path d="M12 4v3M6 7h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2zM9 13v1M15 13v1"/>"#,
);
/// `toolEdit` in the icon set.
pub const TOOL_EDIT: Icon = line(
    14,
    r#"<path d="M4 20h4L19 9a2.828 2.828 0 0 0-4-4L4 16zM13 7l4 4"/>"#,
);
/// `toolCreate` in the icon set.
pub const TOOL_CREATE: Icon = line(
    14,
    r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M12 12v6M9 15h6"/>"#,
);
/// `toolRead` in the icon set.
pub const TOOL_READ: Icon = Icon {
    size: 14,
    ..NAV_BRIEF
};
/// `toolShell` in the icon set.
pub const TOOL_SHELL: Icon = Icon {
    size: 14,
    ..TERMINAL
};
/// `toolSearch` in the icon set.
pub const TOOL_SEARCH: Icon = Icon { size: 14, ..SEARCH };
/// `toolWeb` in the icon set.
pub const TOOL_WEB: Icon = line(
    14,
    r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c2.5 2.5 3.5 5.5 3.5 9s-1 6.5-3.5 9c-2.5-2.5-3.5-5.5-3.5-9s1-6.5 3.5-9z"/>"#,
);
/// `toolOther` in the icon set.
pub const TOOL_OTHER: Icon = Icon {
    size: 14,
    ..NAV_TOOLS
};
/// `toolTodo` in the icon set.
pub const TOOL_TODO: Icon = Icon {
    size: 14,
    ..INVENTORY
};
/// `toolMcp` in the icon set.
pub const TOOL_MCP: Icon = Icon { size: 14, ..PLUG };
/// `toolQuestion` in the icon set.
pub const TOOL_QUESTION: Icon = line(
    14,
    r#"<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 0 1 5 0c0 1.7-2.5 2-2.5 3.7M12 16.5h.01"/>"#,
);

/// Two boxes joined by a line: a diagram.
pub const DIAGRAM: Icon = line(
    14,
    r#"<path d="M5.2 4h4.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-4.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2zM14.2 14h4.6a1.2 1.2 0 0 1 1.2 1.2v3.6a1.2 1.2 0 0 1-1.2 1.2h-4.6a1.2 1.2 0 0 1-1.2-1.2v-3.6a1.2 1.2 0 0 1 1.2-1.2zM7.5 10v7H13"/>"#,
);
/// Head and shoulders.
pub const PERSON: Icon = line(
    16,
    r#"<circle cx="12" cy="8" r="4"/><path d="M5 20c0-3.5 3-6 7-6s7 2.5 7 6"/>"#,
);
/// A plain box.
pub const BOX: Icon = line(
    16,
    r#"<path d="M6 6h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-12a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2z"/>"#,
);
/// An arrow to the right.
pub const ARROW: Icon = line(14, r#"<path d="M4 12h16M15 7l5 5-5 5"/>"#);
/// An arrow to the left: the way back.
pub const ARROW_LEFT: Icon = line(16, r#"<path d="M20 12H4M10 6l-6 6 6 6"/>"#);
/// A picture taken of a window: a camera.
pub const CAMERA: Icon = line(
    16,
    r#"<path d="M4 8h3.2l1.6-2.5h6.4L16.8 8H20a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z"/><circle cx="12" cy="13" r="3.4"/>"#,
);
/// A window with its title bar.
pub const WINDOW: Icon = line(
    16,
    r#"<rect x="3" y="4.5" width="18" height="15" rx="2"/><path d="M3 9h18M6 6.8h.01M8.5 6.8h.01"/>"#,
);
/// The power mark: what starts with the PC.
pub const POWER: Icon = line(16, r#"<path d="M12 3v8M7 6.2a8 8 0 1 0 10 0"/>"#);
/// A small window over a larger one.
pub const MINI_WINDOW: Icon = line(
    16,
    r#"<path d="M9 17H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h11a2 2 0 0 1 2 2v3"/><rect x="11" y="12" width="10" height="8" rx="1.5"/>"#,
);
/// A laptop.
pub const LAPTOP: Icon = line(
    16,
    r#"<path d="M5 16V7a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v9M2.5 19h19"/>"#,
);
/// Three joined machines.
pub const NETWORK: Icon = line(
    16,
    r#"<rect x="9" y="3" width="6" height="5" rx="1"/><rect x="3" y="16" width="6" height="5" rx="1"/><rect x="15" y="16" width="6" height="5" rx="1"/><path d="M12 8v4M6 16v-2a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v2"/>"#,
);
/// A letter: what text looks like.
/// Two lines and the room between them.
pub const ROWS: Icon = line(
    16,
    r#"<path d="M4 4h16M4 20h16M12 8v8M9.5 10.5L12 8l2.5 2.5M9.5 13.5L12 16l2.5-2.5"/>"#,
);
pub const TEXT: Icon = line(16, r#"<path d="M5 7V5h14v2M12 5v14M9 19h6"/>"#);
/// A speaker.
pub const SOUND: Icon = line(
    16,
    r#"<path d="M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9.2a4 4 0 0 1 0 5.6M18 6.8a7.5 7.5 0 0 1 0 10.4"/>"#,
);
/// An arrow turning back: put something back as it was.
pub const RESET: Icon = line(16, r#"<path d="M4 12a8 8 0 1 0 2.6-5.9L4 8M4 4v4h4"/>"#);
/// An open book.
pub const BOOK: Icon = line(
    16,
    r#"<path d="M12 6.5C10 5 7 4.5 3 4.5v13c4 0 7 .5 9 2 2-1.5 5-2 9-2v-13c-4 0-7 .5-9 2zM12 6.5v13"/>"#,
);
/// An arrow up, for sending.
pub const ARROW_UP: Icon = line(16, r#"<path d="M12 20V4M5 11l7-7 7 7"/>"#);
pub const ARROW_DOWN: Icon = line(16, r#"<path d="M12 4v16M5 13l7 7 7-7"/>"#);
/// A dashed arrow to the right.
pub const ARROW_DASHED: Icon = line(
    14,
    r#"<path d="M4 12h2.5M10 12h2.5M16 12h4M15 7l5 5-5 5"/>"#,
);
/// The Workshop's page: a building with a wide door.
pub const NAV_WORKSHOP: Icon = line(16, r#"<path d="M3 20V9l9-5 9 5v11M7 20v-8h10v8M7 16h10"/>"#);
/// The Orchestrator's page: a works with a saw-tooth roof.
pub const NAV_ORCHESTRATOR: Icon = line(
    16,
    r#"<path d="M3 20V10l6 4v-4l6 4V5h5v15zM8 17h.01M12 17h.01M16 17h.01"/>"#,
);
/// A leaf: small clean-ups.
pub const LEAF: Icon = line(
    16,
    r#"<path d="M5 19c0-9 5-14 15-14 0 10-5 15-14 15M5 19l7-7"/>"#,
);
/// A speech mark: asked in review.
pub const SPEECH: Icon = line(16, r#"<path d="M4 5h16v11H9l-5 4z"/>"#);
/// A crossed circle: broken.
pub const CIRCLE_X: Icon = line(
    16,
    r#"<circle cx="12" cy="12" r="9"/><path d="M9 9l6 6M15 9l-6 6"/>"#,
);
/// A card with its head line: a story.
pub const STORY: Icon = line(16, r#"<path d="M4 6h16v12H4zM4 10h16"/>"#);
/// A sheet with two lines: a note.
pub const SHEET: Icon = line(16, r#"<path d="M5 4h14v16H5zM9 9h6M9 13h6"/>"#);
/// A shield with a check: a check that guards.
pub const SHIELD_CHECK: Icon = line(
    16,
    r#"<path d="M12 3l8 3v6c0 5-4 8-8 9-4-1-8-4-8-9V6zM9 12l2 2 4-4"/>"#,
);
/// An arrow that turns back on itself: went back.
pub const TURN_BACK: Icon = line(16, r#"<path d="M20 12a8 8 0 1 1-2.6-5.9L20 8M20 4v4h-4"/>"#);

/// Every icon with its name, for the gallery and tests.
pub const ALL: &[(&str, Icon)] = &[
    ("navWorkshop", NAV_WORKSHOP),
    ("navOrchestrator", NAV_ORCHESTRATOR),
    ("leaf", LEAF),
    ("camera", CAMERA),
    ("speech", SPEECH),
    ("circleX", CIRCLE_X),
    ("story", STORY),
    ("sheet", SHEET),
    ("shieldCheck", SHIELD_CHECK),
    ("turnBack", TURN_BACK),
    ("arrow", ARROW),
    ("arrowLeft", ARROW_LEFT),
    ("window", WINDOW),
    ("power", POWER),
    ("miniWindow", MINI_WINDOW),
    ("laptop", LAPTOP),
    ("network", NETWORK),
    ("book", BOOK),
    ("reset", RESET),
    ("text", TEXT),
    ("sound", SOUND),
    ("arrowDashed", ARROW_DASHED),
    ("box", BOX),
    ("diagram", DIAGRAM),
    ("person", PERSON),
    ("circle", CIRCLE),
    ("circleHalf", CIRCLE_HALF),
    ("clock", CLOCK),
    ("code", CODE),
    ("solution", SOLUTION),
    ("terminal", TERMINAL),
    ("diff", DIFF),
    ("commit", COMMIT),
    ("download", DOWNLOAD),
    ("copy", COPY),
    ("check", CHECK),
    ("refresh", REFRESH),
    ("eraser", ERASER),
    ("info", INFO),
    ("file", FILE),
    ("folder", FOLDER),
    ("folderLarge", FOLDER_LARGE),
    ("plus", PLUS),
    ("minus", MINUS),
    ("close", CLOSE),
    ("reading", READING),
    ("inventory", INVENTORY),
    ("closeSmall", CLOSE_SMALL),
    ("prev", PREV),
    ("next", NEXT),
    ("maximize", MAXIMIZE),
    ("restore", RESTORE),
    ("windowMinimize", WINDOW_MINIMIZE),
    ("windowMaximize", WINDOW_MAXIMIZE),
    ("windowRestore", WINDOW_RESTORE),
    ("windowClose", WINDOW_CLOSE),
    ("panelRight", PANEL_RIGHT),
    ("panelLeft", PANEL_LEFT),
    ("collapse", COLLAPSE),
    ("expand", EXPAND),
    ("search", SEARCH),
    ("key", KEY),
    ("braces", BRACES),
    ("lock", LOCK),
    ("swap", SWAP),
    ("term", TERM),
    ("prOpen", PR_OPEN),
    ("prMerged", PR_MERGED),
    ("prClosed", PR_CLOSED),
    ("openOut", OPEN_OUT),
    ("circleCheck", CIRCLE_CHECK),
    ("circleAlert", CIRCLE_ALERT),
    ("branch", BRANCH),
    ("pin", PIN),
    ("tag", TAG),
    ("tabList", TAB_LIST),
    ("tabStack", TAB_STACK),
    ("grip", GRIP),
    ("plug", PLUG),
    ("more", MORE),
    ("clock", CLOCK),
    ("history", HISTORY),
    ("chevronRight", CHEVRON_RIGHT),
    ("chevronLeft", CHEVRON_LEFT),
    ("bell", BELL),
    ("deskBell", DESK_BELL),
    ("chevronUp", CHEVRON_UP),
    ("chevronDown", CHEVRON_DOWN),
    ("relay", RELAY),
    ("compare", COMPARE),
    ("dim", DIM),
    ("eye", EYE),
    ("eye-off", EYE_OFF),
    ("env", ENV),
    ("server", SERVER),
    ("monitor", MONITOR),
    ("save", SAVE),
    ("split-stack", SPLIT_STACK),
    ("bolt", BOLT),
    ("layout", LAYOUT),
    ("palette", PALETTE),
    ("play", PLAY),
    ("replay", REPLAY),
    ("pause", PAUSE),
    ("skipBack", SKIP_BACK),
    ("skipForward", SKIP_FORWARD),
    ("settings", SETTINGS),
    ("linkOn", LINK_ON),
    ("linkDropped", LINK_DROPPED),
    ("linkOff", LINK_OFF),
    ("phone", PHONE),
    ("navViews", NAV_VIEWS),
    ("navMissions", NAV_MISSIONS),
    ("navWork", NAV_WORK),
    ("chart", CHART),
    ("timer", TIMER),
    ("calendar", CALENDAR),
    ("navHome", NAV_HOME),
    ("navNotes", NAV_NOTES),
    ("link", LINK),
    ("navBrief", NAV_BRIEF),
    ("navTools", NAV_TOOLS),
    ("navHttp", NAV_HTTP),
    ("navSkills", NAV_SKILLS),
    ("toolAgent", TOOL_AGENT),
    ("toolEdit", TOOL_EDIT),
    ("toolCreate", TOOL_CREATE),
    ("toolRead", TOOL_READ),
    ("toolShell", TOOL_SHELL),
    ("toolSearch", TOOL_SEARCH),
    ("toolWeb", TOOL_WEB),
    ("toolOther", TOOL_OTHER),
    ("toolTodo", TOOL_TODO),
    ("toolMcp", TOOL_MCP),
    ("toolQuestion", TOOL_QUESTION),
];
