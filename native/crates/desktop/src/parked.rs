//! Half-written messages saved only when a person parks them.

use dawsha_core::ids::SessionId;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const FILE_VERSION: u64 = 1;
/// The newest drafts kept for one session.
pub const MAX_PARKED: usize = 20;

/// A message the person explicitly parked, with its attached paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParkedMessage {
    pub id: String,
    pub text: String,
    pub attachments: Vec<PathBuf>,
    pub parked_at: u64,
}

/// Saves a draft after an explicit park action and keeps the newest twenty.
pub fn park(
    folder: &Path,
    session: SessionId,
    text: &str,
    attachments: &[PathBuf],
    parked_at: u64,
) -> Result<ParkedMessage, String> {
    let mut entries = read(folder, session)?;
    for path in attachments {
        if !dawsha_core::local_path::is_local(path) {
            return Err(format!(
                "That attachment path is not local: {}",
                path.display()
            ));
        }
    }
    let base = format!("{}-{parked_at}", session.0);
    let id = (1..)
        .map(|suffix| {
            if suffix == 1 {
                base.clone()
            } else {
                format!("{base}-{suffix}")
            }
        })
        .find(|id| entries.iter().all(|old| old.id != *id))
        .ok_or_else(|| "Could not name this parked message.".to_owned())?;
    let item = ParkedMessage {
        id,
        text: text.to_owned(),
        attachments: attachments.to_vec(),
        parked_at,
    };
    entries.push(item.clone());
    entries.sort_by(|a, b| b.parked_at.cmp(&a.parked_at).then_with(|| b.id.cmp(&a.id)));
    entries.truncate(MAX_PARKED);
    write(folder, session, &entries)?;
    Ok(item)
}

/// Lists drafts newest first. Damaged and newer files are moved aside before returning an error.
pub fn list(folder: &Path, session: SessionId) -> Result<Vec<ParkedMessage>, String> {
    read(folder, session)
}

/// Takes the newest draft and reports any attachment that has since gone away by name.
pub fn bring_newest(folder: &Path, session: SessionId) -> Result<Option<ParkedMessage>, String> {
    let Some(item) = read(folder, session)?.into_iter().next() else {
        return Ok(None);
    };
    check_attachments(&item)?;
    remove(folder, session, &item.id)?;
    Ok(Some(item))
}

/// Takes one named draft and reports any attachment that has since gone away by name.
pub fn bring_one(folder: &Path, session: SessionId, id: &str) -> Result<ParkedMessage, String> {
    let entries = read(folder, session)?;
    let item = entries
        .iter()
        .find(|item| item.id == id)
        .cloned()
        .ok_or_else(|| format!("Parked message {id} is no longer there."))?;
    check_attachments(&item)?;
    remove(folder, session, id)?;
    Ok(item)
}

/// Removes one named draft.
pub fn remove(folder: &Path, session: SessionId, id: &str) -> Result<(), String> {
    let mut entries = read(folder, session)?;
    let before = entries.len();
    entries.retain(|item| item.id != id);
    if entries.len() == before {
        return Err(format!("Parked message {id} is no longer there."));
    }
    write(folder, session, &entries)
}

fn check_attachments(item: &ParkedMessage) -> Result<(), String> {
    if let Some(path) = item.attachments.iter().find(|path| !path.exists()) {
        return Err(format!("Attachment is no longer there: {}", path.display()));
    }
    Ok(())
}

fn file(folder: &Path, session: SessionId) -> PathBuf {
    folder.join(format!("parked-{}.json", session.0))
}

