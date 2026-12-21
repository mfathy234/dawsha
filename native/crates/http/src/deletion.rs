//! Previews HTTP deletion effects before the caller asks for confirmation.

use serde_json::Value;

/// Returns the ids a folder deletion will remove, without changing the collection.
pub fn delete_folder_preview(
    workspace: &Value,
    collection_id: &str,
    folder_id: &str,
) -> Result<Vec<String>, String> {
    let collection = find_collection(workspace, collection_id)?;
    let folders = collection
        .get("folders")
        .and_then(Value::as_object)
        .ok_or_else(|| "The HTTP folder was not found.".to_owned())?;
    if !folders.contains_key(folder_id) {
        return Err("The HTTP folder was not found.".to_owned());
    }
    let mut output = Vec::new();
    collect(
        folder_id,
        folders,
        collection.get("requests").and_then(Value::as_object),
        &mut std::collections::BTreeSet::new(),
        &mut output,
    )?;
    Ok(output)
}

/// Returns the request id a deletion will remove, without changing the collection.
pub fn delete_request_preview(
    workspace: &Value,
    collection_id: &str,
    request_id: &str,
) -> Result<Vec<String>, String> {
    let collection = find_collection(workspace, collection_id)?;
    if collection
        .get("requests")
        .and_then(Value::as_object)
        .is_some_and(|items| items.contains_key(request_id))
    {
        Ok(vec![request_id.to_owned()])
    } else {
        Err("The HTTP request was not found.".to_owned())
    }
}

fn find_collection<'a>(workspace: &'a Value, id: &str) -> Result<&'a Value, String> {
    workspace
        .get("collections")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_str) == Some(id))
        })
        .ok_or_else(|| "The HTTP collection was not found.".to_owned())
}
fn collect(
    id: &str,
    folders: &serde_json::Map<String, Value>,
    requests: Option<&serde_json::Map<String, Value>>,
    seen: &mut std::collections::BTreeSet<String>,
    output: &mut Vec<String>,
) -> Result<(), String> {
    if !seen.insert(id.to_owned()) {
        return Err("The HTTP folder tree contains a cycle.".to_owned());
    }
    output.push(id.to_owned());
    if let Some(order) = folders
        .get(id)
        .and_then(|item| item.get("order"))
        .and_then(Value::as_array)
    {
        for child in order.iter().filter_map(Value::as_str) {
            if folders.contains_key(child) {
                collect(child, folders, requests, seen, output)?;
            } else if requests.is_some_and(|items| items.contains_key(child)) {
                output.push(child.to_owned());
            }
        }
    }
    Ok(())
}
