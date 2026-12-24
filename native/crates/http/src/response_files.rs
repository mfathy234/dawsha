//! Stores encrypted HTTP response metadata and manages large body files.

use crate::{atomic_json, MachineCipher};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

/// Dawsha 1's maximum total size for stored response files.
pub const MAX_STORED_RESPONSE_BYTES: u64 = 200 * 1024 * 1024;
/// Response bodies longer than this are stored in a separate body file.
pub const INLINE_BODY_LIMIT: usize = 256 * 1024;

/// Encrypts response metadata and stores large body text in a sibling file.
pub fn save_response(
    directory: &Path,
    id: &str,
    response: &Value,
    cipher: &dyn MachineCipher,
) -> Result<(), String> {
    validate_id(id)?;
    let body = response.get("bodyText").and_then(Value::as_str);
    let is_large = body.is_some_and(|text| text.len() > INLINE_BODY_LIMIT);
    let mut metadata = response.as_object().cloned().unwrap_or_else(Map::new);
    if is_large {
        metadata.insert("bodyText".to_owned(), Value::String(String::new()));
    }
    if let Some(text) = body.filter(|_| is_large) {
        write_bytes(&directory.join(format!("{id}.body")), text.as_bytes())?;
    } else {
        remove_if_exists(&directory.join(format!("{id}.body")))?;
    }
    let bytes = serde_json::to_vec(&Value::Object(metadata))
        .map_err(|_| "The HTTP response could not be encoded.".to_owned())?;
    let encrypted = cipher.encrypt(&bytes)?;
    let envelope = json!({"encrypted": encode_hex(&encrypted), "bodyFile": is_large});
    atomic_json(&directory.join(format!("{id}.json")), &envelope)
}

/// Reads and decrypts a stored response, including its optional body file.
pub fn read_response(
    directory: &Path,
    id: &str,
    cipher: &dyn MachineCipher,
) -> Result<Option<Value>, String> {
    validate_id(id)?;
    let path = directory.join(format!("{id}.json"));
    if !path.exists() {
        return Ok(None);
    }
    let envelope: Value = crate::read_json(&path, Value::Null)?;
    let Some(encoded) = envelope.get("encrypted").and_then(Value::as_str) else {
        return Ok(None);
    };
    let plain = cipher.decrypt(&decode_hex(encoded)?)?;
    let mut response: Value = serde_json::from_slice(&plain)
        .map_err(|_| "The stored HTTP response is invalid.".to_owned())?;
    if envelope.get("bodyFile").and_then(Value::as_bool) == Some(true) {
        let body = fs::read_to_string(directory.join(format!("{id}.body"))).ok();
        response["bodyText"] = body.map_or(Value::Null, Value::String);
    }
    Ok(Some(response))
}

/// Removes unlisted response files and evicts oldest retained files over the byte ceiling.
pub fn prune_responses(
    directory: &Path,
    keep: &[String],
    ceiling_bytes: u64,
) -> Result<(), String> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("The HTTP responses folder could not be listed.".to_owned()),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry =
            entry.map_err(|_| "An HTTP response file could not be inspected.".to_owned())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let (id, is_json) = if let Some(id) = name.strip_suffix(".json") {
            (id, true)
        } else if let Some(id) = name.strip_suffix(".body") {
            (id, false)
        } else {
            remove_if_exists(&entry.path())?;
            continue;
        };
        if !keep.iter().any(|item| item == id) {
            remove_if_exists(&entry.path())?;
            continue;
        }
        let metadata = entry
            .metadata()
            .map_err(|_| "An HTTP response file could not be inspected.".to_owned())?;
        files.push((
            entry.path(),
            metadata.len(),
            metadata.modified().ok(),
            id.to_owned(),
            is_json,
        ));
    }
    let mut total = files
        .iter()
        .fold(0_u64, |sum, item| sum.saturating_add(item.1));
    files.sort_by_key(|item| item.2);
    for (path, size, _, id, is_json) in files {
        if total <= ceiling_bytes {
            break;
        }
        remove_if_exists(&path)?;
        if is_json {
            remove_if_exists(&directory.join(format!("{id}.body")))?;
        }
        total = total.saturating_sub(size);
    }
    Ok(())
}

/// Replaces literal secret bytes in a response file through a temporary file and rename.
pub fn redact_response_file(path: &Path, secrets: &[String]) -> Result<(), String> {
    let mut bytes =
        fs::read(path).map_err(|_| "The response body file could not be read.".to_owned())?;
    let mut variants: Vec<&str> = secrets
        .iter()
        .map(String::as_str)
        .filter(|text| !text.is_empty())
        .collect();
    variants.sort_by_key(|text| std::cmp::Reverse(text.len()));
    for secret in variants {
        let mut output = Vec::new();
        let mut cursor = 0;
        while cursor < bytes.len() {
            if bytes[cursor..].starts_with(secret.as_bytes()) {
                output.extend_from_slice("••••".as_bytes());
                cursor += secret.len();
            } else {
                output.push(bytes[cursor]);
                cursor += 1;
            }
        }
        bytes = output;
    }
    write_bytes(path, &bytes)
}

fn validate_id(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 80
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    {
        return Err("The HTTP history id is invalid.".to_owned());
    }
    Ok(())
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The response path has no parent folder.".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|_| "The HTTP responses folder could not be created.".to_owned())?;
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, bytes)
        .map_err(|_| "The temporary response file could not be written.".to_owned())?;
    fs::rename(&temporary, path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "The response file could not be replaced.".to_owned()
    })
}

fn remove_if_exists(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("An old HTTP response file could not be removed.".to_owned()),
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err("The stored HTTP response is malformed.".to_owned());
    }
    bytes
        .chunks(2)
        .map(|pair| {
            let value = std::str::from_utf8(pair)
                .map_err(|_| "The stored HTTP response is malformed.".to_owned())?;
            u8::from_str_radix(value, 16)
                .map_err(|_| "The stored HTTP response is malformed.".to_owned())
        })
        .collect()
}
