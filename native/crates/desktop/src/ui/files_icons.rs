//! The icons only the Files screen draws, from the released app's explorer and debug icon sets.

use super::icons::Icon;

const fn explorer(body: &'static str) -> Icon {
    Icon {
        size: 15,
        body,
        stroke: 1.75,
    }
}

/// A new file.
pub const NEW_FILE: Icon = explorer(
    r#"<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/><path d="M12 12v6M9 15h6"/>"#,
);
/// A new folder.
pub const NEW_FOLDER: Icon = explorer(
    r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M12 11v6M9 14h6"/>"#,
);
/// Read the folder again.
pub const RELOAD: Icon = explorer(r#"<path d="M20 11a8 8 0 1 0-2.3 5.7"/><path d="M20 4v7h-7"/>"#);
/// Close every folder.
pub const FOLD_ALL: Icon =
    explorer(r#"<path d="M7 8l5-4 5 4"/><path d="M7 16l5 4 5-4"/><path d="M5 12h14"/>"#);
/// Show ignored files.
pub const EYE: Icon = explorer(
    r#"<path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7-10-7-10-7z"/><circle cx="12" cy="12" r="3"/>"#,
);
/// Start under the debugger.
pub const BUG: Icon = explorer(
    r#"<path d="M9 4l1.5 2 M15 4l-1.5 2"/><rect x="7" y="7" width="10" height="13" rx="5"/><path d="M12 11v9 M3 12h4 M17 12h4 M4 6l3 2 M20 6l-3 2 M4 19l3-2 M20 19l-3-2"/>"#,
);
/// Run with Hot Reload.
pub const LIGHTNING: Icon = explorer(r#"<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>"#);
/// The browser bar's screenshot button.
pub const CAMERA: Icon =
    explorer(r#"<path d="M4 8h3l2-3h6l2 3h3v11H4z"/><circle cx="12" cy="13" r="3.5"/>"#);
/// The browser bar's element picker, where the bar is too narrow for its words.
pub const PICK: Icon =
    explorer(r#"<circle cx="12" cy="12" r="6"/><path d="M12 2v4M12 18v4M2 12h4M18 12h4"/>"#);
/// The browser bar's "Send errors", where the bar is too narrow for its words.
pub const ERRORS: Icon =
    explorer(r#"<path d="M12 4l9 16H3z"/><path d="M12 10v4"/><path d="M12 17h.01"/>"#);
/// Stop a run.
pub const STOP: Icon = explorer(r#"<rect x="6" y="6" width="12" height="12" rx="1.5"/>"#);
/// Start a run again.
pub const RESTART: Icon = explorer(r#"<path d="M20 12a8 8 0 1 1-2.5-5.8 M20 4v5h-5"/>"#);
