//! Switches query parameters between table and bulk editor formats.

use super::*;

/// Toggles the query parameter editing mode; the request itself does not change.
pub(super) fn update(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    crate::app::http_editor::commit_section(&mut app.http);
    app.http.params_bulk_edit = !app.http.params_bulk_edit;
    crate::app::http_editor::select_section(&mut app.http);
    persist_tabs(app)
}
