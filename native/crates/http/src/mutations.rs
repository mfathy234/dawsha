//! Applies workspace edits to collections, folders, requests, and environments.

use serde_json::Value;

/// Saves or replaces a collection while preserving its existing request and folder maps.
pub fn save_collection(workspace: &mut Value, input: Value) -> Result<(), String> {
    let id = input
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "The collection is missing its id.".to_owned())?
        .to_owned();
    let items = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "The collection list is invalid.".to_owned())?;
    if let Some(previous) = items
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(&id))
    {
        let mut next = input.clone();
        next["requests"] = previous
            .get("requests")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        next["folders"] = input
            .get("folders")
            .cloned()
            .or_else(|| previous.get("folders").cloned())
            .unwrap_or_else(|| serde_json::json!({}));
        if let Some(item) = items
            .iter_mut()
            .find(|item| item.get("id").and_then(Value::as_str) == Some(&id))
        {
            *item = next;
        }
    } else {
        let mut next = input;
        next["requests"] = next
            .get("requests")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        next["folders"] = next
            .get("folders")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        items.push(next);
    }
    Ok(())
}

/// Deletes a named collection from the workspace.
pub fn delete_collection(workspace: &mut Value, id: &str) -> Result<(), String> {
    let items = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "The collection list is invalid.".to_owned())?;
    let before = items.len();
    items.retain(|item| item.get("id").and_then(Value::as_str) != Some(id));
    if items.len() == before {
        return Err("The collection was not found.".into());
    }
    Ok(())
}

/// Saves environment values and preserves secret values omitted by the editor.
pub fn save_environment(workspace: &mut Value, mut environment: Value) -> Result<(), String> {
    let id = environment
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "The environment is missing its id.".to_owned())?
        .to_owned();
    let items = workspace
        .get_mut("environments")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "The environment list is invalid.".to_owned())?;
    let previous = items
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(&id));
    preserve_secret_values(
        environment.get_mut("variables"),
        previous.and_then(|item| item.get("variables")),
    );
    if let Some(index) = items
        .iter()
        .position(|item| item.get("id").and_then(Value::as_str) == Some(&id))
    {
        items[index] = environment;
    } else {
        items.push(environment);
    }
    Ok(())
}

/// Saves global values and preserves secret values omitted by the editor.
pub fn save_globals(workspace: &mut Value, mut globals: Value) -> Result<(), String> {
    if !globals.is_array() {
        return Err("The global variable list is invalid.".into());
    }
    preserve_secret_values(Some(&mut globals), workspace.get("globals"));
    workspace["globals"] = globals;
    Ok(())
}

fn preserve_secret_values(incoming: Option<&mut Value>, previous: Option<&Value>) {
    let old = previous
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(rows) = incoming.and_then(Value::as_array_mut) {
        for row in rows {
            if row.get("type").and_then(Value::as_str) != Some("secret")
                || row
                    .get("currentValue")
                    .and_then(Value::as_str)
                    .is_some_and(|value| !value.is_empty())
            {
                continue;
            }
            let key = row.get("key").and_then(Value::as_str);
            let value = old
                .iter()
                .find(|item| item.get("key").and_then(Value::as_str) == key)
                .and_then(|item| item.get("currentValue"))
                .cloned()
                .unwrap_or_else(|| Value::String(String::new()));
            row["currentValue"] = value;
        }
    }
}

/// Adds an environment, rejecting an id that already exists.
pub fn add_environment(workspace: &mut Value, environment: Value) -> Result<(), String> {
    let id = environment
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "The environment is missing its id.".to_owned())?;
    let items = workspace
        .get_mut("environments")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "The environment list is invalid.".to_owned())?;
    if items
        .iter()
        .any(|item| item.get("id").and_then(Value::as_str) == Some(id))
    {
        return Err("An environment with this id already exists.".to_owned());
    }
    items.push(environment);
    Ok(())
}

/// Renames an environment while preserving its id and variables.
pub fn rename_environment(workspace: &mut Value, id: &str, name: &str) -> Result<(), String> {
    let item = workspace
        .get_mut("environments")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| "The environment was not found.".to_owned())?;
    item["name"] = Value::String(name.to_owned());
    Ok(())
}

/// Deletes an environment and clears it as active when needed.
pub fn delete_environment(workspace: &mut Value, id: &str) -> Result<(), String> {
    let items = workspace
        .get_mut("environments")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "The environment list is invalid.".to_owned())?;
    let before = items.len();
    items.retain(|item| item.get("id").and_then(Value::as_str) != Some(id));
    if items.len() == before {
        return Err("The environment was not found.".to_owned());
    }
    if workspace.get("activeEnvironmentId").and_then(Value::as_str) == Some(id) {
        workspace["activeEnvironmentId"] = Value::Null;
    }
    Ok(())
}

