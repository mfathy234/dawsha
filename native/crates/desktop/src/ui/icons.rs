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

/// `code` in the icon set.
pub const CODE: Icon = Icon {
    size: 16,
    body: r#"<polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/>"#,
    stroke: 1.75,
};
/// `database` in the Services icon set.
pub const DATABASE: Icon = Icon {
    size: 16,
    body: r#"<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v6c0 1.7 3.6 3 8 3s8-1.3 8-3V5"/><path d="M4 11v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/>"#,
    stroke: 1.75,
};
/// `cpu` in the Services icon set.
pub const CPU: Icon = Icon {
    size: 16,
    body: r#"<rect x="6" y="6" width="12" height="12" rx="2"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3"/>"#,
    stroke: 1.75,
};
/// `memory` in the Services icon set.
pub const MEMORY: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="8" width="18" height="8" rx="1.5"/><path d="M7 16v3M12 16v3M17 16v3M7 11v2M12 11v2M17 11v2"/>"#,
    stroke: 1.75,
};
/// `table` in the Services icon set.
pub const TABLE: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M9 4v16"/>"#,
    stroke: 1.75,
};
/// `key` in the Services icon set.
pub const KEY: Icon = Icon {
    size: 16,
    body: r#"<circle cx="8" cy="15" r="4"/><path d="M11 12l9-9M16 7l3 3"/>"#,
    stroke: 1.75,
};
/// `column` in the Services icon set.
pub const COLUMN: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="2.5"/>"#,
    stroke: 1.75,
};
/// `trash` in the Services icon set.
pub const TRASH: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>"#,
    stroke: 1.75,
};
/// `solution` in the icon set.
pub const SOLUTION: Icon = Icon {
    size: 16,
    body: r#"<path d="M17 3l4 2v14l-4 2-10-8z"/><path d="M7 13l-4 3V8l4 3"/>"#,
    stroke: 1.75,
};
/// `terminal` in the icon set.
pub const TERMINAL: Icon = Icon {
    size: 16,
    body: r#"<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>"#,
    stroke: 1.75,
};
/// `diff` in the icon set.
pub const DIFF: Icon = Icon {
    size: 16,
    body: r#"<path d="M12 3v12 M6 9h12 M6 20h12"/>"#,
    stroke: 1.75,
};
/// `commit` in the icon set.
pub const COMMIT: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="3.5"/><path d="M3 12h5.5 M15.5 12H21"/>"#,
    stroke: 1.75,
};
/// `download` in the icon set.
pub const DOWNLOAD: Icon = Icon {
    size: 16,
    body: r#"<path d="M12 3v12 M7 10l5 5 5-5 M5 21h14"/>"#,
    stroke: 1.75,
};
/// `copy` in the icon set.
pub const COPY: Icon = Icon {
    size: 16,
    body: r#"<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/>"#,
    stroke: 1.75,
};
/// `check` in the icon set.
pub const CHECK: Icon = Icon {
    size: 16,
    body: r#"<polyline points="20 6 9 17 4 12"/>"#,
    stroke: 2.2,
};
/// `refresh` in the icon set.
pub const REFRESH: Icon = Icon {
    size: 16,
    body: r#"<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>"#,
    stroke: 1.75,
};
/// `eraser` in the icon set.
pub const ERASER: Icon = Icon {
    size: 16,
    body: r#"<path d="M20 20H9"/><path d="M4 15l9-9 6 6-7 7H8z"/>"#,
    stroke: 1.75,
};
/// `info` in the icon set.
pub const INFO: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="9"/><path d="M12 11v6 M12 7.5v.5"/>"#,
    stroke: 1.75,
};
/// `file` in the icon set.
pub const FILE: Icon = Icon {
    size: 16,
    body: r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>"#,
    stroke: 1.75,
};
/// `folder` in the icon set.
pub const FOLDER: Icon = Icon {
    size: 16,
    body: r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#,
    stroke: 1.75,
};
/// `folderLarge` in the icon set.
pub const FOLDER_LARGE: Icon = Icon {
    size: 18,
    body: r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#,
    stroke: 1.75,
};
/// `plus` in the icon set.
pub const PLUS: Icon = Icon {
    size: 14,
    body: r#"<path d="M12 5v14 M5 12h14"/>"#,
    stroke: 1.75,
};
/// `minus` in the icon set.
pub const MINUS: Icon = Icon {
    size: 14,
    body: r#"<path d="M5 12h14"/>"#,
    stroke: 1.75,
};
/// `close` in the icon set.
pub const CLOSE: Icon = Icon {
    size: 16,
    body: r#"<path d="M18 6L6 18 M6 6l12 12"/>"#,
    stroke: 1.75,
};
/// `reading` in the icon set.
pub const READING: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 5a2 2 0 0 1 2-2h13v15H6a2 2 0 0 0-2 2z"/><path d="M4 20a2 2 0 0 0 2 1h13v-3"/><path d="M9 8h6 M9 12h4"/>"#,
    stroke: 1.75,
};
/// `inventory` in the icon set.
pub const INVENTORY: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 6l1.6 1.6L8.5 4.7 M4 12.5l1.6 1.6 2.9-2.9 M4 19l1.6 1.6L8.5 17.7 M12 6h8 M12 12.5h8 M12 19h8"/>"#,
    stroke: 1.75,
};
/// `closeSmall` in the icon set.
pub const CLOSE_SMALL: Icon = Icon {
    size: 10,
    body: r#"<path d="M18 6L6 18 M6 6l12 12"/>"#,
    stroke: 2.0,
};
/// `prev` in the icon set.
pub const PREV: Icon = Icon {
    size: 16,
    body: r#"<polyline points="15 18 9 12 15 6"/>"#,
    stroke: 1.75,
};
/// `next` in the icon set.
pub const NEXT: Icon = Icon {
    size: 16,
    body: r#"<polyline points="9 18 15 12 9 6"/>"#,
    stroke: 1.75,
};
/// `maximize` in the icon set.
pub const MAXIMIZE: Icon = Icon {
    size: 16,
    body: r#"<path d="M15 3h6v6 M9 21H3v-6 M21 3l-7 7 M3 21l7-7"/>"#,
    stroke: 1.75,
};
/// `restore` in the icon set.
pub const RESTORE: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 14h6v6 M20 10h-6V4 M14 10l7-7 M3 21l7-7"/>"#,
    stroke: 1.75,
};
/// `panelRight` in the icon set.
pub const PANEL_RIGHT: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M15 4v16"/>"#,
    stroke: 1.75,
};
/// `panelLeft` in the icon set.
pub const PANEL_LEFT: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M9 4v16"/>"#,
    stroke: 1.75,
};
/// `collapse` in the icon set.
pub const COLLAPSE: Icon = Icon {
    size: 16,
    body: r#"<polyline points="11 17 6 12 11 7"/><polyline points="18 17 13 12 18 7"/>"#,
    stroke: 1.75,
};
/// `expand` in the icon set.
pub const EXPAND: Icon = Icon {
    size: 16,
    body: r#"<polyline points="13 17 18 12 13 7"/><polyline points="6 17 11 12 6 7"/>"#,
    stroke: 1.75,
};
/// `search` in the icon set.
pub const SEARCH: Icon = Icon {
    size: 16,
    body: r#"<circle cx="11" cy="11" r="7"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>"#,
    stroke: 1.75,
};
/// `key` icon used by the JWT tool tab.
pub const KEY_SMALL: Icon = Icon {
    size: 16,
    body: r#"<circle cx="8.4" cy="15.6" r="3.6"/><path d="M11.4 13.2L19.2 5.4M16.2 8.4l2.4 2.4M18 6.6l2.4 2.4"/>"#,
    stroke: 1.8,
};
/// `braces` icon used by the JSON tool tab.
pub const BRACES: Icon = Icon {
    size: 16,
    body: r#"<path d="M8.4 4.8c-2.4 0-2.4 1.2-2.4 3.6v1.2c0 1.2-1.2 2.4-3.6 2.4 2.4 0 3.6 1.2 3.6 2.4v1.2c0 2.4 0 3.6 2.4 3.6M15.6 4.8c2.4 0 2.4 1.2 2.4 3.6v1.2c0 1.2 1.2 2.4 3.6 2.4-2.4 0-3.6 1.2-3.6 2.4v1.2c0 2.4 0 3.6-2.4 3.6"/>"#,
    stroke: 1.8,
};
/// `lock` icon used by the encryption tool tab.
pub const LOCK: Icon = Icon {
    size: 16,
    body: r#"<rect x="5.4" y="10.8" width="13.2" height="9.6" rx="2.4"/><path d="M8.4 10.8V8.4a3.6 3.6 0 0 1 7.2 0v2.4"/>"#,
    stroke: 1.8,
};
/// `swap` icon used by the Text diff tool tab.
pub const SWAP: Icon = Icon {
    size: 14,
    body: r#"<path d="M3.6 6.6h12M12.6 3.6l3 3-3 3M15.6 12.6h-12M6.6 9.6l-3 3 3 3"/>"#,
    stroke: 1.8,
};
/// `term` icon used by the converter tool tab.
pub const TERM: Icon = Icon {
    size: 14,
    body: r#"<path d="M3.6 4.8l4.8 4.8-4.8 4.8M9.6 14.4h6"/>"#,
    stroke: 1.8,
};
/// `external-link` in the icon set.
pub const OPEN_OUT: Icon = Icon {
    size: 16,
    body: r#"<path d="M15 3h6v6 M10 14 21 3 M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#,
    stroke: 1.75,
};
/// `prOpen` in the icon set.
pub const PR_OPEN: Icon = Icon {
    size: 14,
    body: r#"<circle cx="6" cy="5.5" r="2.5"/><circle cx="6" cy="18.5" r="2.5"/><circle cx="18" cy="18.5" r="2.5"/><path d="M6 8v8"/><path class="pr-line" d="M18 16v-5a3 3 0 0 0-3-3h-3"/><path class="pr-arrow" d="M14.5 5.5L12 8l2.5 2.5"/>"#,
    stroke: 1.75,
};
/// `prMerged` in the icon set.
pub const PR_MERGED: Icon = Icon {
    size: 14,
    body: r#"<circle cx="6" cy="5.5" r="2.5"/><circle cx="6" cy="18.5" r="2.5"/><circle cx="18" cy="12" r="2.5"/><path d="M6 8v8 M6 8c0 3.2 4.2 4 9.5 4"/>"#,
    stroke: 1.75,
};
/// `prClosed` in the icon set.
pub const PR_CLOSED: Icon = Icon {
    size: 14,
    body: r#"<circle cx="6" cy="5.5" r="2.5"/><circle cx="6" cy="18.5" r="2.5"/><path d="M6 8v8 M15 14.5l5 5 M20 14.5l-5 5"/>"#,
    stroke: 1.75,
};
/// `circleCheck` in the icon set.
pub const CIRCLE_CHECK: Icon = Icon {
    size: 14,
    body: r#"<circle cx="12" cy="12" r="9"/><polyline points="8 12.5 11 15.5 16 9"/>"#,
    stroke: 2.0,
};
/// `circleAlert` in the icon set.
pub const CIRCLE_ALERT: Icon = Icon {
    size: 14,
    body: r#"<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5 M12 16v.2"/>"#,
    stroke: 2.0,
};
/// `branch` in the icon set.
pub const BRANCH: Icon = Icon {
    size: 12,
    body: r#"<circle cx="6" cy="5" r="2.5"/><circle cx="6" cy="19" r="2.5"/><circle cx="18" cy="9" r="2.5"/><path d="M6 7.5v9 M18 11.5c0 4-6 3-12 5.5"/>"#,
    stroke: 1.75,
};
/// `pin` in the icon set.
pub const PIN: Icon = Icon {
    size: 12,
    body: r#"<path d="M12 17v5"/><path d="M9 3h6l-1 6 3 4H7l3-4z"/>"#,
    stroke: 1.75,
};
/// The pin crossed out: takes a pin away.
pub const PIN_OFF: Icon = Icon {
    size: 12,
    body: r#"<path d="M12 17v5"/><path d="M9 3h6l-1 6 3 4H7l3-4z"/><path d="M4 4l16 16"/>"#,
    stroke: 1.75,
};
/// `tag` in the icon set.
pub const TAG: Icon = Icon {
    size: 16,
    body: r#"<path d="M20.6 13.4 13.4 20.6a2 2 0 0 1-2.8 0L3 13V3h10l7.6 7.6a2 2 0 0 1 0 2.8z"/><circle cx="7.5" cy="7.5" r="1"/>"#,
    stroke: 1.75,
};
/// `tabList` in the icon set.
pub const TAB_LIST: Icon = Icon {
    size: 16,
    body: r#"<path d="M9 6h11 M9 12h11 M9 18h11"/><path d="M4 6h.01 M4 12h.01 M4 18h.01"/>"#,
    stroke: 2.4,
};
/// `tabStack` in the icon set.
pub const TAB_STACK: Icon = Icon {
    size: 16,
    body: r#"<path d="M12 3l9 5-9 5-9-5z"/><path d="M3 13l9 5 9-5"/>"#,
    stroke: 1.75,
};
/// `grip` in the icon set.
pub const GRIP: Icon = Icon {
    size: 16,
    body: r#"<path d="M9 6h.01 M15 6h.01 M9 12h.01 M15 12h.01 M9 18h.01 M15 18h.01"/>"#,
    stroke: 3.0,
};
/// `plug` in the icon set.
pub const PLUG: Icon = Icon {
    size: 16,
    body: r#"<path d="M9 2v5 M15 2v5"/><path d="M6 7h12v4a6 6 0 0 1-12 0z"/><path d="M12 17v5"/>"#,
    stroke: 1.75,
};
/// `more` in the icon set.
pub const MORE: Icon = Icon {
    size: 16,
    body: r#"<circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/>"#,
    stroke: 2.5,
};
/// `history` in the icon set.
pub const HISTORY: Icon = Icon {
    size: 14,
    body: r#"<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l3 2"/>"#,
    stroke: 1.75,
};
/// A clock face.
pub const CLOCK: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="8.25"/><path d="M12 7.5V12l3 2.25"/>"#,
    stroke: 1.75,
};
/// `chevronRight` in the icon set.
pub const CHEVRON_RIGHT: Icon = Icon {
    size: 14,
    body: r#"<polyline points="9 18 15 12 9 6"/>"#,
    stroke: 1.75,
};
/// `chevronLeft` in the icon set.
pub const CHEVRON_LEFT: Icon = Icon {
    size: 14,
    body: r#"<polyline points="15 18 9 12 15 6"/>"#,
    stroke: 1.75,
};
/// `bell` in the icon set.
pub const BELL: Icon = Icon {
    size: 14,
    body: r#"<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>"#,
    stroke: 1.75,
};
/// `chevronUp` in the icon set.
pub const CHEVRON_UP: Icon = Icon {
    size: 14,
    body: r#"<polyline points="18 15 12 9 6 15"/>"#,
    stroke: 1.75,
};
/// `chevronDown` in the icon set.
pub const CHEVRON_DOWN: Icon = Icon {
    size: 14,
    body: r#"<polyline points="6 9 12 15 18 9"/>"#,
    stroke: 1.75,
};
/// `relay` in the icon set.
pub const RELAY: Icon = Icon {
    size: 14,
    body: r#"<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>"#,
    stroke: 1.75,
};
/// `compare` in the icon set.
pub const COMPARE: Icon = Icon {
    size: 14,
    body: r#"<rect x="3" y="4" width="7" height="16" rx="1.5"/><rect x="14" y="4" width="7" height="16" rx="1.5"/>"#,
    stroke: 1.75,
};
/// A half-filled ring: a step held while nothing works on it.
pub const CIRCLE_HALF: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="white" stroke="none"/>"#,
    stroke: 1.75,
};
/// A hollow ring: a step not started.
pub const CIRCLE: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="8.5"/>"#,
    stroke: 1.75,
};

