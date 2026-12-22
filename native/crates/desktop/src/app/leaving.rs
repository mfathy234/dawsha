//! What quitting would lose or stop, and whether the person has to be asked first.

use super::http_editor;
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
    items.extend(unsaved_request(app));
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
    app.db.hold_cells();
    let files = app.files.dirty_paths().len();
    let items = unsaved_work(app);
    let stops = stopping_work(app);
    if items.is_empty() && stops.is_empty() && app.db.pending_changes() == 0 {
        return false;
    }
    app.quit_only_files = items.len() == files;
    app.quit_stops = stops;
    app.confirm_quit = Some(items);
    true
}

/// The open request's name, when saving it would store something else than what is saved.
fn unsaved_request(app: &App) -> Option<String> {
    let (workspace, collection, id) = http_editor::selected(&app.http)?;
    let original = workspace
        .get("collections")?
        .as_array()?
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(collection))?
        .get("requests")?
        .get(id)?;
    let changed = match http_editor::edited_request(&app.http) {
        Ok(edited) => {
            let key = if app.http.script_phase {
                "preRequest"
            } else {
                "postResponse"
            };
            comparable(edited, Some((key, app.http.script_editor.text())))
                != comparable(original.clone(), None)
        }
        // Text that no longer parses can only be something the person typed.
        Err(_) => true,
    };
    let name = original
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or("without a name");
    changed.then(|| format!("HTTP request {name}"))
}

/// A request without what differs between the editor and the saved file but means nothing: the
/// id and empty scripts.
fn comparable(mut request: Value, script: Option<(&str, String)>) -> Value {
    let Some(fields) = request.as_object_mut() else {
        return request;
    };
    fields.remove("id");
    let mut scripts = match fields.remove("scripts") {
        Some(Value::Object(scripts)) => scripts,
        Some(other) => {
            fields.insert("scripts".into(), other);
            return request;
        }
        None => serde_json::Map::new(),
    };
    if let Some((key, text)) = script {
        scripts.insert(key.into(), Value::String(text));
    }
    scripts.retain(|_, value| value.as_str() != Some(""));
    if !scripts.is_empty() {
        fields.insert("scripts".into(), Value::Object(scripts));
    }
    request
}