/// Renames a collection and preserves its requests and folder tree.
pub fn rename_collection(workspace: &mut Value, id: &str, name: &str) -> Result<(), String> {
    let item = collection_mut(workspace, id)?;
    item["name"] = Value::String(name.to_owned());
    Ok(())
}

/// Duplicates a collection, assigning fresh ids to the collection, folders, and requests.
pub fn duplicate_collection(
    workspace: &mut Value,
    id: &str,
    new_id: &str,
    name: &str,
) -> Result<(), String> {
    let items = workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| "The collection list is invalid.".to_owned())?;
    let mut copy = items
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        .cloned()
        .ok_or_else(|| "The collection was not found.".to_owned())?;
    copy["id"] = Value::String(new_id.to_owned());
    copy["name"] = Value::String(name.to_owned());
    copy["dir"] = Value::String(String::new());
    let mut remap = std::collections::BTreeMap::new();
    if let Some(requests) = copy.get("requests").and_then(Value::as_object) {
        for key in requests.keys() {
            remap.insert(key.clone(), format!("{new_id}-{key}"));
        }
    }
    if let Some(folders) = copy.get("folders").and_then(Value::as_object) {
        for key in folders.keys() {
            remap.insert(key.clone(), format!("{new_id}-{key}"));
        }
    }
    remap_ids(&mut copy, &remap);
    items.push(copy);
    Ok(())
}

/// Moves a request or folder to a collection folder at a bounded insertion index.
pub fn move_item(
    collection: &mut Value,
    id: &str,
    parent_id: Option<&str>,
    index: usize,
) -> Result<(), String> {
    let folders = collection
        .get("folders")
        .and_then(Value::as_object)
        .ok_or_else(|| "The folder list is invalid.".to_owned())?;
    let requests = collection
        .get("requests")
        .and_then(Value::as_object)
        .ok_or_else(|| "The request list is invalid.".to_owned())?;
    if !folders.contains_key(id) && !requests.contains_key(id) {
        return Err("The HTTP item was not found.".to_owned());
    }
    let mut descendants = std::collections::BTreeSet::new();
    if folders.contains_key(id) {
        folder_descendants(id, folders, None, &mut descendants)?;
    }
    if parent_id.is_some_and(|parent| parent == id || descendants.contains(parent)) {
        return Err("A folder cannot be moved inside itself.".to_owned());
    }
    if let Some(parent) = parent_id {
        if !folders.contains_key(parent) {
            return Err("The parent folder was not found.".to_owned());
        }
    }
    detach(collection, id);
    let order = if let Some(parent) = parent_id {
        collection["folders"][parent]
            .get_mut("order")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| "The folder order is invalid.".to_owned())?
    } else {
        collection
            .get_mut("order")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| "The collection order is invalid.".to_owned())?
    };
    order.insert(index.min(order.len()), Value::String(id.to_owned()));
    Ok(())
}

/// Adds or replaces a request and places it at the end of its selected order list.
pub fn save_request(
    collection: &mut Value,
    parent_id: Option<&str>,
    request: Value,
) -> Result<(), String> {
    let id = request
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "The HTTP request is missing its id.".to_owned())?
        .to_owned();
    if collection
        .get("folders")
        .and_then(Value::as_object)
        .is_some_and(|folders| folders.contains_key(&id))
    {
        return Err("The HTTP item id is already a folder.".to_owned());
    }
    if let Some(parent) = parent_id {
        if !collection
            .get("folders")
            .and_then(Value::as_object)
            .is_some_and(|folders| folders.contains_key(parent))
        {
            return Err("The parent folder was not found.".to_owned());
        }
    }
    detach(collection, &id);
    let requests = collection
        .get_mut("requests")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "The request list is invalid.".to_owned())?;
    requests.insert(id.clone(), request);
    target_order(collection, parent_id)?.push(Value::String(id));
    Ok(())
}

/// Adds or replaces a folder and places it at the end of its selected order list.
pub fn save_folder(
    collection: &mut Value,
    parent_id: Option<&str>,
    folder: Value,
) -> Result<(), String> {
    let id = folder
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "The HTTP folder is missing its id.".to_owned())?
        .to_owned();
    if collection
        .get("requests")
        .and_then(Value::as_object)
        .is_some_and(|requests| requests.contains_key(&id))
    {
        return Err("The HTTP item id is already a request.".to_owned());
    }
    if parent_id.is_some_and(|parent| parent == id) {
        return Err("A folder cannot be nested inside itself.".to_owned());
    }
    if let Some(parent) = parent_id {
        if !collection
            .get("folders")
            .and_then(Value::as_object)
            .is_some_and(|folders| folders.contains_key(parent))
        {
            return Err("The parent folder was not found.".to_owned());
        }
    }
    let folders = collection
        .get_mut("folders")
        .and_then(Value::as_object_mut)
        .ok_or_else(|| "The folder list is invalid.".to_owned())?;
    folders.insert(id.clone(), folder);
    detach(collection, &id);
    target_order(collection, parent_id)?.push(Value::String(id));
    Ok(())
}

