//! The icons only the Files screen draws, from Dawsha 1's explorer and debug icon sets.

use super::icons::{self, Icon, STROKE};

const fn explorer(body: &'static str) -> Icon {
    Icon {
        size: 15,
        body,
        stroke: STROKE,
    }
}

/// A new file.
pub const NEW_FILE: Icon = explorer(icons::TOOL_CREATE.body);
/// A new folder.
pub const NEW_FOLDER: Icon = explorer(
    r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM12 10.5v5M9.5 13h5"/>"#,
);
/// Read the folder again.
pub const RELOAD: Icon = explorer(icons::REFRESH.body);
/// Close every folder.
pub const FOLD_ALL: Icon = explorer(r#"<path d="M8 4l4 4 4-4M8 20l4-4 4 4M4 12h16"/>"#);
/// Show ignored files.
pub const EYE: Icon = explorer(icons::EYE.body);
/// Start under the debugger.
pub const BUG: Icon = explorer(
    r#"<rect x="8" y="7" width="8" height="13" rx="4"/><path d="M4 13h4M16 13h4M5 7.5l3 2M19 7.5l-3 2M5 19.5l3-2M19 19.5l-3-2M10 4l1 2.5M14 4l-1 2.5"/>"#,
);
/// Run with Hot Reload.
pub const LIGHTNING: Icon = explorer(icons::BOLT.body);
/// The browser bar's screenshot button.
pub const CAMERA: Icon = explorer(
    r#"<path d="M4 10a2 2 0 0 1 2-2h1l2-3h6l2 3h1a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z"/><circle cx="12" cy="13" r="3"/>"#,
);
/// The browser bar's element picker, where the bar is too narrow for its words.
pub const PICK: Icon =
    explorer(r#"<path d="M4 9V4h5M15 4h5v5M4 15v5h5M12 12l9 3-4 1.5L15.5 21z"/>"#);
/// The browser bar's "Send errors", where the bar is too narrow for its words.
pub const ERRORS: Icon = explorer(icons::LINK_DROPPED.body);
/// Stop a run.
pub const STOP: Icon = explorer(r#"<path d="M6.5 6.5h11v11h-11z" fill="white"/>"#);
/// Start a run again.
pub const RESTART: Icon = explorer(icons::REFRESH.body);