fn read(folder: &Path, session: SessionId) -> Result<Vec<ParkedMessage>, String> {
    let path = file(folder, session);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
    };
    let parsed = serde_json::from_slice::<Value>(&bytes);
    let Ok(value) = parsed else {
        return aside(&path, "damaged").and(Err(format!(
            "Damaged parked messages were kept aside: {}",
            path.display()
        )));
    };
    let version = value.get("version").and_then(Value::as_u64);
    if version != Some(FILE_VERSION) {
        let reason = if version.is_some_and(|found| found > FILE_VERSION) {
            "newer"
        } else {
            "damaged"
        };
        return aside(&path, reason).and(Err(format!(
            "Parked messages were kept aside: {}",
            path.display()
        )));
    }
    let Some(rows) = value.get("messages").and_then(Value::as_array) else {
        return aside(&path, "damaged").and(Err(format!(
            "Damaged parked messages were kept aside: {}",
            path.display()
        )));
    };
    let Some(mut entries) = rows.iter().map(parse).collect::<Option<Vec<_>>>() else {
        return aside(&path, "damaged").and(Err(format!(
            "Damaged parked messages were kept aside: {}",
            path.display()
        )));
    };
    if entries
        .iter()
        .flat_map(|item| &item.attachments)
        .any(|path| !dawsha_core::local_path::is_local(path))
    {
        return aside(&path, "damaged").and(Err(format!(
            "Invalid attachment paths were kept aside: {}",
            path.display()
        )));
    }
    entries.sort_by(|a, b| b.parked_at.cmp(&a.parked_at).then_with(|| b.id.cmp(&a.id)));
    entries.truncate(MAX_PARKED);
    Ok(entries)
}

fn parse(value: &Value) -> Option<ParkedMessage> {
    Some(ParkedMessage {
        id: value.get("id")?.as_str()?.to_owned(),
        text: value.get("text")?.as_str()?.to_owned(),
        attachments: value
            .get("attachments")?
            .as_array()?
            .iter()
            .map(|path| path.as_str().map(PathBuf::from))
            .collect::<Option<Vec<_>>>()?,
        parked_at: value.get("parkedAt")?.as_u64()?,
    })
}

fn write(folder: &Path, session: SessionId, entries: &[ParkedMessage]) -> Result<(), String> {
    std::fs::create_dir_all(folder)
        .map_err(|error| format!("Could not create parked folder: {error}"))?;
    let messages: Vec<Value> = entries
        .iter()
        .map(|item| json!({
            "id": item.id,
            "text": item.text,
            "attachments": item.attachments.iter().map(|path| path.to_string_lossy().into_owned()).collect::<Vec<_>>(),
            "parkedAt": item.parked_at,
        }))
        .collect();
    let bytes = serde_json::to_vec(&json!({ "version": FILE_VERSION, "messages": messages }))
        .map_err(|error| format!("Could not encode parked messages: {error}"))?;
    dawsha_store::write_atomic(&file(folder, session), &bytes)
        .map_err(|error| format!("Could not save parked messages: {error}"))
}

fn aside(path: &Path, reason: &str) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Parked file has no folder.".to_owned())?;
    let stem = path.file_name().unwrap_or_default().to_string_lossy();
    for index in 0..1000 {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!("-{index}")
        };
        let target = parent.join(format!("{stem}.{reason}{suffix}.kept-aside"));
        if !target.exists() {
            return std::fs::rename(path, &target)
                .map_err(|error| format!("Could not keep {} aside: {error}", path.display()));
        }
    }
    Err(format!(
        "Could not find a name to keep {} aside.",
        path.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    fn folder() -> PathBuf {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("dawsha-parked-test-{}-{id}", std::process::id()))
    }

    #[test]
    fn keeps_only_twenty_newest_and_reports_a_missing_named_item() {
        let folder = folder();
        let session = SessionId(7);
        for at in 0..=MAX_PARKED as u64 {
            park(&folder, session, &format!("draft {at}"), &[], at).expect("park");
        }
        let items = list(&folder, session).expect("list");
        assert_eq!(items.len(), MAX_PARKED);
        assert_eq!(items[0].text, format!("draft {}", MAX_PARKED));
        assert!(bring_one(&folder, session, "missing").is_err());
        std::fs::remove_dir_all(folder).expect("remove test folder");
    }
}