/// `dim` in the icon set.
pub const DIM: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" fill="white"/>"#,
    stroke: 1.75,
};
/// `eye` icon for quick environment previews.
pub const EYE: Icon = Icon {
    size: 16,
    body: r#"<path d="M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6-10-6-10-6z"/><circle cx="12" cy="12" r="2.5"/>"#,
    stroke: 1.75,
};
/// Takes a page off the bar.
pub const EYE_OFF: Icon = Icon {
    size: 16,
    body: r#"<path d="M9.9 6.2A9.6 9.6 0 0 1 12 6c6.5 0 10 6 10 6a17 17 0 0 1-2.6 3.3M6.6 7.6A16.6 16.6 0 0 0 2 12s3.5 6 10 6c1.6 0 3-.4 4.3-1"/><path d="M10.2 10.2a2.5 2.5 0 0 0 3.6 3.6M4 4l16 16"/>"#,
    stroke: 1.75,
};
/// The icon for environments.
pub const ENV: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M7 10h10M7 14h7"/>"#,
    stroke: 1.75,
};
/// The icon for mock servers.
pub const SERVER: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="4" width="18" height="7" rx="2"/><rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 7.5h.01M7 16.5h.01"/>"#,
    stroke: 1.75,
};
/// The icon for this PC.
pub const MONITOR: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>"#,
    stroke: 1.75,
};
/// The icon for saving a request.
pub const SAVE: Icon = Icon {
    size: 16,
    body: r#"<path d="M5 4h10l4 4v12H5z"/><path d="M8 4v5h7V4"/>"#,
    stroke: 1.75,
};
/// The icon for the response below the request.
pub const SPLIT_STACK: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 12h18"/>"#,
    stroke: 1.75,
};
/// `bolt` in the icon set.
pub const BOLT: Icon = Icon {
    size: 14,
    body: r#"<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>"#,
    stroke: 1.75,
};
/// `layout` in the icon set.
pub const LAYOUT: Icon = Icon {
    size: 14,
    body: r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16 M3 12h9"/>"#,
    stroke: 1.75,
};
/// `palette` in the icon set.
pub const PALETTE: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="12" r="9"/><circle cx="8.5" cy="10" r="1"/><circle cx="12" cy="7.5" r="1"/><circle cx="15.5" cy="10" r="1"/><path d="M12 21a2 2 0 0 1-2-2c0-1.5 1-1.5 1-3a2 2 0 0 1 2-2h3"/>"#,
    stroke: 1.75,
};
/// `play` in the icon set.
pub const PLAY: Icon = Icon {
    size: 16,
    body: r#"<polygon points="7 4 20 12 7 20 7 4" fill="white"/>"#,
    stroke: 1.75,
};
/// `replay` in the icon set.
pub const REPLAY: Icon = Icon {
    size: 14,
    body: r#"<circle cx="12" cy="12" r="9"/><polygon points="10 8.5 16 12 10 15.5 10 8.5" fill="white"/>"#,
    stroke: 1.75,
};
/// `pause` in the icon set.
pub const PAUSE: Icon = Icon {
    size: 16,
    body: r#"<rect x="6" y="4" width="4" height="16" fill="white"/><rect x="14" y="4" width="4" height="16" fill="white"/>"#,
    stroke: 1.75,
};
/// `skipBack` in the icon set.
pub const SKIP_BACK: Icon = Icon {
    size: 16,
    body: r#"<polyline points="19 20 9 12 19 4" fill="white"/><line x1="5" y1="19" x2="5" y2="5"/>"#,
    stroke: 1.75,
};
/// `skipForward` in the icon set.
pub const SKIP_FORWARD: Icon = Icon {
    size: 16,
    body: r#"<polyline points="5 4 15 12 5 20" fill="white"/><line x1="19" y1="5" x2="19" y2="19"/>"#,
    stroke: 1.75,
};
/// `settings` in the icon set.
pub const SETTINGS: Icon = Icon {
    size: 16,
    body: r#"<path d="M10 2h4l.5 2.5 2 1 2.3-1.1 2 3.5-1.9 1.6v2.5l1.9 1.6-2 3.5-2.3-1.1-2 1L14 20h-4l-.5-2.5-2-1-2.3 1.1-2-3.5 1.9-1.6V10l-1.9-1.6 2-3.5 2.3 1.1 2-1L10 2Z"/><circle cx="12" cy="11" r="2.5"/>"#,
    stroke: 1.75,
};
/// A note: a sheet with a turned corner.
pub const NAV_NOTES: Icon = Icon {
    size: 16,
    body: r#"<path d="M4.5 4.5h15V15L15 19.5H4.5z M15 19.5V15h4.5 M8.25 8.5h7.5 M8.25 12.5h4.5"/>"#,
    stroke: 1.75,
};
/// Two links of a chain.
pub const LINK: Icon = Icon {
    size: 16,
    body: r#"<path d="M9.75 14.25l4.5-4.5 M10.5 7.5l2.25-2.25a3.75 3.75 0 0 1 6 5.25L16.5 12.75 M13.5 16.5l-2.25 2.25a3.75 3.75 0 0 1-6-5.25L7.5 11.25"/>"#,
    stroke: 1.75,
};
/// `linkOn` in the icon set.
pub const LINK_ON: Icon = Icon {
    size: 18,
    body: r#"<circle cx="12" cy="12" r="9"/><polyline points="8 12.5 11 15.5 16 9"/>"#,
    stroke: 2.0,
};
/// `linkDropped` in the icon set.
pub const LINK_DROPPED: Icon = Icon {
    size: 18,
    body: r#"<path d="M12 3.5l9 16H3z"/><path d="M12 10v4.5 M12 17.2v.3"/>"#,
    stroke: 2.0,
};
/// `linkOff` in the icon set.
pub const LINK_OFF: Icon = Icon {
    size: 18,
    body: r#"<path d="M12 3v8"/><path d="M6.4 6.6a8 8 0 1 0 11.2 0"/>"#,
    stroke: 2.0,
};
/// `phone` in the icon set.
pub const PHONE: Icon = Icon {
    size: 16,
    body: r#"<rect x="7" y="2.5" width="10" height="19" rx="2.5"/><path d="M11 18.5h2"/>"#,
    stroke: 1.75,
};
/// `navViews` in the icon set.
pub const NAV_VIEWS: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>"#,
    stroke: 1.75,
};
/// `navMissions` in the icon set.
pub const NAV_MISSIONS: Icon = Icon {
    size: 16,
    body: r#"<path d="M5 21V4"/><path d="M5 5h12l-2.5 4L17 13H5"/>"#,
    stroke: 1.75,
};
/// `navWork` in the icon set.
pub const NAV_WORK: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2 M3 13h18"/>"#,
    stroke: 1.75,
};
/// `chart` in the icon set.
pub const CHART: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 20V10 M10 20V4 M16 20v-7 M21 20H3"/>"#,
    stroke: 1.75,
};
/// `timer` in the icon set.
pub const TIMER: Icon = Icon {
    size: 16,
    body: r#"<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2.5 2.5 M9 2h6"/>"#,
    stroke: 1.75,
};
/// `calendar` in the icon set.
pub const CALENDAR: Icon = Icon {
    size: 16,
    body: r#"<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18 M8 3v4 M16 3v4"/>"#,
    stroke: 1.75,
};
/// `navHome` in the icon set.
pub const NAV_HOME: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 10.5 12 4l8 6.5V20a1 1 0 0 1-1 1h-4.5v-6h-5v6H5a1 1 0 0 1-1-1z"/>"#,
    stroke: 1.75,
};
/// `navBrief` in the icon set.
pub const NAV_BRIEF: Icon = Icon {
    size: 16,
    body: r#"<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 8h8m-8 4h8m-8 4h5"/>"#,
    stroke: 1.75,
};
/// `navTools` in the icon set.
pub const NAV_TOOLS: Icon = Icon {
    size: 16,
    body: r#"<path d="M13 6a6 6 0 0 0-2 6l-7 7a1.8 1.8 0 0 0 3 3l7-7a6 6 0 0 0 7-8l-4 4-4-4 4-4a6 6 0 0 0-4 3Z"/>"#,
    stroke: 1.75,
};
/// `navHttp` in the icon set.
pub const NAV_HTTP: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 8h13l-3-3 M20 16H7l3 3"/>"#,
    stroke: 1.75,
};
/// `navSkills` in the icon set.
pub const NAV_SKILLS: Icon = Icon {
    size: 16,
    body: r#"<path d="M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8z"/><path d="M19 16v4 M17 18h4"/>"#,
    stroke: 1.75,
};
/// `toolAgent` in the icon set.
pub const TOOL_AGENT: Icon = Icon {
    size: 14,
    body: r#"<rect x="5" y="8" width="14" height="11" rx="3"/><path d="M12 8V5 M9.5 13v1.5 M14.5 13v1.5"/><circle cx="12" cy="4" r="1"/>"#,
    stroke: 1.75,
};
/// `toolEdit` in the icon set.
pub const TOOL_EDIT: Icon = Icon {
    size: 14,
    body: r#"<path d="M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16z"/><path d="M13.5 6.5l4 4"/>"#,
    stroke: 1.75,
};
/// `toolCreate` in the icon set.
pub const TOOL_CREATE: Icon = Icon {
    size: 14,
    body: r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5 M12 12v6 M9 15h6"/>"#,
    stroke: 1.75,
};
/// `toolRead` in the icon set.
pub const TOOL_READ: Icon = Icon {
    size: 14,
    body: r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5 M9 13h6 M9 17h4"/>"#,
    stroke: 1.75,
};
/// `toolShell` in the icon set.
pub const TOOL_SHELL: Icon = Icon {
    size: 14,
    body: r#"<polyline points="4 17 10 11 4 5"/><line x1="12" y1="19" x2="20" y2="19"/>"#,
    stroke: 1.75,
};
/// `toolSearch` in the icon set.
pub const TOOL_SEARCH: Icon = Icon {
    size: 14,
    body: r#"<circle cx="11" cy="11" r="7"/><line x1="21" y1="21" x2="16.65" y2="16.65"/>"#,
    stroke: 1.75,
};
/// `toolWeb` in the icon set.
pub const TOOL_WEB: Icon = Icon {
    size: 14,
    body: r#"<circle cx="12" cy="12" r="9"/><path d="M3 12h18 M12 3c2.5 2.5 3.5 5.5 3.5 9s-1 6.5-3.5 9c-2.5-2.5-3.5-5.5-3.5-9s1-6.5 3.5-9"/>"#,
    stroke: 1.75,
};
/// `toolOther` in the icon set.
pub const TOOL_OTHER: Icon = Icon {
    size: 14,
    body: r#"<path d="M14.5 6a4 4 0 0 0 4.7 4.7l-8.8 8.8a2 2 0 0 1-2.8-2.8l8.8-8.8A4 4 0 0 0 14.5 6z"/>"#,
    stroke: 1.75,
};
/// `toolTodo` in the icon set.
pub const TOOL_TODO: Icon = Icon {
    size: 14,
    body: r#"<path d="M4 6l1.6 1.6L8.5 4.7 M4 12.5l1.6 1.6 2.9-2.9 M4 19l1.6 1.6L8.5 17.7 M12 6h8 M12 12.5h8 M12 19h8"/>"#,
    stroke: 1.75,
};
/// `toolMcp` in the icon set.
pub const TOOL_MCP: Icon = Icon {
    size: 14,
    body: r#"<path d="M9 3v5 M15 3v5 M6 8h12v4a6 6 0 0 1-12 0z M12 18v3"/>"#,
    stroke: 1.75,
};
/// `toolQuestion` in the icon set.
pub const TOOL_QUESTION: Icon = Icon {
    size: 14,
    body: r#"<path d="M21 12a8 8 0 0 1-11.6 7.1L4 20.5l1.4-4.6A8 8 0 1 1 21 12z"/><path d="M9.6 9.5a2.4 2.4 0 0 1 4.6.9c0 1.6-2.2 1.9-2.2 3.2 M12 16.4v.2"/>"#,
    stroke: 1.75,
};

