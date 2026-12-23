//! Where a `{{name}}` of the open request is defined, and changing or adding it from its card.

use super::http_persistence::save_workspace;
use super::HttpState;
use crate::app::{App, Msg};
use iced::Task;
use serde_json::{json, Value};

/// The set of variables a name lives in, or would be added to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Environment(String),
    Collection(String),
    Globals,
}

/// What the card knows about one name.
pub struct Found {
    pub scope: Scope,
    /// The words naming where the value comes from.
    pub source: String,
    /// Absent when the name is not defined.
    pub value: Option<String>,
    pub secret: bool,
    pub built_in: bool,
    /// The name of the set a new variable goes to.
    pub target: String,
}

fn entry<'a>(variables: &'a Value, name: &str) -> Option<&'a Value> {
    variables
        .as_array()?
        .iter()
        .find(|variable| variable["key"] == name && variable["enabled"] != false)
}

fn value_of(variable: &Value, scope: &Scope) -> String {
    let text = |key: &str| variable[key].as_str().unwrap_or("").to_owned();
    if matches!(scope, Scope::Collection(_)) {
        return text("value");
    }
    let current = text("currentValue");
    if current.is_empty() {
        text("sharedValue")
    } else {
        current
    }
}

fn named<'a>(items: &'a Value, id: Option<&str>) -> Option<&'a Value> {
    let id = id?;
    items.as_array()?.iter().find(|item| item["id"] == id)
}

/// The environment, then the collection, then globals, as a send looks a name up.
pub fn find(state: &HttpState, name: &str) -> Found {
    let workspace = state.workspace.as_ref().unwrap_or(&Value::Null);
    let environment = named(
        &workspace["environments"],
        workspace["activeEnvironmentId"].as_str(),
    );
    let collection = named(&workspace["collections"], state.collection_id.as_deref());
    let of = |set: &Value, key: &str| set[key].as_str().unwrap_or("").to_owned();
    let mut places = Vec::new();
    if let Some(environment) = environment {
        let label = of(environment, "name");
        places.push((
            Scope::Environment(of(environment, "id")),
            &environment["variables"],
            format!("From the {label} environment"),
            label,
        ));
    }
    if let Some(collection) = collection {
        let label = of(collection, "name");
        places.push((
            Scope::Collection(of(collection, "id")),
            &collection["variables"],
            format!("From the {label} collection"),
            label,
        ));
    }
    let target = places.first().map_or_else(
        || (Scope::Globals, "globals".to_owned()),
        |place| (place.0.clone(), place.3.clone()),
    );
    places.push((
        Scope::Globals,
        &workspace["globals"],
        "From globals".to_owned(),
        "globals".to_owned(),
    ));
    for (scope, variables, source, label) in places {
        if let Some(variable) = entry(variables, name) {
            return Found {
                value: Some(value_of(variable, &scope)),
                secret: variable["type"] == "secret" || dawsha_http::sensitive(name),
                scope,
                source,
                built_in: false,
                target: label,
            };
        }
    }
    let built_in = name.starts_with('$');
    Found {
        source: if built_in {
            "Built in, a new value on every send"
        } else {
            "Not defined"
        }
        .to_owned(),
        value: None,
        secret: dawsha_http::sensitive(name),
        built_in,
        scope: target.0,
        target: target.1,
    }
}

/// Opens the input. A secret starts empty, so its value is never put on screen.
pub(super) fn edit(app: &mut App) -> Task<Msg> {
    let Some(name) = app.http.variable_card.clone() else {
        return Task::none();
    };
    let found = find(&app.http, &name);
    let initial = found.value.filter(|_| !found.secret).unwrap_or_default();
    app.http.variable_text = Some(initial);
    iced::widget::operation::focus(input_id())
}

pub fn input_id() -> iced::widget::Id {
    iced::widget::Id::new("http-variable-value")
}

fn set_of<'a>(workspace: &'a mut Value, scope: &Scope) -> Option<&'a mut Value> {
    let (list, id) = match scope {
        Scope::Globals => return workspace.get_mut("globals"),
        Scope::Environment(id) => ("environments", id),
        Scope::Collection(id) => ("collections", id),
    };
    workspace
        .get_mut(list)?
        .as_array_mut()?
        .iter_mut()
        .find(|item| item["id"] == id.as_str())
        .map(|item| &mut item["variables"])
}

fn write(rows: &mut Vec<Value>, scope: &Scope, name: &str, value: String, secret: bool) {
    let collection = matches!(scope, Scope::Collection(_));
    let field = if collection { "value" } else { "currentValue" };
    let enabled = rows
        .iter()
        .position(|row| row["key"] == name && row["enabled"] != false);
    if let Some(row) = enabled.and_then(|at| rows.get_mut(at)) {
        row[field] = Value::String(value);
        return;
    }
    let shared = if secret { "" } else { value.as_str() };
    let row = if collection {
        json!({"key": name, "value": value, "enabled": true})
    } else {
        json!({"key": name, "type": if secret { "secret" } else { "default" },
            "sharedValue": shared, "currentValue": value, "enabled": true})
    };
    match rows.iter_mut().find(|old| old["key"] == name) {
        Some(old) => *old = row,
        None => rows.push(row),
    }
}

pub(super) fn save(app: &mut App) -> Task<Msg> {
    let (Some(name), Some(value)) = (
        app.http.variable_card.clone(),
        app.http.variable_text.clone(),
    ) else {
        return Task::none();
    };
    let found = find(&app.http, &name);
    // An empty input must not wipe the stored secret.
    if found.built_in || found.secret && value.is_empty() {
        return Task::none();
    }
    let Some(workspace) = app.http.workspace.as_mut() else {
        return Task::none();
    };
    let Some(set) = set_of(workspace, &found.scope) else {
        return Task::none();
    };
    if !set.is_array() {
        *set = json!([]);
    }
    if let Some(rows) = set.as_array_mut() {
        write(rows, &found.scope, &name, value, found.secret);
    }
    app.http.variable_card = None;
    app.http.variable_text = None;
    crate::app::http_editor::refresh_variables(&mut app.http);
    save_workspace(app)
}
