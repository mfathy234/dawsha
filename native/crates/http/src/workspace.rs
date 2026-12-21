//! Reads and writes the shared `.dawsha/http` workspace file layout.

use crate::{atomic_json, read_json, slug};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Returns the Electron collection folder for a project, or app-data personal folder.
pub fn workspace_root(project_dir: Option<&str>) -> PathBuf {
    match project_dir {
        Some(project) => Path::new(project).join(".dawsha").join("http"),
        None => std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Dawsha")
            .join("http")
            .join("personal"),
    }
}

/// Loads collection metadata, nested request files, environments, and globals.
pub fn load_workspace(root: &Path) -> Result<Value, String> {
    let mut output = Map::new();
    let mut collections = Vec::new();
    if root.exists() {
        for item in fs::read_dir(root)
            .map_err(|_| "The HTTP workspace folder could not be listed.".to_owned())?
        {
            let item = item.map_err(|_| "A workspace entry could not be read.".to_owned())?;
            let kind = item
                .file_type()
                .map_err(|_| "A workspace entry could not be inspected.".to_owned())?;
            if kind.is_symlink() {
                return Err("The HTTP workspace cannot contain symbolic links.".into());
            }
            if !kind.is_dir() || item.file_name() == "environments" {
                continue;
            }
            let path = item.path();
            let mut collection: Value = read_json(&path.join("collection.json"), Value::Null)?;
            if collection.is_null() {
                continue;
            }
            collection["dir"] = Value::String(path.to_string_lossy().into_owned());
            collection["requests"] = Value::Object(Map::new());
            walk_requests(&path, &mut collection["requests"])?;
            collections.push(collection);
        }
    }
    let mut environments = Vec::new();
    let env_dir = root.join("environments");
    if env_dir.exists() {
        for entry in fs::read_dir(env_dir)
            .map_err(|_| "The environment folder could not be listed.".to_owned())?
        {
            let entry = entry.map_err(|_| "An environment file could not be read.".to_owned())?;
            if entry
                .file_type()
                .map_err(|_| "An environment file could not be inspected.".to_owned())?
                .is_file()
                && entry.path().extension().is_some_and(|ext| ext == "json")
            {
                let value = read_json(&entry.path(), Value::Null)?;
                if !value.is_null() {
                    environments.push(value);
                }
            }
        }
    }
    output.insert("projectDir".into(), Value::Null);
    output.insert("collections".into(), Value::Array(collections));
    output.insert("environments".into(), Value::Array(environments));
    output.insert(
        "globals".into(),
        read_json(&root.join("globals.json"), Value::Array(Vec::new()))?,
    );
    output.insert("activeEnvironmentId".into(), Value::Null);
    Ok(Value::Object(output))
}

fn walk_requests(dir: &Path, requests: &mut Value) -> Result<(), String> {
    for entry in
        fs::read_dir(dir).map_err(|_| "A collection folder could not be listed.".to_owned())?
    {
        let entry = entry.map_err(|_| "A collection entry could not be read.".to_owned())?;
        let kind = entry
            .file_type()
            .map_err(|_| "A collection entry could not be inspected.".to_owned())?;
        if kind.is_symlink() {
            return Err("The HTTP workspace cannot contain symbolic links.".into());
        }
        if kind.is_dir() {
            walk_requests(&entry.path(), requests)?;
        } else if entry.file_name() != "collection.json"
            && entry.path().extension().is_some_and(|ext| ext == "json")
        {
            let request: Value = read_json(&entry.path(), Value::Null)?;
            if let Some(id) = request.get("id").and_then(Value::as_str).map(str::to_owned) {
                requests[id] = request;
            }
        }
    }
    Ok(())
}

/// Saves the Electron-compatible per-collection and per-request JSON layout.
pub fn save_workspace(root: &Path, workspace: &Value) -> Result<(), String> {
    for collection in workspace
        .get("collections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = collection
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "A collection is missing its id.".to_owned())?;
        let name = collection
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("item");
        let dir = root.join(slug(name, id));
        let mut meta = collection
            .as_object()
            .cloned()
            .ok_or_else(|| "A collection must be a JSON object.".to_owned())?;
        meta.remove("dir");
        meta.remove("requests");
        atomic_json(&dir.join("collection.json"), &Value::Object(meta))?;
        if let Some(requests) = collection.get("requests").and_then(Value::as_object) {
            for (request_id, request) in requests {
                let request_name = request
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("item");
                atomic_json(
                    &dir.join(format!("{}.json", slug(request_name, request_id))),
                    request,
                )?;
            }
        }
    }
    for env in workspace
        .get("environments")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = env
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "An environment is missing its id.".to_owned())?;
        let name = env.get("name").and_then(Value::as_str).unwrap_or("item");
        let mut shared = env.clone();
        strip_variable_values(shared.get_mut("variables"));
        atomic_json(
            &root
                .join("environments")
                .join(format!("{}.json", slug(name, id))),
            &shared,
        )?;
    }
    let mut globals = workspace
        .get("globals")
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    strip_variable_values(Some(&mut globals));
    atomic_json(&root.join("globals.json"), &globals)
}

fn strip_variable_values(variables: Option<&mut Value>) {
    if let Some(rows) = variables.and_then(Value::as_array_mut) {
        for row in rows {
            if let Some(object) = row.as_object_mut() {
                object.remove("currentValue");
                if object.get("type").and_then(Value::as_str) == Some("secret") {
                    object.insert("sharedValue".to_owned(), Value::String(String::new()));
                }
            }
        }
    }
}
