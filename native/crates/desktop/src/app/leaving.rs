//! What quitting would lose or stop, and whether the person has to be asked first.

use super::App;
use serde_json::Value;

/// Names every piece of unsaved text that quitting would discard. Database rows are counted apart.
fn unsaved_work(app: &App) -> Vec<String> {
    let mut items = app.files.dirty_paths();
    if !app.files.scm.commit_message.trim().is_empty() {
        items.push("Commit message".into());
    }
    if crate::instruction_files::is_dirty(&app.instructions) {
        if let Some(file) = app.instructions.editing {
            items.push(format!("Edits to {}", file.as_str()));
        }
    }
    if !app.chat.draft.trim().is_empty() {
        items.push("Chat draft".into());
    }
    if app
        .missions
        .wizard
        .as_ref()
        .is_some_and(crate::missions_ui::wizard::WizardState::has_work)
    {
        items.push("New mission instructions".into());
    }
    if let Some(open) = &app.drawing.open {
        if open.busy || open.editor.changed() {
            items.push(match open.editor.name.trim() {
                "" => "Drawing without a name".into(),
                name => format!("Drawing {name}"),
            });
        }
    }
    if let Some(editor) = &app.notebook.diagrams.editor {
        if editor.changed() {
            items.push(crate::diagram_edit::title(&editor.source()).into());
        }
    }
    items.extend(unsaved_requests(app));
    items
}

/// The work quitting would cut off. It holds no unsaved text.
fn stopping_work(app: &App) -> Vec<String> {
    let mut items = Vec::new();
    if app.http.sending {
        items.push("HTTP request in progress".into());
    }
    if app.http.running {
        items.push("HTTP collection run in progress".into());
    }
    items
}

/// Opens the leaving question when something would be lost or stopped; false when quitting is safe.
pub(super) fn must_ask(app: &mut App) -> bool {
    ask_about(app, Vec::new())
}

/// As [`must_ask`], for a plain quit: one that installs an update also ends the running sessions.
pub(super) fn must_ask_to_quit(app: &mut App) -> bool {
    let running = app.panes.iter().filter(|pane| !pane.ended()).count();
    let mut ends = Vec::new();
    if running > 0 && super::update::installs_on_quit(app) {
        let word = if running == 1 { "session" } else { "sessions" };
        ends.push(format!(
            "{running} running {word}: the downloaded update installs on quit"
        ));
    }
    ask_about(app, ends)
}

fn ask_about(app: &mut App, ends: Vec<String>) -> bool {
    app.db.hold_cells();
    let files = app.files.dirty_paths().len();
    let items = unsaved_work(app);
    let mut stops = stopping_work(app);
    stops.extend(ends);
    if items.is_empty() && stops.is_empty() && app.db.pending_changes() == 0 {
        return false;
    }
    app.quit_only_files = items.len() == files;
    app.quit_stops = stops;
    app.confirm_quit = Some(items);
    true
}

/// Names every open request tab that holds unsaved changes or text that no longer parses.
fn unsaved_requests(app: &App) -> Vec<String> {
    let http = &app.http;
    let shown = http.request_tab_id.as_ref();
    http.open_requests
        .iter()
        .chain(shown.filter(|id| !http.open_requests.contains(id)))
        .filter_map(|id| {
            let (text, dirty) = if shown == Some(id) {
                (http.editor.text(), http.request_is_dirty)
            } else {
                let tab = http.request_tabs.get(id)?;
                (tab.editor_text.clone(), tab.dirty)
            };
            let parsed = serde_json::from_str::<Value>(&text).ok();
            if !dirty && parsed.is_some() {
                return None;
            }
            let name = parsed
                .as_ref()
                .and_then(|request| request["name"].as_str())
                .or_else(|| saved_name(app, id))
                .filter(|name| !name.trim().is_empty())
                .unwrap_or("without a name");
            Some(format!("HTTP request {name}"))
        })
        .collect()
}

fn saved_name<'a>(app: &'a App, id: &str) -> Option<&'a str> {
    app.http.workspace.as_ref()?["collections"]
        .as_array()?
        .iter()
        .find_map(|collection| collection["requests"][id]["name"].as_str())
}
