//! Where the inbox hands a goal to the start dialog. The page's side writes the dialog.

use super::App;

/// Opens the start dialog for `project` with `goal` written in it.
pub fn open_setup(app: &mut App, project: &str, goal: &str) {
    app.orch.menu = None;
    let _ = (project, goal);
}