/// Two boxes joined by a line: a diagram.
pub const DIAGRAM: Icon = Icon {
    size: 14,
    body: r#"<path d="M4.5 5h6v5.5h-6z M13.5 13.5h6v5.5h-6z M7.5 10.5v5.75h6"/>"#,
    stroke: 1.75,
};
/// Head and shoulders.
pub const PERSON: Icon = Icon {
    size: 16,
    body: r#"<path d="M12 4.5a3.25 3.25 0 1 0 0 6.5a3.25 3.25 0 1 0 0-6.5z M5.5 20c0-3.75 2.75-5.75 6.5-5.75s6.5 2 6.5 5.75"/>"#,
    stroke: 1.75,
};
/// A plain box.
pub const BOX: Icon = Icon {
    size: 16,
    body: r#"<path d="M4 7h16v10H4z"/>"#,
    stroke: 1.75,
};
/// An arrow to the right.
pub const ARROW: Icon = Icon {
    size: 14,
    body: r#"<path d="M4 12h15 M14 7l5 5-5 5"/>"#,
    stroke: 1.75,
};
/// An arrow up, for sending.
pub const ARROW_UP: Icon = Icon {
    size: 16,
    body: r#"<path d="M12 19V5 M5 12l7-7 7 7"/>"#,
    stroke: 2.0,
};
/// A dashed arrow to the right.
pub const ARROW_DASHED: Icon = Icon {
    size: 14,
    body: r#"<path d="M3 12h3 M9.5 12h3 M16 12h3 M14 7l5 5-5 5"/>"#,
    stroke: 1.75,
};

/// Every icon with its name, for the gallery and tests.
pub const ALL: &[(&str, Icon)] = &[
    ("arrow", ARROW),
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
