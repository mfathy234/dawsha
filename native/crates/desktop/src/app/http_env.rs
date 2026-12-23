//! The Environments page: choosing, naming, editing and removing variable sets.

use super::http_collections::fresh_id;
use super::http_persistence::save_workspace;
use super::*;

/// How long typing rests before the variables are written.
const SAVE_AFTER: std::time::Duration = std::time::Duration::from_millis(350);

/// One action of the Environments page.
#[derive(Debug, Clone)]
pub enum EnvMsg {
    /// Opens an environment's variables, or the globals.
    Select(Option<String>),
    /// Makes a new environment and opens it.
    New,
    /// Types the open environment's name.
    Rename(String),
    /// Types one field of a variable row; the row after the last makes a new one.
    Cell(usize, &'static str, String),
    /// Switches a variable on or off.
    Toggle(usize, bool),
    /// Switches a variable between plain and secret.
    ToggleSecret(usize),
    /// Asks before removing a variable.
    AskDelete(usize),
    /// Keeps the variable.
    CancelDelete,
    /// Removes the variable.
    ConfirmDelete,
    /// Shows or hides secret values.
    Reveal,
    /// Typing rested; the number tells whether more was typed since.
    Save(u64),
}

/// Applies one action of the page.
pub(super) fn update(app: &mut crate::app::App, message: EnvMsg) -> Task<crate::app::Msg> {
    match message {
        EnvMsg::Select(id) => {
            app.http.editing_cell = None;
            app.http.env_edit = id;
            app.http.env_reveal = false;
            app.http.delete_variable = None;
            flush(app)
        }
        EnvMsg::New => {
            let Some(workspace) = app.http.workspace.as_mut() else {
                return Task::none();
            };
            let count = workspace["environments"].as_array().map_or(0, Vec::len);
            let id = fresh_id("environment");
            let environment = json!({
                "id": id,
                "name": format!("Environment {}", count + 1),
                "variables": [],
            });
            if let Err(error) = dawsha_http::add_environment(workspace, environment) {
                app.http.error = Some(error);
                return Task::none();
            }
            app.http.env_edit = Some(id);
            app.http.env_reveal = false;
            save_workspace(app)
        }
        EnvMsg::Rename(name) => {
            let Some(id) = app.http.env_edit.clone() else {
                return Task::none();
            };
            let Some(workspace) = app.http.workspace.as_mut() else {
                return Task::none();
            };
            match dawsha_http::rename_environment(workspace, &id, &name) {
                Ok(()) => later(app),
                Err(error) => {
                    app.http.error = Some(error);
                    Task::none()
                }
            }
        }
        EnvMsg::Cell(index, field, value) => change(app, |rows| {
            if index == rows.len() {
                rows.push(blank());
            }
            let Some(row) = rows.get_mut(index) else {
                return;
            };
            // The current value follows the shared one until it is given its own.
            if field == "sharedValue" && row["currentValue"] == row["sharedValue"] {
                row["currentValue"] = Value::String(value.clone());
            }
            row[field] = Value::String(value);
        }),
        EnvMsg::Toggle(index, on) => change(app, |rows| {
            if let Some(row) = rows.get_mut(index) {
                row["enabled"] = Value::Bool(on);
            }
        }),
        EnvMsg::ToggleSecret(index) => change(app, |rows| {
            let Some(row) = rows.get_mut(index) else {
                return;
            };
            let secret = row["type"].as_str() == Some("secret");
            if !secret && row["currentValue"].as_str().is_none_or(str::is_empty) {
                row["currentValue"] = row["sharedValue"].clone();
            }
            row["type"] = Value::String(if secret { "default" } else { "secret" }.to_owned());
            row["sharedValue"] = Value::String(String::new());
        }),
        EnvMsg::AskDelete(index) => {
            app.http.delete_variable = variables(&app.http)
                .and_then(|rows| rows.get(index))
                .map(|row| (index, row["key"].as_str().unwrap_or("").to_owned()));
            Task::none()
        }
        EnvMsg::CancelDelete => {
            app.http.delete_variable = None;
            Task::none()
        }
        EnvMsg::ConfirmDelete => {
            let Some((index, _)) = app.http.delete_variable.take() else {
                return Task::none();
            };
            change(app, |rows| {
                if index < rows.len() {
                    rows.remove(index);
                }
            })
        }
        EnvMsg::Reveal => {
            app.http.env_reveal = !app.http.env_reveal;
            Task::none()
        }
        EnvMsg::Save(seq) => {
            if seq == app.http.env_seq {
                flush(app)
            } else {
                Task::none()
            }
        }
    }
}

/// Writes typed variables that are still waiting.
pub(super) fn flush(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    if !std::mem::take(&mut app.http.env_dirty) {
        return Task::none();
    }
    save_workspace(app)
}

/// The variable rows of the open environment, or the globals.
pub(crate) fn variables(state: &HttpState) -> Option<&Vec<Value>> {
    let workspace = state.workspace.as_ref()?;
    match state.env_edit.as_deref() {
        None => workspace["globals"].as_array(),
        Some(id) => workspace["environments"]
            .as_array()?
            .iter()
            .find(|item| item["id"].as_str() == Some(id))?["variables"]
            .as_array(),
    }
}

fn blank() -> Value {
    json!({"key":"","type":"default","sharedValue":"","currentValue":"","enabled":true})
}

fn change(app: &mut crate::app::App, edit: impl FnOnce(&mut Vec<Value>)) -> Task<crate::app::Msg> {
    let open = app.http.env_edit.clone();
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    let slot = match open.as_deref() {
        None => workspace.get_mut("globals"),
        Some(id) => workspace["environments"]
            .as_array_mut()
            .and_then(|items| items.iter_mut().find(|item| item["id"] == id))
            .map(|environment| &mut environment["variables"]),
    };
    let Some(slot) = slot else {
        return Task::none();
    };
    if !slot.is_array() {
        *slot = json!([]);
    }
    if let Some(rows) = slot.as_array_mut() {
        edit(rows);
    }
    crate::app::http_editor::refresh_variables(&mut app.http);
    later(app)
}

fn later(app: &mut crate::app::App) -> Task<crate::app::Msg> {
    app.http.env_dirty = true;
    app.http.env_seq = app.http.env_seq.wrapping_add(1);
    let seq = app.http.env_seq;
    let (done, rested) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        std::thread::sleep(SAVE_AFTER);
        let _ = done.send(());
    });
    crate::work::perform(rested, move |_| {
        crate::app::Msg::Http(HttpMsg::Env(EnvMsg::Save(seq)))
    })
}
