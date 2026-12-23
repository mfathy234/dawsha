//! Reads and writes the shared `.dawsha/http` workspace file layout.

use crate::slug;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Returns the Dawsha 1 collection folder for a project, or app-data personal folder.
pub fn workspace_root(project_dir: Option<&str>) -> PathBuf {
    match project_dir {
        Some(project) => Path::new(project).join(".dawsha").join("http"),
        None => dawsha_core::portable::shared_data_dir()
            .unwrap_or_else(|| {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir)
                    .join("Dawsha")
            })
            .join("http")
            .join("personal"),
    }
}

/// Loads collection metadata, nested request files, environments, and globals.
pub fn load_workspace(root: &Path) -> Result<Value, String> {
    let boundary = root
        .parent()
        .ok_or_else(|| "The HTTP workspace path has no parent folder.".to_owned())?;
    crate::files::validate_boundary(root, boundary)?;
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
            let mut collection: Value = crate::files::read_json_with_boundary(
                &path.join("collection.json"),
                Value::Null,
                boundary,
            )?;
            if collection.is_null() {
                continue;
            }
            collection["dir"] = Value::String(path.to_string_lossy().into_owned());
            collection["requests"] = Value::Object(Map::new());
            walk_requests(&path, &mut collection["requests"], boundary)?;
            collections.push(collection);
        }
    }
    let mut environments = Vec::new();
    let env_dir = root.join("environments");
    crate::files::validate_boundary(&env_dir, boundary)?;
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
                let value =
                    crate::files::read_json_with_boundary(&entry.path(), Value::Null, boundary)?;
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
        crate::files::read_json_with_boundary(
            &root.join("globals.json"),
            Value::Array(Vec::new()),
            boundary,
        )?,
    );
    output.insert("activeEnvironmentId".into(), Value::Null);
    Ok(Value::Object(output))
}

fn walk_requests(dir: &Path, requests: &mut Value, boundary: &Path) -> Result<(), String> {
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
            walk_requests(&entry.path(), requests, boundary)?;
        } else if entry.file_name() != "collection.json"
            && entry.path().extension().is_some_and(|ext| ext == "json")
        {
            let request: Value =
                crate::files::read_json_with_boundary(&entry.path(), Value::Null, boundary)?;
            if let Some(id) = request.get("id").and_then(Value::as_str).map(str::to_owned) {
                requests[id] = request;
            }
        }
    }
    Ok(())
}

/// Saves the Dawsha 1 compatible per-collection and per-request JSON layout.
pub fn save_workspace(root: &Path, workspace: &Value) -> Result<(), String> {
    let _writer = WORKSPACE_WRITER
        .lock()
        .map_err(|_| "HTTP workspace storage is unavailable for writing.".to_owned())?;
    save_workspace_locked(root, workspace)
}

/// Loads, changes, and saves one workspace while excluding other concurrent transactions.
pub fn transaction_workspace<T>(
    root: &Path,
    action: impl FnOnce(&mut Value) -> Result<T, String>,
) -> Result<T, String> {
    let _writer = WORKSPACE_WRITER
        .lock()
        .map_err(|_| "HTTP workspace storage is unavailable for writing.".to_owned())?;
    let mut workspace = load_workspace(root)?;
    let result = action(&mut workspace)?;
    save_workspace_locked(root, &workspace)?;
    Ok(result)
}

fn save_workspace_locked(root: &Path, workspace: &Value) -> Result<(), String> {
    let boundary = root
        .parent()
        .ok_or_else(|| "The HTTP workspace path has no parent folder.".to_owned())?;
    crate::files::validate_boundary(&root.join(".dawsha-write-check"), boundary)?;
    let mut desired = std::collections::BTreeSet::new();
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
        let collection_file = dir.join("collection.json");
        crate::files::atomic_json_with_boundary(
            &collection_file,
            &Value::Object(meta),
            Some(boundary),
        )?;
        desired.insert(collection_file);
        if let Some(requests) = collection.get("requests").and_then(Value::as_object) {
            for (request_id, request) in requests {
                let request_name = request
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("item");
                let request_file = dir.join(format!("{}.json", slug(request_name, request_id)));
                crate::files::atomic_json_with_boundary(&request_file, request, Some(boundary))?;
                desired.insert(request_file);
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
        let environment_file = root
            .join("environments")
            .join(format!("{}.json", slug(name, id)));
        crate::files::atomic_json_with_boundary(&environment_file, &shared, Some(boundary))?;
        desired.insert(environment_file);
    }
    let mut globals = workspace
        .get("globals")
        .cloned()
        .unwrap_or(Value::Array(Vec::new()));
    strip_variable_values(Some(&mut globals));
    let globals_file = root.join("globals.json");
    crate::files::atomic_json_with_boundary(&globals_file, &globals, Some(boundary))?;
    desired.insert(globals_file);
    let mut files = Vec::new();
    collect_managed_json_files(root, boundary, &mut files)?;
    for file in files {
        if !desired.contains(&file) {
            match fs::remove_file(file) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err("An old HTTP workspace file could not be removed.".to_owned()),
            }
        }
    }
    Ok(())
}

static WORKSPACE_WRITER: Mutex<()> = Mutex::new(());

fn collect_managed_json_files(
    root: &Path,
    boundary: &Path,
    output: &mut Vec<PathBuf>,
) -> Result<(), String> {
    for entry in fs::read_dir(root)
        .map_err(|_| "The HTTP workspace folder could not be listed.".to_owned())?
    {
        let entry = entry.map_err(|_| "A workspace entry could not be inspected.".to_owned())?;
        let kind = entry
            .file_type()
            .map_err(|_| "A workspace entry could not be inspected.".to_owned())?;
        if kind.is_symlink() {
            return Err("The HTTP workspace cannot contain symbolic links.".into());
        }
        let path = entry.path();
        if kind.is_file() && entry.file_name() == "globals.json" {
            output.push(path);
        } else if kind.is_dir()
            && (entry.file_name() == "environments" || path.join("collection.json").is_file())
        {
            collect_json_files(&path, boundary, output)?;
        }
    }
    Ok(())
}

fn collect_json_files(
    dir: &Path,
    boundary: &Path,
    output: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if !dir.exists() {
        return Ok(());
    }
    crate::files::validate_boundary(dir, boundary)?;
    for entry in fs::read_dir(dir)
        .map_err(|_| "The HTTP workspace folder could not be listed.".to_owned())?
    {
        let entry = entry.map_err(|_| "A workspace entry could not be inspected.".to_owned())?;
        let kind = entry
            .file_type()
            .map_err(|_| "A workspace entry could not be inspected.".to_owned())?;
        if kind.is_symlink() {
            return Err("The HTTP workspace cannot contain symbolic links.".into());
        }
        if kind.is_dir() {
            collect_json_files(&entry.path(), boundary, output)?;
        } else if entry
            .path()
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            output.push(entry.path());
        }
    }
    Ok(())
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