/// Deletes a request after its caller has presented the result of `delete_request_preview`.
pub fn delete_request(collection: &mut Value, id: &str) -> Result<(), String> {
    if collection
        .get_mut("requests")
        .and_then(Value::as_object_mut)
        .and_then(|items| items.remove(id))
        .is_none()
    {
        return Err("The HTTP request was not found.".to_owned());
    }
    detach(collection, id);
    Ok(())
}

/// Deletes a folder tree after its caller has presented the result of `delete_folder_preview`.
pub fn delete_folder(collection: &mut Value, id: &str) -> Result<(), String> {
    let folders = collection
        .get("folders")
        .and_then(Value::as_object)
        .ok_or_else(|| "The folder list is invalid.".to_owned())?;
    if !folders.contains_key(id) {
        return Err("The HTTP folder was not found.".to_owned());
    }
    let mut removed = std::collections::BTreeSet::new();
    let requests = collection.get("requests").and_then(Value::as_object);
    folder_descendants(id, folders, requests, &mut removed)?;
    detach(collection, id);
    if let Some(folders) = collection.get_mut("folders").and_then(Value::as_object_mut) {
        for item in &removed {
            folders.remove(item);
        }
    }
    if let Some(requests) = collection
        .get_mut("requests")
        .and_then(Value::as_object_mut)
    {
        for item in &removed {
            requests.remove(item);
        }
    }
    Ok(())
}

fn collection_mut<'a>(workspace: &'a mut Value, id: &str) -> Result<&'a mut Value, String> {
    workspace
        .get_mut("collections")
        .and_then(Value::as_array_mut)
        .and_then(|items| {
            items
                .iter_mut()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| "The collection was not found.".to_owned())
}
fn detach(collection: &mut Value, id: &str) {
    if let Some(order) = collection.get_mut("order").and_then(Value::as_array_mut) {
        order.retain(|item| item.as_str() != Some(id));
    }
    if let Some(folders) = collection.get_mut("folders").and_then(Value::as_object_mut) {
        for folder in folders.values_mut() {
            if let Some(order) = folder.get_mut("order").and_then(Value::as_array_mut) {
                order.retain(|item| item.as_str() != Some(id));
            }
        }
    }
}
fn target_order<'a>(
    collection: &'a mut Value,
    parent_id: Option<&str>,
) -> Result<&'a mut Vec<Value>, String> {
    if let Some(parent) = parent_id {
        collection
            .get_mut("folders")
            .and_then(Value::as_object_mut)
            .and_then(|items| items.get_mut(parent))
            .and_then(|item| item.get_mut("order"))
            .and_then(Value::as_array_mut)
            .ok_or_else(|| "The folder order is invalid.".to_owned())
    } else {
        collection
            .get_mut("order")
            .and_then(Value::as_array_mut)
            .ok_or_else(|| "The collection order is invalid.".to_owned())
    }
}
fn folder_descendants(
    id: &str,
    folders: &serde_json::Map<String, Value>,
    requests: Option<&serde_json::Map<String, Value>>,
    seen: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    if !seen.insert(id.to_owned()) {
        return Err("The folder tree contains a cycle.".to_owned());
    }
    if let Some(order) = folders
        .get(id)
        .and_then(|item| item.get("order"))
        .and_then(Value::as_array)
    {
        for child in order.iter().filter_map(Value::as_str) {
            if folders.contains_key(child) {
                folder_descendants(child, folders, requests, seen)?;
            } else if requests.is_some_and(|items| items.contains_key(child)) {
                seen.insert(child.to_owned());
            }
        }
    }
    Ok(())
}
fn remap_ids(value: &mut Value, remap: &std::collections::BTreeMap<String, String>) {
    match value {
        Value::Object(object) => {
            let old: Vec<String> = object.keys().cloned().collect();
            for key in old {
                if let Some(mut child) = object.remove(&key) {
                    remap_ids(&mut child, remap);
                    object.insert(remap.get(&key).cloned().unwrap_or(key), child);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                if let Some(id) = item.as_str().and_then(|id| remap.get(id)) {
                    *item = Value::String(id.clone());
                } else {
                    remap_ids(item, remap);
                }
            }
        }
        _ => {}
    }
}
